#include "preferences.h"
#include <algorithm>
#include <array>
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

void put(const std::wstring &path, const std::string &data) {
    auto tmp = path + L"." + std::to_wstring(GetCurrentProcessId()) + L"." +
        std::to_wstring(GetCurrentThreadId()) + L".tmp";
    HANDLE f = CreateFileW(tmp.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (f == INVALID_HANDLE_VALUE)
        return;
    DWORD wrote{};
    BOOL ok = WriteFile(f, data.data(), DWORD(data.size()), &wrote, nullptr);
    CloseHandle(f);
    if (!ok || wrote != data.size() ||
        !MoveFileExW(tmp.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING))
        DeleteFileW(tmp.c_str());
}

unsigned modifier(WPARAM vk, LPARAM flags) {
    if (vk == VK_SHIFT)
        return MapVirtualKeyW((flags >> 16) & 255, MAPVK_VSC_TO_VK_EX);
    if (vk == VK_CONTROL)
        return (flags & (1 << 24)) ? VK_RCONTROL : VK_LCONTROL;
    return vk >= VK_LSHIFT && vk <= VK_RCONTROL ? unsigned(vk) : 0;
}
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
    switch (GetUserDefaultUILanguage()) {
    case 0x0404: case 0x0c04: case 0x1404: case 0x7c04: return "zh-TW";
    case 0x0804: case 0x1004: case 0x0004: return "zh-CN";
    default: return "en";
    }
}

void Preferences::refresh(bool &chinese) {
    auto now = GetTickCount64();
    if (now < checkAt || root.empty())
        return;
    checkAt = now + 350;
    auto studio = root + L"studio\\";
    shortcuts = load(studio + L"keys.conf");
    if (shortcuts.count("pending"))
        pending = shortcuts.at("pending");
    auto conf = load(studio + L"applications.conf");
    auto perApp = [&](const std::string &prefix) {
        auto value = conf.find(prefix + app);
        return value != conf.end() ? value->second : conf[prefix + app + ".exe"];
    };
    scene = conf["manual"].empty() ? perApp("scene.") : conf["manual"];
    if (scene.size() > 48)
        scene.clear();
    theme = conf["theme." + scene];
    if (theme.size() > 48)
        theme.clear();
    auto policy = perApp("rule.");
    native = conf["renderer"] == "native" || policy == "native" || policy.ends_with("-native");
    if (policy.ends_with("-native"))
        policy.resize(policy.size() - 7);
    auto lang = conf["language." + scene];
    if (!lang.empty() && lang != "default")
        policy = lang;
    soundEnabled = conf["sound_enabled"] == "1";
    smart = conf["smart"] != "0";
    paired = (conf.contains("paired." + scene) ? conf["paired." + scene] : conf["paired"]) != "0";
    remember = !app.empty() && policy != "zh" && policy != "en" &&
               (policy == "remember" || conf["remember"] != "0");
    auto next = policy + "/" + conf["english"] + "/" + conf["remember"] + "/" + scene;
    if (!initialized || language != next) {
        initialized = true;
        language = next;
        auto mode = remember ? load(studio + L"modes.conf")[app] : policy;
        chinese = mode == "zh" || (mode != "en" && conf["english"] != "1");
    }
}

void Preferences::saveMode(bool chinese) const {
    if (!remember || root.empty())
        return;
    auto path = root + L"studio\\modes.conf";
    auto modes = load(path);
    if (modes.size() >= 256 && !modes.contains(app))
        modes.erase(modes.begin());
    modes[app] = chinese ? "zh" : "en";
    std::string text;
    for (auto &[name, value] : modes)
        text += name + "=" + value + "\n";
    put(path, text);
}

void Preferences::cycle() const {
    if (root.empty())
        return;
    constexpr std::array stock{"nocturne","jade","paper","lilac","blossom","brass","tide","apricot",
        "bamboo","terminal","dusk","minimal","glass","cyber","orbit","fan","whale","moonrise"};
    auto current = read(root + L"active");
    auto it = std::find(stock.begin(), stock.end(), current.empty() ? "nocturne" : current);
    auto next = it == stock.end() || ++it == stock.end() ? stock.front() : *it;
    put(root + L"active", next);
    put(root + L"studio\\settings.changed", next);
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

unsigned Preferences::key(WPARAM vk, bool active, bool chinese, unsigned mods, bool caps) const {
    if (vk >= VK_LSHIFT && vk <= VK_RCONTROL)
        return 0;
    auto found = shortcuts.find(std::to_string(unsigned(vk) | (mods << 8)));
    if (found != shortcuts.end()) {
        const auto &action = found->second;
        if (action == "switch") return toggleMode;
        if (action == "private") return togglePrivate;
        if (action == "theme") return cycleTheme;
        if (chinese && action == "punct") return INK_PUNCT;
        static const std::map<std::string, unsigned> tools{
            {"quick",INK_QUICK}, {"calc",INK_EXPRESSION}, {"date",INK_DATE},
            {"unicode",INK_UNICODE}, {"symbol",INK_SYMBOL}, {"chaizi",INK_CHAIZI}};
        static const std::map<std::string, unsigned> edit{
            {"prev",INK_PREV}, {"next",INK_NEXT}, {"first",INK_FIRST}, {"last",INK_LAST},
            {"second",'2'}, {"third",'3'}, {"expand",INK_EXPAND}, {"reading",INK_READING},
            {"edit",INK_EDIT_LEFT}, {"edit_right",INK_EDIT_RIGHT}, {"pin",INK_PIN},
            {"fix",INK_FIX_1}, {"unfix",INK_UNFIX}, {"remove",INK_REMOVE},
            {"syllable_left",INK_SYLLABLE_LEFT}, {"syllable_right",INK_SYLLABLE_RIGHT},
            {"erase_syllable",INK_ERASE_SYLLABLE}};
        const auto &bindings = active ? edit : tools;
        if (chinese && bindings.contains(action))
            return bindings.at(action);
    }
    if (!shortcuts.empty() && ((mods & 1) || vk == VK_PRIOR || vk == VK_NEXT))
        return 0;
    if (chinese && !(mods & 7)) {
        bool shift = mods & 8;
        if (shift && vk >= '0' && vk <= '9')
            return ")!@#$%^&*("[vk-'0'];
        if (shift && active && vk >= 'A' && vk <= 'Z')
            return unsigned(vk);
        if (vk == VK_RETURN && active)
            return INK_ENTER;
        switch (vk) {
        case VK_OEM_MINUS: if (shortcuts.empty() && active && !shift) return INK_PREV; return shift ? '_' : '-';
        case VK_OEM_PLUS: if (shortcuts.empty() && active && !shift) return INK_NEXT; return shift ? '+' : '=';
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
    }
    return translate(vk, active, chinese, mods & 1, mods & 8, mods & 2, mods & 4, caps);
}
