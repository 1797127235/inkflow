// Replay the same UTF-8 fixtures against two builds via the stable C ABI.
#include "input.h"
#include <algorithm>
#include <chrono>
#include <fstream>
#include <iostream>
#include <map>
#include <sstream>
#include <string>
#include <vector>

struct Score {
    unsigned n = 0, top = 0, five = 0, committed = 0;
};

int main(int argc, char **argv) {
    if (argc != 3)
        return 1;
    auto *rt = ink_runtime_new(argv[1], argv[2], nullptr);
    if (!rt)
        return 2;
    auto *s = ink_session_new(rt);
    if (!s)
        return 3;
    std::vector<long long> times;
    std::map<std::string, Score> scores;
    for (std::string line; std::getline(std::cin, line);) {
        if (line.empty() || line[0] == '#')
            continue;
        std::istringstream in(line);
        std::string group, keys, want, context;
        std::getline(in, group, '\t');
        std::getline(in, keys, '\t');
        std::getline(in, want, '\t');
        std::getline(in, context);
        if (group.empty() || keys.empty() || want.empty() || context.find('\t') != std::string::npos)
            return 4;
        ink_clear(s);
        if (!context.empty())
            ink_preceding(s, context.c_str());
        InkFrame f{};
        for (unsigned char c : keys) {
            using namespace std::chrono;
            const auto start = steady_clock::now();
            if (ink_key(s, c, 0, 0, 0, &f) || !f.handled || *f.commit || f.diagnostic) {
                std::cerr << "failed to compose " << keys << " at " << c << '\n';
                return 5;
            }
            times.push_back(duration_cast<microseconds>(steady_clock::now() - start).count());
        }
        bool match = false;
        for (unsigned i = 0; i < std::min(f.count, 5u); ++i)
            match |= want == f.words[i];
        const bool first = f.count && want == f.words[0];
        if (!first)
            std::cout << "miss\t" << group << '\t' << keys << '\t' << want << '\t'
                      << (f.count ? f.words[0] : "-") << '\t' << context << '\n';
        if (ink_key(s, ' ', 0, 0, 0, &f) || f.diagnostic)
            return 6;
        for (auto *r : {&scores[group], &scores["ALL"]}) {
            ++r->n;
            r->top += first;
            r->five += match;
            r->committed += f.handled && !*f.raw && want == f.commit;
        }
    }
    if (times.empty())
        return 7;
    std::sort(times.begin(), times.end());
    for (auto &[name, r] : scores)
        std::cout << name << " n=" << r.n << " top=" << r.top << " five=" << r.five
                  << " space=" << r.committed << '\n';
    auto percentile = [&](size_t p) { return times[(times.size() * p - 1) / 100]; };
    std::cout << "keys=" << times.size() << " p50_us=" << percentile(50)
              << " p95_us=" << percentile(95) << " p99_us=" << percentile(99) << '\n';
    std::ifstream mem("/proc/self/smaps_rollup");
    for (std::string l; std::getline(mem, l);)
        if (l.starts_with("Pss:"))
            std::cout << l << '\n';
    ink_session_free(s);
    ink_runtime_free(rt);
    return ink_shutdown();
}
