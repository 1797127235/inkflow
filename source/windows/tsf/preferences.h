#pragma once
#include "keys.h"
#include "../../core/actions.h"

#include <map>
#include <string>


// Only frontend controls and application bindings are read by the injected DLL.
// The vocabulary, dictionaries, MCP permissions and themes stay out of process.
class Preferences {
    std::wstring root;
    std::string app;
    ULONGLONG checkAt{};
    std::map<std::string, std::string> shortcuts;
    std::string language, uiCode, revision;
    FILETIME stamp{};
    RuntimeBindings snapshot;
    bool dirty = true;
    bool update();
    LanguageMemory memory;
    bool remember{}, initialized{};
    unsigned tapped{};
  public:
    bool smart = true, native{}, panelPreedit{}, paired = true;
    mutable std::string route;
    std::string pending = "raw";
    Preferences();
    static std::string applicationId(std::wstring name);
    const std::string &application() const { return app; }
    unsigned ruleId{};
    void targetChanged() { dirty = true; checkAt = 0; }
    void refresh(bool &chinese);
    void saveMode(bool chinese);
    std::string uiLanguage();
    unsigned key(WPARAM vk, const ShortcutState &state, bool chinese, unsigned mods, bool caps) const;
    static unsigned modifier(WPARAM vk, LPARAM flags);
    unsigned pluginAction(unsigned modifier) const;
    void track(WPARAM vk, LPARAM flags);
    bool released(WPARAM vk, LPARAM flags, bool consume);
};
