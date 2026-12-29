#pragma once
#include "../../core/actions.h"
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
    std::string revision;
    std::string loadedApp;
    std::string resolve(const std::string &name) const {
        return resolveBinding(name, app, revision, route);
    }

  public:
    std::string app;
    mutable std::string route;
    std::string pending = "raw";
    void load(const RuntimeBindings &snapshot, auto parse) {
        if (revision == snapshot.revision && loadedApp == app) return;
        keys.clear();
        pending = "raw";
        loadedApp = app;
        revision = snapshot.revision;
        std::string line;
        for (const auto &[name, value] : scopedBindings(snapshot.keys, app)) {
            if (name == "pending") {
                pending = value;
                continue;
            }
            std::istringstream alternatives(value);
            while (std::getline(alternatives, line, ',')) {
                if (auto key = parse(line))
                    keys.emplace_back(name, *key);
            }
        }
    }
};
