// Preview uses the same core with no access to the installed personal profile.
#include "../../core/input.h"
#include <cstdlib>
#include <iostream>
#include <memory>
#include <string>
int main(int argc, char **argv) {
    if (argc != 3)
        return 1;
    auto resources = std::string(argv[1]) + "/resources";
    std::unique_ptr<InkRuntime, decltype(&ink_runtime_free)> runtime{
        ink_runtime_new(resources.c_str(), argv[2], nullptr), ink_runtime_free};
    std::unique_ptr<InkSession, decltype(&ink_session_free)> session{ink_session_new(runtime.get(), PANEL_MAX_CANDIDATES),
                                                                     ink_session_free};
    if (!session)
        return 2;
    std::string line;
    while (std::getline(std::cin, line)) {
        unsigned long page = 1;
        auto sep = line.find('\t');
        if (sep != std::string::npos) {
            page = std::strtoul(line.c_str() + sep + 1, nullptr, 10);
            line.resize(sep);
        }
        ink_clear(session.get());
        InkFrame frame{};
        bool ok = line.size() <= 80 && page <= 10000;
        auto key = [&](uint32_t k) { return ink_key(session.get(), k, 0, 0, 0, &frame) == 0; };
        for (unsigned char c : line) {
            if (!ok || !((c >= 'a' && c <= 'z') || c == '\'' || c == ';') || !key(c)) {
                ok = false;
                break;
            }
        }
        for (unsigned long i = 1; ok && i < page; ++i) {
            auto prev = frame.offset;
            ok = key(INK_NEXT) && frame.offset != prev;
        }
        for (uint32_t i = 0; ok && i < frame.count; ++i) {
            const std::string word(frame.words[i]);
            if (word.find_first_of("\t\r\n") == std::string::npos)
                std::cout << (i ? "\t" : "") << word;
        }
        std::cout << std::endl;
    }
}
