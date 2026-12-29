#pragma once
#include "../../plugins/client.h"

// Fcitx5 and IBus supply XKB keysyms and use the same session ABI.
inline bool reviewKey(EditTask &task, unsigned sym, InkSession *session, bool chinese) {
    if (!task.reviewing()) return false;
    unsigned key = 0;
    switch (sym) {
    case 0xff1b: key = INK_ESC; break;
    case 0xff0d: case 0xff8d: key = INK_ENTER; break;
    case 0xff08: key = INK_BACK; break;
    case 0xffff: key = INK_DELETE; break;
    case 0xff51: key = INK_LEFT; break;
    case 0xff53: key = INK_RIGHT; break;
    case 0xff50: key = INK_HOME; break;
    case 0xff57: key = INK_END; break;
    case 0xff55: key = INK_PREV; break;
    case 0xff56: key = INK_NEXT; break;
    }
    const std::string text = sym >= 32 && sym <= 126 ? std::string(1, char(sym)) : std::string{};
    return task.reviewKey(key, text, chinese, [&](unsigned code) {
        InkFrame frame{};
        if (!session || ink_live_key(session, code, 0, 0, 0, &frame) || !frame.handled) return false;
        task.converted(frame.commit, frame.display, frame.count,
                       [&](unsigned i) { return std::string(frame.words[i]); });
        return true;
    });
}
