#pragma once
#include <fcitx/globalconfig.h>
#include <fcitx-utils/key.h>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>
#include <vector>

// Settings writes the complete map by atomic rename. A changed file takes effect
// on the next key press, never halfway through a modifier tap.
class Shortcuts {
    using Key = fcitx::Key;
    std::vector<std::pair<std::string, Key>> keys;
    std::filesystem::file_time_type stamp{};
    bool loaded = false;

  public:
    std::string pending = "raw";
    void reload(const std::string &base) {
        std::error_code ec;
        auto file = base + "/keymap.conf";
        auto time = std::filesystem::last_write_time(file, ec);
        if (loaded && stamp == time)
            return;
        std::ifstream stream(ec ? base + "/app/shortcuts.conf" : file);
        if (!stream)
            return;
        keys.clear();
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
                auto key = Key(value);
                // Shift+letter is normalised to the *supplied* case by Fcitx.
                if (key.states().test(fcitx::KeyState::Shift) && key.sym() >= FcitxKey_a &&
                    key.sym() <= FcitxKey_z)
                    key = Key(static_cast<fcitx::KeySym>(key.sym() - FcitxKey_a + FcitxKey_A),
                              key.states());
                key = key.normalize();
                if (key.sym() != FcitxKey_None)
                    keys.emplace_back(name, key);
            }
        }
    }
    static bool reserved(Key key, const fcitx::GlobalConfig &g) {
        for (const auto *list :
             {&g.triggerKeys(), &g.altTriggerKeys(), &g.activateKeys(), &g.deactivateKeys(),
              &g.enumerateForwardKeys(), &g.enumerateBackwardKeys(), &g.enumerateGroupForwardKeys(),
              &g.enumerateGroupBackwardKeys(), &g.togglePreeditKeys()})
            if (key.checkKeyList(*list))
                return true;
        return false;
    }
    std::string lookup(Key key, const fcitx::GlobalConfig &g) const {
        if (reserved(key, g))
            return {};
        for (const auto &[action, binding] : keys)
            if (key.check(binding))
                return action;
        return {};
    }
};
