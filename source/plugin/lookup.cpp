// Workbench-only lookup. State and cache are independent of Fcitx.
#include "engine.h"
int main(int argc, char **argv) {
    if (argc != 3)
        return 1;
    string work = argv[2];
    std::filesystem::create_directories(work + "/state");
    std::filesystem::create_directories(work + "/cache");
    EnginePaths paths(argv[1], work);
    auto o = Options::load(work + "/input.conf");
    string cfg = paths.config(o);
    msime_engine_session *s = nullptr;
    if (cfg.empty() || msime_engine_session_new(cfg.data(), cfg.size(), &s) != 0) {
        std::cerr << msime_engine_last_error() << '\n';
        return 2;
    }
    string line;
    while (std::getline(std::cin, line)) {
        // Optional tab-separated one-based page for the interactive editor.
        unsigned page = 1;
        const auto sep = line.find('\t');
        if (sep != string::npos) {
            const auto n = std::strtoul(line.c_str() + sep + 1, nullptr, 10);
            if (n > 1 && n <= 10000)
                page = n;
            line.resize(sep);
        }
        auto r = init<msime_engine_result>();
        msime_engine_command(s, MSIME_ENGINE_COMMAND_CANCEL, &r);
        msime_engine_reset_context(s);
        bool valid = !line.empty() && line.size() <= 80;
        if (valid)
            for (unsigned char c : line) {
                if (!((c >= 'a' && c <= 'z') || c == '\'' || c == ';') ||
                    msime_engine_key_char(s, c, 0, &r) != 0) {
                    valid = false;
                    break;
                }
            }
        auto v = init<msime_engine_state>();
        if (valid && page > 1) {
            uint32_t grew = 0;
            msime_engine_expand_candidates(s, &grew);
        }
        if (valid && !msime_engine_state_get(s, &v)) {
            const auto start = (page - 1) * o.count;
            for (unsigned i = start; i < v.candidate_count && i < start + o.count; i++) {
                auto c = init<msime_engine_candidate>();
                if (msime_engine_candidate_get(s, v.revision, i, &c))
                    break;
                auto word = copy(c.word);
                if (word.find_first_of("\t\r\n") == string::npos)
                    std::cout << (i > start ? "\t" : "") << word;
            }
        }
        std::cout << std::endl;
    }
    msime_engine_session_free(s);
}
