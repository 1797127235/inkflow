// Same ABI and fixed, local corpus for both revisions. Pass an empty, disposable
// directory (never the installed profile). Print aggregates only.
#include "input.h"
#include <algorithm>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <string>
#include <vector>

using namespace std::chrono;
namespace fs = std::filesystem;
using Times = std::vector<double>;

static void report(const char *name, Times ticks) {
    std::sort(ticks.begin(), ticks.end());
    std::cout << name << " n=" << ticks.size() << " p50_us=" << ticks[ticks.size() / 2]
              << " p95_us=" << ticks[(ticks.size() * 95 + 99) / 100 - 1] << "\n";
}
int main(int argc, char **argv) {
    if (argc != 3 || !fs::is_empty(argv[2]))
        return 1;
    fs::path work = fs::absolute(argv[2]), profile = work / "personal";
    std::ofstream(work / "input.conf") << "personal=1\nlearning=0\n";
    auto rt = ink_runtime_new(argv[1], work.c_str(), profile.c_str());
    if (!rt)
        return 2;
    auto session = ink_session_new(rt);
    if (!session)
        return 3;
    Times first, others, select;
    InkFrame frame{};
    for (int cycle = -1; cycle < 12; ++cycle) {
        for (auto [keys, word] : {std::pair{"nihao", "你好"},
                                  {"shurufa", "输入法"},
                                  {"jintianxierustdaima", "今天写 Rust 代码"},
                                  {"womingtianzaoshangqugongsi", "我明天早上去公司"},
                                  {"srf", "输入法"},
                                  {"nihoa", "你好"}}) {
            bool initial = true;
            for (char key : std::string(keys) + " ") {
                auto before = steady_clock::now();
                if (ink_key(session, key, 0, frame.token, 0, &frame) != 0 || !frame.handled)
                    return 4;
                auto us = duration<double, std::micro>(steady_clock::now() - before).count();
                if (cycle >= 0)
                    (initial ? first : key == ' ' ? select : others).push_back(us);
                initial = false;
            }
            if (std::string(frame.commit) != word || *frame.raw)
                return 5;
        }
    }
    report("first", first);
    report("continued", others);
    report("selection", select);
    ink_session_free(session);
    ink_runtime_free(rt);
    ink_shutdown();
}
