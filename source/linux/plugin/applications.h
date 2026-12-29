#pragma once
#include <cstdint>
#include "../../core/actions.h"

struct DirectInput {
    bool pathInput{}, tilde{}, numeric{};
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

#include <algorithm>
#include <cctype>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <map>
#include <string>

// An app ID comes from the frontend, never a window title, URL or document.
// Only explicit toggles from ordinary text fields go into the settings file.
class Applications {
    using Map = std::map<std::string, std::string>;
    using Path = std::filesystem::path;
    Path dir;
    Map rules;
    LanguageMemory memory;
    std::filesystem::file_time_type changed{};
    bool loaded = false;
    std::string uiLanguage;
    static Map read(const Path &file) {
        std::ifstream input(file);
        Map result;
        std::string line;
        while (std::getline(input, line)) {
            const auto sep = line.find('=');
            if (sep != std::string::npos && sep && line.size() <= 192)
                result[line.substr(0, sep)] = line.substr(sep + 1);
        }
        return result;
    }
    static std::string id(const std::string &app) {
        std::string name = Path(app).filename().string();
        for (char &c : name)
            c = std::tolower((unsigned char)c);
        return validAppId(name) ? name : std::string{};
    }
    bool enabled(const char *name, bool fallback = true) const {
        auto it = rules.find(name);
        return it == rules.end() ? fallback : it->second == "1";
    }
    std::string value(const std::string &key) const {
        auto it = rules.find(key);
        return it == rules.end() ? std::string() : it->second;
    }
    static bool terminal(const std::string &name) {
        for (const char *program :
             {"org.gnome.terminal", "gnome-terminal-server", "gnome-terminal", "gnome-console",
              "kgx", "org.gnome.console", "org.gnome.ptyxis", "ptyxis", "kitty", "konsole",
              "alacritty", "wezterm-gui", "foot", "xterm", "xfce4-terminal", "ghostty",
              "com.mitchellh.ghostty"})
            if (name == program)
                return true;
        return false;
    }

  public:
    enum class Field { Text, Terminal, Address, Number, Private };
    struct Choice {
        std::string app;
        Field field = Field::Text;
        bool english = false, remember = false, nativePanel = false;
        uint64_t generation = 0;
    };
    uint64_t generation = 0;
    explicit Applications(const Path &base) : dir(base.parent_path() / "inkflow-studio") {}
    void reload() {
        std::error_code ec;
        auto time = std::filesystem::last_write_time(dir / "applications.conf", ec);
        bool modesChanged = memory.reload(dir / "modes.conf");
        if (loaded && time == changed) {
            if (modesChanged) ++generation;
            return;
        }
        changed = time;
        loaded = true;
        rules = read(dir / "applications.conf");
        uiLanguage = value("ui_language");
        ++generation;
    }
    const char *tr(const char *cn, const char *tw, const char *en) const {
        return uiLanguage == "zh-CN" ? cn : uiLanguage == "zh-TW" ? tw : en;
    }
    std::string renderer() const {
        auto it = rules.find("renderer");
        if (it != rules.end() && (it->second == "native" || it->second == "cpu" ||
                                 it->second == "gpu"))
            return it->second;
        return "auto";
    }
    bool reselect() const { return enabled("reselect", false); }
    bool paired() const { return enabled("paired"); }
    bool paths() const { return enabled("paths"); }
    bool numbers() const { return enabled("numbers"); }
    Choice choose(const std::string &app, Field field) const {
        Choice c;
        c.generation = generation;
        if (field == Field::Private) {
            c.field = Field::Private;
            c.english = true;
            return c;
        }
        c.app = id(app);
        c.field = field == Field::Text && terminal(c.app) ? Field::Terminal : field;
        const auto found = rules.find("rule." + c.app);
        std::string policy = found == rules.end() ? "" : found->second;
        const LanguageRule rule(policy, enabled("remember"), enabled("english", false));
        c.nativePanel = rule.native;
        // Special fields are temporary: their language never replaces the
        // app's last explicit choice. Explicit app rules override terminal hints.
        if (enabled("smart") && (c.field == Field::Number || c.field == Field::Address)) {
            c.english = true;
            return c;
        }
        if (rule.fixed) {
            c.english = rule.english;
            return c;
        }
        if (enabled("smart") && c.field == Field::Terminal && !rule.explicitMemory) {
            c.english = true;
            return c;
        }
        c.remember = !c.app.empty() && (c.field == Field::Text || c.field == Field::Terminal) && rule.remember;
        c.english = c.remember ? memory.preferred(rule, c.app) : rule.english;
        return c;
    }
    bool remember(const Choice &choice, bool english, auto save) {
        if (!choice.remember || choice.app.empty() || choice.generation != generation)
            return true;
        return memory.save(dir / "modes.conf", choice.app, english, save);
    }
};
