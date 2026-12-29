#include "preferences.h"
#include <cctype>
#include <sstream>

namespace {

std::string read(const std::wstring &path) {
    HANDLE file = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE |
        FILE_SHARE_DELETE, nullptr, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE)
        return {};
    DWORD length = GetFileSize(file, nullptr), got{};
    std::string data;
    if (length <= 4800000) {
        data.resize(length);
        if (!ReadFile(file, data.data(), length, &got, nullptr) || got != length)
            data.clear();
    }
    CloseHandle(file);
    return data;
}

std::string utf8(std::wstring_view name) {
    if (name.empty()) return {};
    auto n = WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, name.data(), int(name.size()), nullptr, 0, nullptr, nullptr);
    std::string value(n, 0);
    if (n) WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, name.data(), int(name.size()), value.data(), n, nullptr, nullptr);
    return value;
}

bool load(const std::wstring &path, RuntimeBindings &snapshot) {
    std::istringstream lines(read(path));
    return snapshot.read(lines);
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
    app = applicationId(path);
}

std::string Preferences::applicationId(std::wstring name) {
    name.erase(0, name.find_last_of(L'\\') + 1);
    for (auto &c : name) if (c >= L'A' && c <= L'Z') c += L'a'-L'A';
    auto app = utf8(name);
    if (app.ends_with(".exe"))
        app.resize(app.size() - 4);
    return validAppId(app) ? app : std::string{};
}

bool Preferences::update() {
    if (root.empty()) return false;
    auto path = root + L"studio\\runtime.conf";
    WIN32_FILE_ATTRIBUTE_DATA attrs{};
    if (!GetFileAttributesExW(path.c_str(), GetFileExInfoStandard, &attrs)) return false;
    if (!snapshot.revision.empty() && CompareFileTime(&stamp, &attrs.ftLastWriteTime) == 0) return true;
    RuntimeBindings next;
    if (!load(path, next)) return false;
    WIN32_FILE_ATTRIBUTE_DATA after{};
    if (!GetFileAttributesExW(path.c_str(), GetFileExInfoStandard, &after) ||
        CompareFileTime(&attrs.ftLastWriteTime, &after.ftLastWriteTime) ||
        attrs.nFileSizeLow != after.nFileSizeLow) return false;
    stamp = attrs.ftLastWriteTime;
    if (snapshot.revision != next.revision) {
        snapshot = std::move(next);
        uiCode = snapshot.rules["ui_language"];
        dirty = true;
    }
    return true;
}

std::string Preferences::uiLanguage() {
    if (update() && (uiCode == "zh-CN" || uiCode == "zh-TW" || uiCode == "en")) return uiCode;
    return "en";
}

void Preferences::refresh(bool &chinese) {
    auto now = GetTickCount64();
    if (now < checkAt || root.empty()) return;
    checkAt = now + 350;
    if (!update()) return;
    bool changed = memory.reload(root + L"studio\\modes.conf");
    if (!dirty && !changed) return;
    if (revision != snapshot.revision) {
        revision = snapshot.revision;
        shortcuts = scopedBindings(snapshot.keys, app);
        pending = shortcuts.count("pending") ? shortcuts.at("pending") : "raw";
    }
    auto &conf = snapshot.rules;
    auto policy = conf["rule." + app];
    auto mode = conf["preedit." + app];
    ruleId = 0;
    auto it = conf.lower_bound("window.");
    HWND focus = GetFocus();
    wchar_t cls[256]{};
    if (it != conf.end() && it->first.starts_with("window.") && focus &&
        GetClassNameW(focus, cls, ARRAYSIZE(cls))) {
        auto prefix = app + "|" + utf8(cls) + "|";
        std::string title, overrides[2];
        unsigned ids[2]{};
        bool queried = false;
        for (; it != conf.end() && it->first.starts_with("window."); ++it) {
            if (!it->second.starts_with(prefix)) continue;
            auto rest = it->second.substr(prefix.size());
            auto sep = rest.find('|');
            bool specific = sep != std::string::npos;
            if (specific && !queried) {
                queried = true;
                wchar_t buffer[514]{};
                auto n = GetWindowTextW(GetAncestor(focus, GA_ROOT), buffer, ARRAYSIZE(buffer));
                if (n && n <= 512) title = utf8(buffer);
            }
            if (specific && (title.empty() || title != rest.substr(0, sep))) continue;
            overrides[specific] = specific ? rest.substr(sep+1) : rest;
            ids[specific] = unsigned(std::stoul(it->first.substr(7)));
        }
        for (int i = 0; i < 2; ++i) {
            if (!ids[i]) continue;
            ruleId = ids[i];
            const auto &value = overrides[i];
            auto sep = value.find(':');
            if (sep != std::string::npos) mode = value.substr(sep+1);
            auto base = value.substr(0, sep);
            auto lang = base.substr(0, base.find('-'));
            bool nativeRule = base.ends_with("native") || policy.ends_with("native");
            if (lang != "inherit" && lang != "native") policy = lang;
            if (nativeRule && !policy.ends_with("native"))
                policy = policy.empty() || policy == "default" ? "native" : policy + "-native";
        }
    }
    dirty = false;
    const auto pref = chooseLanguage(app, InputField::Text, policy, conf["smart"] != "0",
                                     conf["remember"] != "0", conf["english"] == "1", memory);
    native = conf["renderer"] == "native" || pref.nativePanel;
    panelPreedit = (mode.empty() ? conf["preedit"] : mode) == "panel";
    smart = conf["smart"] != "0";
    paired = conf["paired"] != "0";
    remember = !app.empty() && pref.remember;
    auto next = policy + "/" + conf["english"] + "/" + conf["remember"];
    if (!initialized || language != next || (remember && changed)) {
        initialized = true;
        language = next;
        chinese = !pref.english;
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
    const auto op = resolveBinding(it->second, app, revision, route);
    return op == "hold" || op == "toggle" ? ShortcutState{}.action(op, false, false) : 0;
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
        const auto op = resolveBinding(found->second, app, revision, route);
        if (auto code = state.action(op, vk == VK_OEM_MINUS && !mods, chinese)) return code;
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
    if (vk >= '0' && vk <= '9')
        return unsigned(vk);
    if (!active) return 0;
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
