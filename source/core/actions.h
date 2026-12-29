#pragma once
#include "input.h"
#include <string_view>
#include <map>
#include <filesystem>
#include <fstream>
#include <string>

inline unsigned pendingAction(std::string_view policy) {
    if (policy == "finish") return INK_FINISH;
    if (policy == "raw") return INK_COMMIT_RAW;
    return 0;
}

// These two local commands become a token-checked INK_PICK on the frontend.
constexpr unsigned pickSecond = 0xfffa, pickThird = 0xfff9;
inline unsigned pickRow(unsigned action) { return action == pickSecond ? 1 : 2; }

// Native frontends resolve physical chords. The same named command must
// apply to the same kind of composition on all of them.
struct ShortcutState {
    bool composing, candidates, tool, url, calculator;

    unsigned action(std::string_view name, bool plainMinus) const {
        if (name.empty()) return 0;
        if (!composing) {
            if (name == "unicode") return INK_UNICODE;
            if (name == "calc") return INK_EXPRESSION;
            if (name == "date") return INK_DATE;
            if (name == "chaizi") return INK_CHAIZI;
            return 0;
        }
        if (!tool && !url) {
            if (name == "expand" && candidates) return INK_EXPAND;
            if (name == "erase_syllable") return INK_ERASE_SYLLABLE;
            if (name == "syllable_left") return INK_SYLLABLE_LEFT;
            if (name == "syllable_right") return INK_SYLLABLE_RIGHT;
        }
        if (!candidates) return 0;
        if (name == "second") return pickSecond;
        if (name == "third") return pickThird;
        if (name == "first") return INK_FIRST;
        if (name == "last") return INK_LAST;
        if (name == "remove") return INK_REMOVE;
        if (name == "prev" || name == "next") {
            if (calculator && plainMinus) return '-';
            return name == "prev" ? INK_PREV : INK_NEXT;
        }
        return 0;
    }
};

struct DeleteConfirmation {
    uint64_t token{}, until{};
    bool confirm(uint64_t page, uint64_t nowMs) {
        if (page && page == token && nowMs < until) {
            token = 0;
            return true;
        }
        token = page;
        until = nowMs + 2500;
        return false;
    }
};

inline bool validAppId(std::string_view app) {
#ifdef _WIN32
    if (app.ends_with(".exe")) return false;
#endif
    return !app.empty() && app.size() <= 128 &&
           app.find_first_not_of("abcdefghijklmnopqrstuvwxyz0123456789._-") == std::string_view::npos;
}

using AppModes = std::map<std::string, std::string>;
struct LanguageRule {
    bool native, fixed, explicitMemory, remember, english;
    LanguageRule(std::string_view policy, bool memory, bool defaultEnglish) {
        native = policy == "native" || policy.ends_with("-native");
        if (policy.ends_with("-native")) policy.remove_suffix(7);
        fixed = policy == "zh" || policy == "en";
        explicitMemory = policy == "remember";
        remember = !fixed && (explicitMemory || memory);
        english = fixed ? policy == "en" : defaultEnglish;
    }
    bool preferred(const AppModes &modes, const std::string &app) const {
        auto found = modes.find(app);
        return found == modes.end() ? english : found->second == "en";
    }
};

// A settings edit and a change to remembered languages are independent.
// Never replace unreadable memory with the choices from just this process.
class LanguageMemory {
    using Path = std::filesystem::path;
    std::filesystem::file_time_type stamp{};
    bool loaded{}, present{};
    AppModes modes;
    bool refresh(const Path &file) {
        std::error_code ec;
        auto time = std::filesystem::last_write_time(file, ec);
        const bool exists = !ec;
        if (ec && ec != std::errc::no_such_file_or_directory) return false;
        if (loaded && present == exists && stamp == time) return true;
        AppModes next;
        if (exists) {
            if (std::filesystem::file_size(file, ec) > 256 * 132 || ec) return false;
            std::ifstream input(file);
            std::string line;
            while (std::getline(input, line)) {
                auto eq = line.find('=');
                if (!eq || eq > 128) return false;
                auto name = line.substr(0, eq), value = line.substr(eq + 1);
                if (!validAppId(name) ||
                    (value != "zh" && value != "en") || next.size() >= 256 ||
                    !next.emplace(name, value).second) return false;
            }
            if (!input.eof() || input.bad()) return false;
        }
        modes.swap(next);
        loaded = true;
        present = exists;
        stamp = time;
        ++revision;
        return true;
    }
  public:
    uint64_t revision{};
    bool reload(const Path &file) {
        auto before = revision;
        return refresh(file) && revision != before;
    }
    bool preferred(const LanguageRule &rule, const std::string &app) const {
        return rule.preferred(modes, app);
    }
    bool save(const Path &file, const std::string &app, bool english, auto write) {
        if (!validAppId(app) || !refresh(file)) return false;
        auto next = modes;
        if (next.size() >= 256 && !next.count(app)) next.erase(next.begin());
        next[app] = english ? "en" : "zh";
        if (next == modes) return true;
        std::string text;
        for (const auto &[name, value] : next)
            text += name + "=" + value + "\n";
        if (!write(text)) return false;
        loaded = false;
        return refresh(file);
    }
};
