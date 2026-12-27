// Native IBus host. The daemon can move one engine between multiple input contexts.
#include "keys.h"
#include "../plugin/applications.h"
#include <memory>
#include <string_view>

namespace {
using std::string;
using Field = Applications::Field;
const string base = string(g_get_user_data_dir()) + "/inkflow";
Applications apps(base);
Shortcuts shortcuts;
InkRuntime *runtime;
bool privateMode = false;

Field inputField(guint purpose, guint hints) {
    if (hints & IBUS_INPUT_HINT_PRIVATE)
        return Field::Private;
    switch (purpose) {
    case IBUS_INPUT_PURPOSE_PASSWORD:
    case IBUS_INPUT_PURPOSE_PIN: return Field::Private;
    case IBUS_INPUT_PURPOSE_URL:
    case IBUS_INPUT_PURPOSE_EMAIL: return Field::Address;
    case IBUS_INPUT_PURPOSE_TERMINAL: return Field::Terminal;
    case IBUS_INPUT_PURPOSE_DIGITS:
    case IBUS_INPUT_PURPOSE_NUMBER:
    case IBUS_INPUT_PURPOSE_PHONE:
    case IBUS_INPUT_PURPOSE_DATE:
    case IBUS_INPUT_PURPOSE_TIME:
    case IBUS_INPUT_PURPOSE_DATETIME: return Field::Number;
    default: return Field::Text;
    }
}

struct Engine {
    IBusEngine *bus;
    std::unique_ptr<InkSession, decltype(&ink_session_free)> session{
        ink_session_new(runtime), ink_session_free};
    Applications::Choice choice;
    string context, program;
    bool enabled = false, english = false, composing = false, url = false;
    bool numeric = false, path = false, tilde = false, history = false;
    guint tap = 0, tool = 0, count = 0, selected = 0, idle = 0;
    gint64 pressed = 0;
    uint64_t token = 0;

    explicit Engine(IBusEngine *engine) : bus(engine) {}
    ~Engine() {
        if (idle)
            g_source_remove(idle);
    }
    void retireLater() {
        if (idle)
            g_source_remove(idle);
        idle = g_timeout_add_seconds(30, [](gpointer data) -> gboolean {
            auto *s = static_cast<Engine *>(data);
            s->idle = 0;
            if (!s->composing)
                ink_idle(s->session.get());
            return G_SOURCE_REMOVE;
        }, this);
    }
    void clear() {
        if (composing || count) {
            ibus_engine_update_preedit_text_with_mode(bus, ibus_text_new_from_string(""), 0,
                                                      FALSE, IBUS_ENGINE_PREEDIT_CLEAR);
            ibus_engine_hide_lookup_table(bus);
        }
        tap = count = selected = tool = 0;
        token = 0;
        composing = numeric = path = tilde = history = url = false;
        ink_clear(session.get());
    }
    void showMode() {
        if (!enabled || context.empty())
            return;
        auto *props = ibus_prop_list_new();
        const char *symbol = english ? "英" : "中";
        const char *label = english ? apps.tr("英文", "英文", "English")
                                    : apps.tr("中文", "中文", "Chinese");
        if (privateMode || choice.field == Field::Private) {
            symbol = english ? "隐英" : "隐中";
            label = apps.tr("无痕", "無痕", "Private");
        }
        auto *mode = ibus_property_new("InputMode", PROP_TYPE_NORMAL,
                                       ibus_text_new_from_string(label), nullptr, nullptr,
                                       FALSE, TRUE, PROP_STATE_UNCHECKED, nullptr);
        ibus_property_set_symbol(mode, ibus_text_new_from_string(symbol));
        ibus_prop_list_append(props, mode);
        ibus_engine_register_properties(bus, props);
    }
    void apply(Field field) {
        clear();
        apps.reload();
        choice = apps.choose(program, field);
        english = choice.english;
        ink_scene(session.get(), choice.scene.c_str());
        ink_private(session.get(), privateMode || field == Field::Private);
        showMode();
    }
    void focus(const char *id, std::string_view client) {
        context = id;
        // A toolkit name on its own is not an application ID.
        auto sep = client.find(':');
        program = sep == client.npos ? "" : client.substr(sep + 1);
        guint purpose, hints;
        ibus_engine_get_content_type(bus, &purpose, &hints);
        apply(inputField(purpose, hints));
    }
    void blur() {
        clear();
        context.clear();
        program.clear();
        retireLater();
    }
    bool dispatch(guint key, bool shift = false, guint row = 0) {
        InkFrame frame{};
        ink_private(session.get(), privateMode);
        auto rc = ink_live_key(session.get(), key, shift, token, row, &frame);
        if (rc == 5)
            return true;
        if (rc) {
            clear();
            return false;
        }
        // IBus expects character indices. InkFrame supplies UTF-8 byte offsets.
        auto *preedit = ibus_text_new_from_string(frame.display);
        auto caret = g_utf8_strlen(frame.display, frame.caret);
        auto end = g_utf8_strlen(frame.display, frame.focus_end);
        if (*frame.display)
            ibus_text_append_attribute(preedit, IBUS_ATTR_TYPE_UNDERLINE,
                                       IBUS_ATTR_UNDERLINE_SINGLE, 0, -1);
        if (end > caret)
            ibus_text_append_attribute(preedit, IBUS_ATTR_TYPE_UNDERLINE,
                                       IBUS_ATTR_UNDERLINE_DOUBLE, caret, end);
        std::string_view commit(frame.commit);
        composing = *frame.raw;
        token = frame.token;
        tool = frame.tool;
        url = frame.url;
        selected = frame.selected;
        // Idle predictions are click-only. IBus CandidateClicked carries no page token
        // or input context, so we never turn an unversioned index into a commit.
        count = frame.prediction ? 0 : frame.count;
        IBusLookupTable *table = nullptr;
        if (count) {
            table = ibus_lookup_table_new(frame.page_size, 0, TRUE, FALSE);
            ibus_lookup_table_set_orientation(table, IBUS_ORIENTATION_HORIZONTAL);
            for (guint i = 0; i < count; ++i)
                ibus_lookup_table_append_candidate(table, ibus_text_new_from_string(frame.words[i]));
            ibus_lookup_table_set_cursor_pos(table, selected);
        }
        if (!commit.empty()) {
            history = true;
            numeric = g_ascii_isdigit(commit.back());
            ibus_engine_commit_text(bus, ibus_text_new_from_string(frame.commit));
        }
        ibus_engine_update_preedit_text_with_mode(bus, preedit, caret, composing,
                                                  IBUS_ENGINE_PREEDIT_CLEAR);
        if (table)
            ibus_engine_update_lookup_table(bus, table, TRUE);
        else
            ibus_engine_hide_lookup_table(bus);
        if (!composing)
            retireLater();
        return frame.handled;
    }
    void toggle() {
        if (composing && shortcuts.pending != "cancel")
            dispatch(shortcuts.pending == "finish" ? INK_FINISH : INK_COMMIT_RAW);
        clear();
        english = !english;
        showMode();
        if (privateMode)
            return;
        ink_language_changed(runtime, !english);
        if (!apps.remember(choice, english, [](const string &text) {
                auto file = base + "-studio/modes.conf";
                return g_file_set_contents_full(file.c_str(), text.data(), text.size(),
                                                G_FILE_SET_CONTENTS_CONSISTENT, 0600, nullptr);
            }))
            g_warning("InkFlow cannot save language choice");
    }
    bool handle(guint sym, guint mods, const string &op) {
        if (op == "switch") {
            toggle();
            return true;
        }
        if (op == "private") {
            clear();
            privateMode = !privateMode;
            ink_private(session.get(), privateMode);
            showMode();
            return true;
        }
        if (english)
            return false;
        if (op == "punct")
            return dispatch(INK_PUNCT);
        if (!composing && !path) {
            if (op == "quick") return dispatch(INK_QUICK);
            if (op == "unicode") return dispatch(INK_UNICODE);
            if (op == "calc") return dispatch(INK_EXPRESSION);
            if (op == "date") return dispatch(INK_DATE);
            if (op == "symbol") return dispatch(INK_SYMBOL);
            if (op == "chaizi") return dispatch(INK_CHAIZI);
        }
        if (composing) {
            if (!tool && !url) {
                if (op == "expand" && count) return dispatch(INK_EXPAND);
                if (op == "reading" && count) return dispatch(INK_READING);
                if (op == "erase_syllable") return dispatch(INK_ERASE_SYLLABLE);
                if (op == "syllable_left") return dispatch(INK_SYLLABLE_LEFT);
                if (op == "syllable_right") return dispatch(INK_SYLLABLE_RIGHT);
            }
            if (op == "edit") return dispatch(INK_EDIT_LEFT);
            if (op == "edit_right") return dispatch(INK_EDIT_RIGHT);
            if (count) {
                if (op == "second" || op == "third") {
                    guint row = op == "second" ? 1 : 2;
                    return row >= count || dispatch(INK_PICK, false, row);
                }
                if (tool == INK_EXPRESSION && sym == '-' && !mods) return dispatch('-');
                if (op == "prev") return dispatch(INK_PREV);
                if (op == "next") return dispatch(INK_NEXT);
                if (op == "first") return dispatch(INK_FIRST, false, selected);
                if (op == "last") return dispatch(INK_LAST, false, selected);
            }
        }
        if ((mods & ~IBUS_SHIFT_MASK) || (sym == IBUS_KEY_Insert && mods == IBUS_SHIFT_MASK)) {
            if (composing)
                clear();
            return false;
        }
        auto code = inputKey(sym);
        if (!code)
            return false;
        if (!composing) {
            if (apps.paths()) {
                if (path && (code == INK_BACK || (code > 32 && code < 127)))
                    return false;
                path = code == '/' && (tilde || !numeric);
                tilde = code == '~';
                if (path || tilde) {
                    numeric = false;
                    return false;
                }
            }
            bool delimiter = numeric && apps.numbers() && code < 128 &&
                             std::string_view(".-:/%").find(char(code)) != string::npos;
            numeric = code >= '0' && code <= '9';
            if (numeric || delimiter || code >= 256 || code == 32 || (code >= 'A' && code <= 'Z'))
                return false;
        }
        return dispatch(code, mods & IBUS_SHIFT_MASK);
    }
    bool key(guint sym, guint flags) {
        if (!enabled || context.empty() || choice.field == Field::Private)
            return false;
        if (flags & IBUS_RELEASE_MASK) {
            if (!tap || sym != tap)
                return false;
            tap = 0;
            if (g_get_monotonic_time() - pressed > 400000)
                return false;
            toggle();
            return true;
        }
        tap = 0;
        if (!composing) {
            apps.reload();
            if (choice.generation != apps.generation)
                apply(choice.field);
        }
        if (flags & (IBUS_MOD5_MASK | IBUS_META_MASK | IBUS_HYPER_MASK))
            return false;
        guint mods = flags & modifiers;
        if (flags & IBUS_MOD4_MASK)
            mods |= IBUS_SUPER_MASK;
        auto op = url && !mods ? string{} : shortcuts.lookup(base, sym, mods);
        if (sym >= IBUS_KEY_Shift_L && sym <= IBUS_KEY_Hyper_R) {
            if (op == "switch") {
                tap = sym;
                pressed = g_get_monotonic_time();
            }
            return false;
        }
        if (flags & IBUS_LOCK_MASK && !mods && sym >= 'A' && sym <= 'Z')
            return false;
        bool handled = handle(sym, mods, op);
        if (!handled && !composing) {
            if (history) {
                ink_clear(session.get());
                history = false;
            }
            if (mods & ~IBUS_SHIFT_MASK || !inputKey(sym))
                path = tilde = numeric = false;
        }
        return handled;
    }
};

IBusEngine *create(IBusFactory *factory, const char *name, gpointer) {
    if (std::string_view(name) != "inkflow")
        return nullptr;
    static unsigned serial = 0;
    string path = "/org/freedesktop/IBus/Engine/InkFlow/" + std::to_string(++serial);
    auto *bus = IBUS_ENGINE(g_object_new(IBUS_TYPE_ENGINE, "engine-name", name, "object-path",
                                         path.c_str(), "has-focus-id", TRUE, "connection",
                                         ibus_service_get_connection(IBUS_SERVICE(factory)), nullptr));
    auto *engine = new Engine(bus);
    g_object_set_data_full(G_OBJECT(bus), "inkflow", engine,
                           [](gpointer p) { delete static_cast<Engine *>(p); });
    g_signal_connect(bus, "enable", G_CALLBACK(+[](IBusEngine *, Engine *s) {
        s->enabled = true;
        s->showMode();
        ink_prepare(runtime, false);
    }), engine);
    g_signal_connect(bus, "disable", G_CALLBACK(+[](IBusEngine *, Engine *s) {
        s->enabled = false;
        s->clear();
        s->retireLater();
    }), engine);
    g_signal_connect(bus, "focus-in-id", G_CALLBACK(+[](IBusEngine *, const char *id,
                                                        const char *client, Engine *s) {
        s->focus(id, client);
    }), engine);
    g_signal_connect(bus, "focus-out-id", G_CALLBACK(+[](IBusEngine *, const char *id, Engine *s) {
        if (s->context == id || s->context == "legacy")
            s->blur();
    }), engine);
    // The initial focus can arrive before the daemon learns we support focus IDs.
    g_signal_connect(bus, "focus-in", G_CALLBACK(+[](IBusEngine *, Engine *s) {
        s->focus("legacy", "");
    }), engine);
    g_signal_connect(bus, "focus-out", G_CALLBACK(+[](IBusEngine *, Engine *s) {
        s->blur();
    }), engine);
    g_signal_connect(bus, "reset", G_CALLBACK(+[](IBusEngine *, Engine *s) {
        s->clear();
    }), engine);
    g_signal_connect(bus, "set-content-type", G_CALLBACK(+[](IBusEngine *, guint purpose,
                                                             guint hints, Engine *s) {
        s->apply(inputField(purpose, hints));
    }), engine);
    g_signal_connect(bus, "process-key-event", G_CALLBACK(+[](IBusEngine *, guint sym, guint,
                                                              guint flags, Engine *s) -> gboolean {
        return s->key(sym, flags);
    }), engine);
    return bus;
}
} // namespace

int main() {
    ibus_init();
    auto *bus = ibus_bus_new();
    if (!ibus_bus_is_connected(bus))
        return 1;
    runtime = ink_runtime_new((base + "/resources").c_str(), base.c_str(), (base + "-user").c_str());
    if (!runtime)
        return 1;
    auto *factory = ibus_factory_new(ibus_bus_get_connection(bus));
    g_signal_connect(factory, "create-engine", G_CALLBACK(create), nullptr);
    g_signal_connect(bus, "disconnected", G_CALLBACK(+[](IBusBus *, gpointer) {
        ibus_quit();
    }), nullptr);
    auto owner = ibus_bus_request_name(bus, "org.freedesktop.IBus.InkFlow",
                                       IBUS_BUS_NAME_FLAG_DO_NOT_QUEUE);
    if (owner == IBUS_BUS_REQUEST_NAME_REPLY_PRIMARY_OWNER)
        ibus_main();
    g_object_unref(factory);
    g_object_unref(bus);
    ink_finish_preparation(runtime);
    ink_runtime_free(runtime);
    ink_shutdown();
    return owner == IBUS_BUS_REQUEST_NAME_REPLY_PRIMARY_OWNER ? 0 : 1;
}
