#pragma once
#include <cstdint>
#include "../../core/actions.h"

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
    using Path = std::filesystem::path;
    Path dir;
    LanguageMemory memory;
    std::filesystem::file_time_type changed{};
    bool loaded = false;
    std::string uiLanguage;
    static std::string id(const std::string &app) {
        std::string name = Path(app).filename().string();
        for (char &c : name)
            c = std::tolower((unsigned char)c);
        return validAppId(name) ? name : std::string{};
    }
    bool enabled(const char *name, bool fallback = true) const {
        auto it = bindings.rules.find(name);
        return it == bindings.rules.end() ? fallback : it->second == "1";
    }
    std::string value(const std::string &key) const {
        auto it = bindings.rules.find(key);
        return it == bindings.rules.end() ? std::string() : it->second;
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
    using Field = InputField;
    using Choice = InputChoice;
    RuntimeBindings bindings;
    uint64_t generation = 0;
    explicit Applications(const Path &base) : dir(base.parent_path() / "inkflow-studio") {}
    void reload() {
        std::error_code ec;
        auto time = std::filesystem::last_write_time(dir / "runtime.conf", ec);
        bool modesChanged = memory.reload(dir / "modes.conf");
        if (loaded && time == changed) {
            if (modesChanged) ++generation;
            return;
        }
        std::ifstream stream(dir / "runtime.conf");
        RuntimeBindings next;
        if (!next.read(stream)) {
            if (modesChanged) ++generation;
            return;
        }
        // A new plugin catalog should not cancel unrelated active tasks.
        if (!loaded || modesChanged || bindings.rules != next.rules) ++generation;
        bindings = std::move(next);
        changed = time;
        loaded = true;
        uiLanguage = value("ui_language");
    }
    const char *tr(const char *cn, const char *tw, const char *en) const {
        return uiLanguage == "zh-CN" ? cn : uiLanguage == "zh-TW" ? tw : en;
    }
    std::string renderer() const {
        auto it = bindings.rules.find("renderer");
        if (it != bindings.rules.end() && (it->second == "native" || it->second == "cpu" ||
                                 it->second == "gpu"))
            return it->second;
        return "auto";
    }
    bool reselect() const { return enabled("reselect", false); }
    bool paired() const { return enabled("paired"); }
    bool paths() const { return enabled("paths"); }
    bool numbers() const { return enabled("numbers"); }
    Choice choose(const std::string &app, Field field) const {
        auto name = id(app);
        if (field == Field::Text && terminal(name)) field = Field::Terminal;
        auto choice = chooseLanguage(name, field, value("rule." + name), enabled("smart"),
                                     enabled("remember"), enabled("english", false), memory);
        choice.generation = generation;
        return choice;
    }
    bool remember(const Choice &choice, bool english, auto save) {
        if (!choice.remember || choice.app.empty() || choice.generation != generation)
            return true;
        return memory.save(dir / "modes.conf", choice.app, english, save);
    }
};
