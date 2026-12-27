#pragma once
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <iomanip>
#include <iostream>
extern "C" {
#include <msime_engine.h>
}
namespace {
using std::string;
template <class T> T init() {
    T x{};
    x.struct_size = sizeof x;
    return x;
}
string copy(msime_engine_str x) { return x.len ? string(x.ptr, x.len) : string(); }
msime_engine_str borrow(const string &v) { return {v.data(), v.size()}; }

struct Options {
    string scheme = "quanpin";
    unsigned count = 5;
    bool chinese = true, fuzzy = false, correct = false;
    bool operator==(const Options &) const = default;
    static Options load(const string &path) {
        Options o;
        std::ifstream f(path);
        string line;
        while (std::getline(f, line)) {
            if (line == "scheme=xiaohe" || line == "scheme=ziranma" || line == "scheme=microsoft" ||
                line == "scheme=shoudao" || line == "scheme=smart_abc")
                o.scheme = line.substr(7);
            if (line == "count=3" || line == "count=4")
                o.count = line.back() - '0';
            if (line == "chinese=0")
                o.chinese = false;
            if (line == "fuzzy=1")
                o.fuzzy = true;
            if (line == "correct=1")
                o.correct = true;
        }
        return o;
    }
};
struct EnginePaths {
    string paths;
    EnginePaths(const string &base, const string &work) {
        string data = base + "/resources", user = work + "/state", cache = work + "/cache";
        auto p = init<msime_engine_paths>();
        p.resources = borrow(data);
        p.user_data = borrow(user);
        p.cache = borrow(cache);
        char *d = nullptr;
        if (msime_engine_prepare_runtime(&p, "quanpin-2_0_41", sizeof("quanpin-2_0_41") - 1, &d) !=
            MSIME_ENGINE_OK) {
            std::cerr << "InkFlow: " << msime_engine_last_error() << '\n';
            return;
        }
        std::ostringstream a;
        a << R"("paths":{"resources":)" << std::quoted(data) << R"(,"user_data":)" << std::quoted(user)
          << R"(,"cache":)" << std::quoted(cache) << R"(,"dictionaries":)" << std::quoted(d) << "}";
        msime_engine_string_free(d);
        paths = a.str();
    }
    string config(const Options &o) const {
        if (paths.empty())
            return {};
        std::ostringstream a;
        a << std::boolalpha
          << R"({"version":1,"learning":false,"personal_context":false,"next_word_prediction":false,"helpcode":{"enabled":false},)";
        if (o.scheme == "quanpin")
            a << R"("scheme":"quanpin",)";
        else
            a << R"("scheme":"shuangpin","shuangpin":{"profile":)" << std::quoted(o.scheme) << "},";
        a << R"("first_page_rows":)" << o.count << R"(,"punctuation":{"chinese":)" << o.chinese
          << R"(,"paired":true,"lock":")" << (o.chinese ? "chinese" : "ascii")
          << R"("},"fuzzy_pinyin":)" << (o.fuzzy ? R"(["z_zh","c_ch","s_sh"])" : "[]")
          << R"(,"autocorrect":)" << (o.correct ? R"(["transposition","neighbor"])" : "[]")
          << "," << paths << "}";
        return a.str();
    }
};
} // namespace
