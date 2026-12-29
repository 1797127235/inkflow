// One librime instance per profile. The only transport is inherited anonymous pipes.
#include <rime_api.h>
#include "../bindings/generated/rime.h"
#include "../bindings/generated/actions.h"
#include <array>
#include <atomic>
#include <chrono>
#include <cstdlib>
#include <cerrno>
#include <cstdio>
#include <memory>
#include <thread>
#include <cstdint>
#include <filesystem>
#include <iostream>
#include <string>
#include <unordered_map>
#include <unordered_set>
#include <vector>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#include <share.h>
#include <winerror.h>
#else
#include <sys/file.h>
#endif

namespace fs = std::filesystem;
static RimeApi *api;
static void number(uint32_t value) {
    std::cout.write(reinterpret_cast<const char *>(&value), sizeof(value));
}
static void field(const std::string &value) {
    if (value.size() > RIME_WIRE_MAX_FIELD_BYTES) {
        std::cout.setstate(std::ios::failbit);
        return;
    }
    number(value.size());
    std::cout.write(value.data(), value.size());
}

static std::string property(RimeSessionId id, const char *name) {
    std::array<char, 8192> buffer{};
    if (!api->get_property(id, name, buffer.data(), buffer.size())) return {};
    buffer.back() = 0;
    return buffer.data();
}

static void frame(RimeSessionId id, bool handled) {
    RIME_STRUCT(RimeCommit, commit);
    RIME_STRUCT(RimeContext, ctx);
    number(handled);
    if (api->get_commit(id, &commit)) {
        field(commit.text ? commit.text : "");
        api->free_commit(&commit);
    } else field("");
    const auto raw = api->get_input(id);
    field(raw ? raw : "");
    number(api->get_caret_pos(id));
    if (api->get_context(id, &ctx)) {
        field(ctx.composition.preedit ? ctx.composition.preedit : "");
        number(ctx.composition.cursor_pos);
        number(ctx.composition.sel_start);
        number(ctx.composition.sel_end);
        field(ctx.commit_text_preview ? ctx.commit_text_preview : "");
        const auto &menu = ctx.menu;
        number(menu.page_size);
        number(menu.page_no);
        number(menu.is_last_page);
        number(menu.num_candidates ? menu.highlighted_candidate_index : 0);
        field(menu.select_keys ? menu.select_keys : "");
        number(menu.num_candidates);
        for (int i = 0; i < menu.num_candidates; ++i) {
            field(ctx.select_labels && ctx.select_labels[i] ? ctx.select_labels[i] : "");
            field(menu.candidates[i].text);
            field(menu.candidates[i].comment ? menu.candidates[i].comment : "");
        }
        api->free_context(&ctx);
    } else {
        field("");
        number(0);
        number(0);
        number(0);
        field("");
        number(0);
        number(0);
        number(1);
        number(0);
        field("");
        number(0);
    }
    field(property(id, "inkflow_actions"));
    field(property(id, "inkflow_status"));
    auto request = property(id, "inkflow_request");
    field(request);
    if (!request.empty()) api->set_property(id, "inkflow_request", "");
}

// A broken extension must not block the input host on a pipe forever.
// Only personal workers have a watchdog. Waiting for the next request is idle.
static std::atomic<int64_t> deadline{0};
static int64_t now_ms() {
    using namespace std::chrono;
    return duration_cast<milliseconds>(steady_clock::now().time_since_epoch()).count();
}
static void watch() {
    deadline = now_ms() + 8000;
    std::thread([] {
        for (;;) {
            std::this_thread::sleep_for(std::chrono::milliseconds(100));
            const auto end = deadline.load();
            if (end && now_ms() > end) std::_Exit(6);
        }
    }).detach();
}

// Resolve tools from the deployed schema. Missing components never inject text.
static bool tool(RimeSessionId id, uint32_t action) {
    const auto key = "inkflow/tools/" + std::to_string(action) + "/";
    char schema[128]{};
    RimeConfig cfg{};
    if (!api->get_current_schema(id, schema, sizeof(schema)) ||
        !api->schema_open(schema, &cfg)) return false;
    auto setting = [&](const char *name) -> std::string {
        const auto text = api->config_get_cstring(&cfg, (key + name).c_str());
        return text ? text : "";
    };
    auto component = setting("component");
    auto path = setting("path");
    auto prefix = setting("prefix");
    bool found = component.empty();
    RimeConfigIterator it{};
    if (api->config_begin_list(&it, &cfg, "engine/translators")) {
        while (api->config_next(&it)) {
            const auto tag = api->config_get_cstring(&cfg, it.path);
            if (tag && std::string(tag) == component) {
                found = true;
                break;
            }
        }
        api->config_end(&it);
    }
    if (!path.empty()) {
        const auto value = api->config_get_cstring(&cfg, path.c_str());
        prefix = value ? value : "";
    }
    if (setting("extract") == "initial") {
        prefix = prefix.size() >= 2 && prefix[0] == '^' ? prefix.substr(1, 1) : "";
    }
    api->config_close(&cfg);
    if (!found) return false;
    if (prefix.empty() || prefix.size() > 32 ||
        prefix.find_first_not_of("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789") != std::string::npos)
        return false;
    return api->set_input(id, prefix.c_str());
}

static int serve(bool personal) {
    std::unordered_map<uint32_t, RimeSessionId> sessions;
    std::unordered_set<uint32_t> completed;
    std::array<uint32_t, RIME_WIRE_REQUEST_WORDS> request{};
    number(RIME_WIRE_READY);
    std::cout.flush();
    for (;;) {
        if (personal) deadline = 0;
        if (!std::cin.read(reinterpret_cast<char *>(request.data()), sizeof(request))) break;
        if (personal) deadline = now_ms() + 1500;
        auto [slot, op, arg, flags, scopes] = request;
        if (!slot || (op != RIME_OP_OPEN && scopes)) return 2;
        auto &id = sessions[slot];
        if (op == RIME_OP_OPEN) {
            if (id || !arg || arg > RIME_WIRE_MAX_SCHEMA_BYTES || flags > 15) return 2;
            std::string schema(arg, '\0');
            if (!std::cin.read(schema.data(), arg) ||
                schema.find_first_not_of("abcdefghijklmnopqrstuvwxyz0123456789_") != std::string::npos) return 2;
            id = api->create_session();
            char current[128]{};
            if (!id || ((!api->get_current_schema(id, current, sizeof(current)) ||
                        schema != current) && !api->select_schema(id, schema.c_str()))) return 3;
            api->set_option(id, "ascii_mode", false);
            api->set_option(id, "ascii_punct", flags & 1);
            if (flags & 2) api->set_option(id, "traditionalization", (flags & 4) != 0);
            api->set_option(id, "inkflow_phrases", (flags & 8) != 0);
            api->set_property(id, "inkflow_sources", std::to_string(scopes).c_str());
            number(RIME_WIRE_READY);
        } else if (!id) return 2;
        else if (op == RIME_OP_CLOSE) {
            api->destroy_session(id);
            sessions.erase(slot);
            completed.erase(slot);
            number(RIME_WIRE_READY);
        } else {
            bool handled = true;
            if (op != RIME_OP_RESULT && op != RIME_OP_HIGHLIGHT && op != RIME_OP_PAGE && completed.erase(slot))
                api->set_property(id,"inkflow_result","");
            switch (op) {
            case RIME_OP_DISPATCH: {
                if (!arg || arg > RIME_WIRE_MAX_FIELD_BYTES) return 2;
                std::string action(arg, '\0');
                if (!std::cin.read(action.data(), arg)) return 2;
                api->set_property(id, "inkflow_action", action.c_str());
                api->set_property(id, "inkflow_action", "");
                break;
            }
            case RIME_OP_RESULT: {
                if (!arg || arg > RIME_WIRE_MAX_FIELD_BYTES) return 2;
                std::string data(arg, '\0');
                if (!std::cin.read(data.data(), arg)) return 2;
                completed.insert(slot);
                api->set_property(id, "inkflow_result", data.c_str());
                break;
            }
            case RIME_OP_KEY: handled = api->process_key(id, arg, flags); break;
            case RIME_OP_SELECT: handled = api->select_candidate(id, arg); break;
            case RIME_OP_CLEAR: api->clear_composition(id); break;
            case RIME_OP_CARET: api->set_caret_pos(id, arg); break;
            case RIME_OP_ASCII_PUNCT: api->set_option(id, "ascii_punct", arg); break;
            case RIME_OP_HIGHLIGHT: handled = api->highlight_candidate(id, arg); break;
            case RIME_OP_PAGE: handled = api->change_page(id, arg != 0); break;
            case RIME_OP_DELETE: handled = api->delete_candidate(id, arg); break;
            case RIME_OP_COMMIT: handled = api->commit_composition(id); break;
            case RIME_OP_TOOL: handled = tool(id, arg); break;
            default: return 2;
            }
            if (op != RIME_OP_RESULT && op != RIME_OP_HIGHLIGHT && op != RIME_OP_PAGE && op != RIME_OP_ASCII_PUNCT) {
                auto raw = api->get_input(id);
                if (!raw || !*raw) {
                    if (completed.erase(slot)) api->set_property(id,"inkflow_result","");
                    for (const auto key : {"inkflow_status","inkflow_actions","inkflow_request"})
                        if (!property(id,key).empty()) api->set_property(id,key,"");
                }
            }
            frame(id, handled);
        }
        if (!std::cout.flush()) return 4;
    }
    if (personal) deadline = now_ms() + 1500;
    for (auto [slot, id] : sessions) api->destroy_session(id);
    return 0;
}

#ifdef _WIN32
int wmain(int argc, wchar_t **argv) {
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
#else
int main(int argc, char **argv) {
#endif
    if (argc < 2 || argc > 5) return 2;
    const bool compile = argc == 2 && fs::path(argv[1]) == "--build";
    const bool deploy = argc == 3 && fs::path(argv[1]) == "--deploy";
    const bool personal = argc == 5 && fs::path(argv[4]) == "personal";
    if (!compile && !deploy && ((argc != 4 && !personal) || fs::path(argv[1]) != "--serve")) return 2;
    std::ios::sync_with_stdio(false);
    // The parent sets cwd to packaged data. Avoid locale-dependent absolute paths
    // when loading Lua modules on Windows.
    const std::string data = ".", build = "build";
    const auto source = deploy ? fs::absolute(argv[2]) : fs::path();
    const auto profile = compile ? data : (deploy ? source.parent_path() : fs::absolute(argv[2])).u8string();
    const auto stage = compile ? build : (deploy ? source.parent_path() / "out" : fs::absolute(argv[3])).u8string();
    // The process that owns librime must keep the lease until finalize(),
    // even if its parent exits. Never wait on another frontend's profile.
    std::unique_ptr<std::FILE, decltype(&std::fclose)> lease(nullptr, &std::fclose);
    if (!compile && !deploy) {
        const auto lockPath = fs::absolute(argv[2]) / ".inkflow.lock";
#ifdef _WIN32
        lease.reset(_wfsopen(lockPath.c_str(), L"ab", _SH_DENYRW));
        if (!lease) {
            unsigned long code{};
            if (_get_doserrno(&code) != 0 || code != ERROR_SHARING_VIOLATION) return 8;
        }
        const bool busy = !lease;
#else
        lease.reset(std::fopen(lockPath.c_str(), "ab"));
        if (!lease) return 8;
        const bool busy = flock(fileno(lease.get()), LOCK_EX | LOCK_NB) != 0;
        if (busy && errno != EWOULDBLOCK) return 8;
#endif
        if (busy) {
            number(RIME_WIRE_PROFILE_BUSY);
            std::cout.flush();
            return 8;
        }
    }
    api = rime_get_api();
    RIME_STRUCT(RimeTraits, traits);
    traits.shared_data_dir = data.c_str();
    traits.user_data_dir = profile.c_str();
    traits.prebuilt_data_dir = build.c_str();
    traits.staging_dir = stage.c_str();
    traits.app_name = "rime.inkflow";
    traits.min_log_level = compile ? 2 : 3;
    traits.log_dir = "";
    const char *modules[] = {"default", "lua", nullptr};
    traits.modules = compile || deploy ? nullptr : modules;
    if (personal) watch();
    api->setup(&traits);
    if (compile || deploy) {
        api->deployer_initialize(&traits);
        if (deploy) return api->deploy_schema(source.u8string().c_str()) ? 0 : 1;
        return api->prebuild() ? 0 : 1;
    }
    api->initialize(&traits);
    int result = serve(personal);
    api->finalize();
    return result;
}
