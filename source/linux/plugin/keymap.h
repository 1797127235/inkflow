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

  public:
    std::string pending = "raw";
    void load(const std::string &base, auto parse) {
        std::error_code ec;
        auto file = base + "/keymap.conf";
        auto time = std::filesystem::last_write_time(file, ec);
        if (loaded && stamp == time)
            return;
        std::ifstream stream(file);
        keys.clear();
        pending = "raw";
        loaded = false;
        if (!stream)
            return;
        stamp = time;
        loaded = true;
        std::string line;
        while (std::getline(stream, line)) {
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
