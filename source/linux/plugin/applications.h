#pragma once
#include <fcitx/inputcontext.h>
#include <fcitx-utils/standardpaths.h>
#include <fcitx-utils/capabilityflags.h>
#include <algorithm>
#include <cctype>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <map>
#include <string>
#include <unistd.h>

// An app ID comes from the frontend, never a window title, URL or document.
// Only explicit toggles from ordinary text fields go into the settings file.
class Applications {
    using Map = std::map<std::string, std::string>;
    using Path = std::filesystem::path;
    Path dir;
    Map rules, modes;
    std::filesystem::file_time_type changed{};
    bool loaded = false;
    std::string uiLanguage;
    static std::string systemLanguage() {
        for (auto name : {"LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"}) {
            const char *env = std::getenv(name);
            if (!env || !*env) continue;
            std::string code(env);
            code = code.substr(0, code.find_first_of(".@:"));
            for (auto &ch : code)
                ch = ch == '_' ? '-' : char(std::tolower(static_cast<unsigned char>(ch)));
            if (code != "zh" && !code.starts_with("zh-")) return "en";
            if (code.starts_with("zh-hant") || code == "zh-tw" || code == "zh-hk" || code == "zh-mo")
                return "zh-TW";
            return "zh-CN";
        }
        return "en";
    }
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
        if (name.empty() || name.size() > 128)
            return {};
        for (char &c : name) {
            if (!std::isalnum((unsigned char)c) && c != '.' && c != '-' && c != '_')
                return {};
            c = std::tolower((unsigned char)c);
        }
        return name;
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
        std::string scene, theme;
        bool paired = true;
        bool english = false, remember = false, nativePanel = false;
        uint64_t generation = 0;
    };
    uint64_t generation = 0;
    explicit Applications(const Path &base) : dir(base.parent_path() / "inkflow-studio") {}
    void reload() {
        std::error_code ec;
        auto time = std::filesystem::last_write_time(dir / "applications.conf", ec);
        if (loaded && time == changed)
            return;
        changed = time;
        loaded = true;
        rules = read(dir / "applications.conf");
        uiLanguage = value("ui_language");
        if (uiLanguage.empty() || uiLanguage == "auto")
            uiLanguage = systemLanguage();
        modes = read(dir / "modes.conf");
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
    bool context() const { return enabled("surrounding", false); }
    bool paired() const { return enabled("paired"); }
    bool paths() const { return enabled("paths"); }
    bool numbers() const { return enabled("numbers"); }
    Choice choose(const std::string &app, fcitx::CapabilityFlags flags) const {
        using F = fcitx::CapabilityFlag;
        Choice c;
        c.generation = generation;
        if (flags.test(F::Password) || flags.test(F::Sensitive) || flags.test(F::Disable)) {
            c.field = Field::Private;
            c.english = true;
            return c;
        }
        c.app = id(app);
        if (flags.test(F::Digit) || flags.test(F::Number) || flags.test(F::Dialable) ||
            flags.test(F::Date) || flags.test(F::Time))
            c.field = Field::Number;
        else if (flags.test(F::Email) || flags.test(F::Url))
            c.field = Field::Address;
        else if (flags.test(F::Terminal) || terminal(c.app))
            c.field = Field::Terminal;
        const auto found = rules.find("rule." + c.app);
        std::string policy = found == rules.end() ? "" : found->second;
        c.nativePanel = policy == "native" || policy.ends_with("-native");
        if (policy.ends_with("-native"))
            policy.resize(policy.size() - 7);
        c.scene = value("manual");
        if (c.scene.empty())
            c.scene = value("scene." + c.app);
        c.paired = paired();
        if (!c.scene.empty()) {
            auto lang = value("language." + c.scene);
            if (!lang.empty() && lang != "default")
                policy = lang;
            c.theme = value("theme." + c.scene);
            auto pairing = value("paired." + c.scene);
            if (!pairing.empty())
                c.paired = pairing == "1";
        }
        // Special fields are temporary: their language never replaces the
        // app's last explicit choice. Explicit app rules override terminal hints.
        if (enabled("smart") && (c.field == Field::Number || c.field == Field::Address)) {
            c.english = true;
            return c;
        }
        if (policy == "zh" || policy == "en") {
            c.english = policy == "en";
            return c;
        }
        if (enabled("smart") && c.field == Field::Terminal && policy != "remember") {
            c.english = true;
            return c;
        }
        c.english = enabled("english", false);
        c.remember = !c.app.empty() && (c.field == Field::Text || c.field == Field::Terminal) &&
                     (policy == "remember" || enabled("remember"));
        if (c.remember) {
            auto it = modes.find(c.app);
            if (it != modes.end())
                c.english = it->second == "en";
        }
        return c;
    }
    bool remember(const Choice &choice, bool english) {
        if (!choice.remember || choice.app.empty() || choice.generation != generation)
            return true;
        if (modes.size() >= 256 && !modes.count(choice.app))
            modes.erase(modes.begin());
        modes[choice.app] = english ? "en" : "zh";
        std::string text;
        for (auto &[name, value] : modes)
            if (!name.empty() && id(name) == name && (value == "en" || value == "zh"))
                text += name + "=" + value + "\n";
        return fcitx::StandardPaths::global().safeSave(
            fcitx::StandardPathsType::Data, "inkflow-studio/modes.conf",
            [&](int fd) { return ::write(fd, text.data(), text.size()) == (ssize_t)text.size(); });
    }
};
