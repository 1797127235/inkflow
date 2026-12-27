#pragma once
#include "keys.h"
#include <map>
#include <string>

constexpr unsigned togglePrivate = 0xfffe, cycleTheme = 0xfffd;

// Only frontend controls and application bindings are read by the injected DLL.
// The vocabulary, dictionaries, MCP permissions and themes stay out of process.
class Preferences {
    std::wstring root;
    std::string app;
    ULONGLONG checkAt{};
    std::map<std::string, std::string> shortcuts;
    std::string language, uiCode;
    FILETIME uiStamp{};
    bool remember{}, initialized{};
    unsigned tapped{};
  public:
    bool smart = true, native{}, paired = true, soundEnabled{};
    std::string scene, theme, pending = "raw";
    Preferences();
    void refresh(bool &chinese);
    void saveMode(bool chinese) const;
    void cycle() const;
    std::string uiLanguage();
    unsigned key(WPARAM vk, bool active, bool chinese, unsigned mods, bool caps) const;
    void track(WPARAM vk, LPARAM flags);
    bool released(WPARAM vk, LPARAM flags, bool consume);
};
