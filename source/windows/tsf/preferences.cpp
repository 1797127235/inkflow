#include "preferences.h"
#include <cctype>
#include <sstream>

namespace {
using Fields = std::map<std::string, std::string>;

std::string read(const std::wstring &path) {
    HANDLE file = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE |
        FILE_SHARE_DELETE, nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE)
        return {};
    DWORD length = GetFileSize(file, nullptr), got{};
    std::string data;
    if (length <= 1200000) {
        data.resize(length);
        if (!ReadFile(file, data.data(), length, &got, nullptr) || got != length)
            data.clear();
    }
    CloseHandle(file);
    return data;
}

Fields load(const std::wstring &path) {
    std::istringstream lines(read(path));
    Fields result;
    std::string line;
    while (std::getline(lines, line)) {
        auto eq = line.find('=');
        if (eq != std::string::npos)
            result[line.substr(0, eq)] = line.substr(eq + 1);
    }
    return result;
}

bool put(const std::wstring &path, const std::string &data) {
    auto tmp = path + L"." + std::to_wstring(GetCurrentProcessId()) + L"." +
        std::to_wstring(GetCurrentThreadId()) + L".tmp";
    HANDLE f = CreateFileW(tmp.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (f == INVALID_HANDLE_VALUE)
        return false;
    DWORD wrote{};
    BOOL ok = WriteFile(f, data.data(), DWORD(data.size()), &wrote, nullptr);
    CloseHandle(f);
    if (!ok || wrote != data.size() ||
        !MoveFileExW(tmp.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING)) {
        DeleteFileW(tmp.c_str());
        return false;
    }
    return true;
}
}

unsigned Preferences::modifier(WPARAM vk, LPARAM flags) {
    if (vk == VK_SHIFT)
        return MapVirtualKeyW((flags >> 16) & 255, MAPVK_VSC_TO_VK_EX);
    if (vk == VK_CONTROL)
        return (flags & (1 << 24)) ? VK_RCONTROL : VK_LCONTROL;
    if (vk == VK_MENU)
        return (flags & (1 << 24)) ? VK_RMENU : VK_LMENU;
    return vk >= VK_LSHIFT && vk <= VK_RMENU ? unsigned(vk) : 0;
}

Preferences::Preferences() {
    wchar_t path[4096]{};
    DWORD n = GetEnvironmentVariableW(L"LOCALAPPDATA", path, ARRAYSIZE(path));
    if (n && n < ARRAYSIZE(path))
        root = std::wstring(path) + L"\\InkFlow\\";
    n = GetModuleFileNameW(nullptr, path, ARRAYSIZE(path));
    if (n == 0 || n >= ARRAYSIZE(path))
        return;
    std::wstring name(path);
    name.erase(0, name.find_last_of(L'\\') + 1);
    for (auto ch : name) {
        if (ch >= 128 || !(std::isalnum(ch) || ch == '_' || ch == '-' || ch == '.')) {
            app.clear();
            return;
        }
        app.push_back(char(std::tolower(ch)));
    }
    if (app.ends_with(".exe"))
        app.resize(app.size() - 4);
    if (!validAppId(app)) app.clear();
}

std::string Preferences::uiLanguage() {
    if (!root.empty()) {
        // The tray polls once per second. Only parse a new configuration.
        auto path = root + L"studio\\applications.conf";
        WIN32_FILE_ATTRIBUTE_DATA attrs{};
        if (GetFileAttributesExW(path.c_str(), GetFileExInfoStandard, &attrs)) {
            if (CompareFileTime(&attrs.ftLastWriteTime, &uiStamp) != 0) {
                uiCode = load(path)["ui_language"];
                uiStamp = attrs.ftLastWriteTime;
            }
            if (uiCode == "zh-CN" || uiCode == "zh-TW" || uiCode == "en") return uiCode;
        }
    }
    return "en";
}

void Preferences::refresh(bool &chinese) {
    auto now = GetTickCount64();
    if (now < checkAt || root.empty())
        return;
    checkAt = now + 350;
    auto studio = root + L"studio\\";
    shortcuts = load(studio + L"keys.conf");
    Fields scoped;
    const auto prefix = "@" + app + "/";
    for(const auto &[k,v] : shortcuts)
        if(k.rfind(prefix,0)==0) scoped[k.substr(prefix.size())]=v;
    if (!scoped.empty()) shortcuts=std::move(scoped);
    pending = shortcuts.count("pending") ? shortcuts.at("pending") : "raw";
    auto conf = load(studio + L"applications.conf");
    auto rule = conf.find("rule." + app);
    auto policy = rule != conf.end() ? rule->second : std::string{};
    const LanguageRule pref(policy, conf["remember"] != "0", conf["english"] == "1");
    native = conf["renderer"] == "native" || pref.native;
    auto preedit = conf.find("preedit." + app);
    panelPreedit = (preedit == conf.end() ? conf["preedit"] : preedit->second) == "panel";
    smart = conf["smart"] != "0";
    paired = conf["paired"] != "0";
    remember = !app.empty() && pref.remember;
    auto next = policy + "/" + conf["english"] + "/" + conf["remember"];
    bool changed = memory.reload(studio + L"modes.conf");
    if (!initialized || language != next || (remember && changed)) {
        initialized = true;
        language = next;
        chinese = !(remember ? memory.preferred(pref, app) : pref.english);
    }
}

void Preferences::saveMode(bool chinese) {
    if (!remember || root.empty())
        return;
    auto path = root + L"studio\\modes.conf";
    memory.save(path, app, !chinese, [&](const std::string &text) { return put(path, text); });
}

unsigned Preferences::pluginAction(unsigned key) const {
    auto it = shortcuts.find(std::to_string(key));
    if (it == shortcuts.end()) return 0;
    if (it->second.rfind("hold.",0)==0) { route=it->second+"/"+app; return startTask; }
    if (it->second.rfind("toggle.",0)==0) { route=it->second+"/"+app; return toggleTask; }
    return 0;
}

void Preferences::track(WPARAM vk, LPARAM flags) {
    auto key = modifier(vk, flags);
    if (key && flags & (1L << 30))
        return;
    if (!key) {
        tapped = 0;
        return;
    }
    auto it = shortcuts.find(std::to_string(key));
    tapped = it != shortcuts.end() && it->second == "switch" ? key : 0;
}
bool Preferences::released(WPARAM vk, LPARAM flags, bool consume) {
    bool ok = tapped && tapped == modifier(vk, flags);
    if (consume)
        tapped = 0;
    return ok;
}

unsigned Preferences::key(WPARAM vk, const ShortcutState &state, bool chinese, unsigned mods, bool caps) const {
    const bool active = state.composing;
    if (vk >= VK_LSHIFT && vk <= VK_RMENU)
        return 0;
    auto found = shortcuts.find(std::to_string(unsigned(vk) | (mods << 8)));
    if (found != shortcuts.end() && !(state.url && !mods)) {
        const auto &action = found->second;
        if (action == "switch") return toggleMode;
        if (action == "private") return togglePrivate;
        if (!active && (action.rfind("hold.",0)==0 || action.rfind("press.",0)==0)) { route=action+"/"+app; return startTask; }
        if (!active && action.rfind("toggle.",0)==0) { route=action+"/"+app; return toggleTask; }
        if (chinese && action == "punct") return INK_PUNCT;
        if (chinese) {
            if (auto code = state.action(action, vk == VK_OEM_MINUS && !mods))
                return code;
        }
    }
    if (!chinese || (mods & 7))
        return 0;
    const bool shift = mods & 8;
    if (active && vk == VK_RETURN)
        return INK_ENTER;
    if (shift && vk >= '0' && vk <= '9')
        return ")!@#$%^&*("[vk-'0'];
    if (shift && active && vk >= 'A' && vk <= 'Z')
        return unsigned(vk);
    switch (vk) {
    case VK_OEM_MINUS: return shift ? '_' : '-';
    case VK_OEM_PLUS: return shift ? '+' : '=';
    case VK_OEM_1: return shift ? ':' : ';';
    case VK_OEM_2: return shift ? '?' : '/';
    case VK_OEM_3: return shift ? '~' : '`';
    case VK_OEM_4: return shift ? '{' : '[';
    case VK_OEM_5: return shift ? '|' : '\\';
    case VK_OEM_6: return shift ? '}' : ']';
    case VK_OEM_7: return shift ? '"' : '\'';
    case VK_OEM_COMMA: return shift ? '<' : ',';
    case VK_OEM_PERIOD: return shift ? '>' : '.';
    }
    if (shift || caps)
        return 0;
    if (vk >= 'A' && vk <= 'Z')
        return unsigned(vk - 'A' + 'a');
    if (!active)
        return 0;
    if (vk >= '0' && vk <= '9')
        return unsigned(vk);
    switch (vk) {
    case VK_SPACE: return ' ';
    case VK_BACK: return INK_BACK;
    case VK_DELETE: return INK_DELETE;
    case VK_ESCAPE: return INK_ESC;
    case VK_LEFT: return INK_LEFT;
    case VK_RIGHT: return INK_RIGHT;
    case VK_UP: return INK_UP;
    case VK_DOWN: return INK_DOWN;
    case VK_HOME: return INK_HOME;
    case VK_END: return INK_END;
    default: return 0;
    }
}
