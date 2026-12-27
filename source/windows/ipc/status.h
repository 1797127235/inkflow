#pragma once
#include <windows.h>

// One desktop-local, asynchronous notification. No pointers, keys or strings
// cross the process boundary. Only the foreground thread can set a mode.
namespace status {
inline constexpr wchar_t trayClass[] = L"InkFlow.Tray.4";
inline constexpr UINT message = WM_APP + 62;
inline constexpr UINT pressMessage = WM_APP + 64;
enum class Press : LPARAM { Text, Erase, Enter };
inline void press(Press kind) {
    if (HWND tray = FindWindowW(trayClass, nullptr))
        PostMessageW(tray, pressMessage, GetCurrentThreadId(), LPARAM(kind));
}
enum Mode : unsigned { Idle, Chinese, English, PrivateChinese, PrivateEnglish, Offline };
inline constexpr LPARAM flash = 0x100;
inline constexpr LPARAM sound = 0x200;
inline void publish(Mode mode, bool show = false, bool play = false) {
    if (HWND tray = FindWindowW(trayClass, nullptr))
        PostMessageW(tray, message, GetCurrentThreadId(), LPARAM(mode) | (show ? flash : 0) | (play ? sound : 0));
}
}
