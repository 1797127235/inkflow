#pragma once
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

// Settings writes the complete map by atomic rename. A changed file takes effect
// on the next key press, never halfway through a modifier tap.
template <typename Key> class Keymap {
  protected:
    std::vector<std::pair<std::string, Key>> keys;
    std::filesystem::file_time_type stamp{};
    bool loaded = false;
    std::string loadedApp;
    std::string resolve(const std::string &name) const {
        if (name.rfind("press.",0)==0 || name.rfind("hold.",0)==0 || name.rfind("toggle.",0)==0) {
            route = name + "/" + app;
            return name.substr(0,name.find('.'));
        }
        return name;
    }

  public:
    std::string app;
    mutable std::string route;
    std::string pending = "raw";
    void load(const std::string &base, auto parse) {
        std::error_code ec;
        auto file = base + "/keymap.conf";
        auto time = std::filesystem::last_write_time(file, ec);
        if (loaded && stamp == time && loadedApp == app)
            return;
        std::ifstream stream(file);
        keys.clear();
        pending = "raw";
        loaded = false;
        if (!stream)
            return;
        loadedApp = app;
        stamp = time;
        loaded = true;
        std::string line;
        const auto prefix = "@" + app + "/";
        bool scoped=false;
        while (std::getline(stream, line)) {
            if (line.starts_with("@")) {
                if (!line.starts_with(prefix)) continue;
                if (!scoped) { keys.clear(); scoped=true; }
                line.erase(0,prefix.size());
            }
            auto n = line.find('=');
            if (n == std::string::npos)
                continue;
            auto name = line.substr(0, n), value = line.substr(n + 1);
            if (name == "pending") {
                pending = value;
                continue;
            }
            std::istringstream alternatives(value);
            while (std::getline(alternatives, value, ',')) {
                if (auto key = parse(value))
                    keys.emplace_back(name, *key);
            }
        }
    }
};
