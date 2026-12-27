#pragma once
#include <windows.h>
#include "input.h"

constexpr unsigned toggleMode = 0xffff;

inline bool textKey(WPARAM vk) {
    return vk == VK_BACK || vk == VK_DELETE || vk == VK_SPACE || vk == VK_RETURN ||
        (vk >= '0' && vk <= '9') || (vk >= 'A' && vk <= 'Z') ||
        (vk >= VK_NUMPAD0 && vk <= VK_DIVIDE) || (vk >= VK_OEM_1 && vk <= VK_OEM_3) ||
        (vk >= VK_OEM_4 && vk <= VK_OEM_8) || vk == VK_OEM_102;
}

inline unsigned translate(WPARAM vk, bool active, bool chinese, bool ctrl, bool shift,
                          bool alt, bool win, bool caps) {
    if (alt || win)
        return 0;
    if (ctrl)
        return vk == VK_SPACE && !shift ? toggleMode : 0;
    if (!chinese || shift || caps)
        return 0;
    if (vk >= 'A' && vk <= 'Z')
        return unsigned(vk - 'A' + 'a');
    if (!active)
        return 0;
    if (vk >= '0' && vk <= '9')
        return unsigned(vk);
    switch (vk) {
    case VK_SPACE: return ' ';
    case VK_RETURN: return INK_ENTER;
    case VK_BACK: return INK_BACK;
    case VK_DELETE: return INK_DELETE;
    case VK_ESCAPE: return INK_ESC;
    case VK_LEFT: return INK_LEFT;
    case VK_RIGHT: return INK_RIGHT;
    case VK_UP: return INK_UP;
    case VK_DOWN: return INK_DOWN;
    case VK_HOME: return INK_HOME;
    case VK_END: return INK_END;
    case VK_PRIOR: case VK_OEM_MINUS: return INK_PREV;
    case VK_NEXT: case VK_OEM_PLUS: return INK_NEXT;
    case VK_OEM_7: return '\'';
    case VK_OEM_COMMA: return ',';
    case VK_OEM_PERIOD: return '.';
    default: return 0;
    }
}
