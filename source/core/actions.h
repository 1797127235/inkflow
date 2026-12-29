#pragma once
#include "input.h"
#include <algorithm>
#include <utility>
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
constexpr unsigned toggleMode = 0xffff, togglePrivate = 0xfffe;
constexpr unsigned startTask = 0xfffc, toggleTask = 0xfffb;

inline std::string resolveBinding(const std::string &name, const std::string &app, const std::string &revision, std::string &route) {
    if (name.starts_with("press.") || name.starts_with("hold.") || name.starts_with("toggle.")) {
        route = name + "/" + app + "/" + revision;
        return name.substr(0, name.find('.'));
    }
    return name;
}

using BindingMap = std::map<std::string, std::string>;
// All platform adapters consume one immutable publication. Never merge
// individual fields from independent opens of runtime.conf.
struct RuntimeBindings {
    BindingMap rules, keys;
    std::string revision;
    bool read(std::istream &stream) {
        RuntimeBindings next;
        std::string line;
        while (std::getline(stream, line)) {
            if (line == "complete=1") {
                if (next.revision.size() != 64 || !next.rules.contains("catalog") ||
                    !next.rules.contains("ui_language") || !next.keys.contains("pending"))
                    return false;
                next.rules.erase("catalog");
                *this = std::move(next);
                return true;
            }
            auto eq = line.find('=');
            if (eq == std::string::npos || !eq) return false;
            auto name = line.substr(0, eq);
            auto value = line.substr(eq + 1);
            if (name == "revision") next.revision = value;
            else if (name.starts_with("key.")) next.keys[name.substr(4)] = value;
            else next.rules[name] = value;
        }
        return false;
    }
};

inline BindingMap scopedBindings(BindingMap all, const std::string &app) {
    BindingMap scoped;
    const auto prefix = "@" + app + "/";
    for (auto it = all.begin(); it != all.end();) {
        if (!it->first.starts_with("@")) { ++it; continue; }
        if (it->first.starts_with(prefix))
            scoped.emplace(it->first.substr(prefix.size()), std::move(it->second));
        it = all.erase(it);
    }
    return scoped.empty() ? std::move(all) : std::move(scoped);
}

struct ShortcutState {
    bool composing, candidates, tool, url, calculator;

    unsigned action(std::string_view name, bool plainMinus, bool chinese, bool inPath = false) const {
        if (name.empty()) return 0;
        if (name == "switch") return toggleMode;
        if (name == "private") return togglePrivate;
        if (!composing) {
            if (name == "press" || name == "hold") return startTask;
            if (name == "toggle") return toggleTask;
        }
        if (!chinese) return 0;
        if (name == "punct") return INK_PUNCT;
        if (!composing && inPath) return 0;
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
    if (app.ends_with(".exe") || app.empty() || app.size() > 128) return false;
    return std::all_of(app.begin(), app.end(), [](unsigned char c) {
        return c >= 128 || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') ||
               c == '.' || c == '_' || c == '-';
    });
#else
    return !app.empty() && app.size() <= 128 &&
           app.find_first_not_of("abcdefghijklmnopqrstuvwxyz0123456789._-") == std::string_view::npos;
#endif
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

enum class InputField { Text, Terminal, Address, Number, Private };
struct InputChoice {
    std::string app;
    InputField field = InputField::Text;
    bool english = false, remember = false, nativePanel = false;
    uint64_t generation = 0;
};
inline InputChoice chooseLanguage(const std::string &app, InputField field,
                                  std::string_view policy, bool smart, bool remember,
                                  bool english, const LanguageMemory &memory) {
    using Field = InputField;
    if (field == Field::Private) return {{}, field, true};
    const LanguageRule rule(policy, remember, english);
    InputChoice choice{app, field, rule.english, false, rule.native};
    if (smart && (field == Field::Address || field == Field::Number ||
                  (field == Field::Terminal && !rule.fixed && !rule.explicitMemory))) {
        choice.english = true;
    } else if (!app.empty() && rule.remember && (field == Field::Text || field == Field::Terminal)) {
        choice.remember = true;
        choice.english = memory.preferred(rule, app);
    }
    return choice;
}

enum class PairMode { Off, WithCursor, Provisional };
inline PairMode pairMode(bool enabled, bool cursor, bool preedit) {
    if (!enabled) return PairMode::Off;
    if (cursor) return PairMode::WithCursor;
    return preedit ? PairMode::Provisional : PairMode::Off;
}

struct DirectInput {
    bool pathInput{}, tilde{}, numeric{};
    bool direct(unsigned code, bool composing, bool paths, bool numbers) {
        if (!code) return true;
        if (composing) return false;
        return (paths && pathKey(code)) || passKey(code, numbers);
    }
  private:
    bool pathKey(unsigned code) {
        if (pathInput && (code == INK_BACK || (code > 32 && code < 127)))
            return true;
        pathInput = code == '/' && (tilde || !numeric);
        tilde = code == '~';
        if (pathInput || tilde) numeric = false;
        return pathInput || tilde;
    }
    bool passKey(unsigned code, bool numbers) {
        bool delimiter = numeric && numbers && code < 128 &&
                         std::string_view(".-:/%").find(char(code)) != std::string_view::npos;
        numeric = code >= '0' && code <= '9';
        return numeric || delimiter || code >= 256 || code == 32 || (code >= 'A' && code <= 'Z');
    }
};


inline bool matchesCloser(uint32_t code, std::string_view right) {
    return (code == ')' && right == "）") ||
           (code == ']' && (right == "】" || right == "〗")) ||
           (code == '>' && (right == "》" || right == "〉")) ||
           (code == '"' && (right == "”" || right == "』")) ||
           ((code == 39 || code == '}') && (right == "’" || right == "」"));
}

// Store only the last eligible conversion. Native callers must still match the
// actual selection and adjacent text immediately before a destructive edit.
struct Reselection {
    std::string keys, word;
    unsigned end = 0;
    uint64_t expires = 0;
    bool selecting = false;

    static bool eligible(std::string_view raw, const std::string &value, const auto &rows, auto chars) {
        if (raw.empty() || raw.size() > 24 || raw.find_first_not_of("abcdefghijklmnopqrstuvwxyz'") != raw.npos ||
            value.empty() || value.size() > 72 || std::find(rows.begin(), rows.end(), value) == rows.end())
            return false;
        for (auto ch : chars)
            if (ch < 0x3400 || ch > 0x9fff) return false;
        return true;
    }
    bool valid(bool enabled, uint64_t now) const {
        return enabled && !word.empty() && now <= expires;
    }
    bool replay(InkFrame &frame, uint64_t now, auto send) {
        for (unsigned char c : keys)
            if (!send(c) || !frame.handled || *frame.commit) return false;
        if (!frame.count || frame.tool || frame.url || keys != frame.raw) return false;
        selecting = true;
        expires = now + 30000000;
        return true;
    }
    bool partial(bool composing, bool committed) const {
        return selecting && composing == committed;
    }
};
