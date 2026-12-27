#pragma once
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct InkRuntime InkRuntime;
typedef struct InkSession InkSession;
enum { INK_PROFILE_UNAVAILABLE = 0x10000 };
enum { INK_CAN_PIN = 1, INK_CAN_REMOVE = 2, INK_FIXED = 4, INK_CAN_EDGE = 8 };
enum InkKey {
    INK_UP = 256,
    INK_DOWN,
    INK_PREV,
    INK_NEXT,
    INK_BACK,
    INK_DELETE,
    INK_LEFT,
    INK_RIGHT,
    INK_HOME,
    INK_END,
    INK_ESC,
    INK_ENTER,
    INK_EDIT_LEFT,
    INK_EDIT_RIGHT,
    INK_PICK,
    INK_PIN,
    INK_REMOVE,
    INK_UNFIX,
    INK_FIX_1, INK_FIX_2, INK_FIX_3, INK_FIX_4, INK_FIX_5,
    INK_FIRST, INK_LAST, INK_FINISH, INK_QUICK, INK_PUNCT,
    INK_UNICODE, INK_EXPRESSION, INK_DATE, INK_SYMBOL, INK_CHAIZI,
    INK_EXPAND, INK_SYLLABLE_LEFT, INK_SYLLABLE_RIGHT, INK_READING, INK_CARET, INK_ERASE_SYLLABLE,
    INK_REPLACE, INK_COMMIT_RAW
};
// UTF-8, borrowed until the session's next key/reset/destruction. Cursor/range are byte offsets.
typedef struct InkFrame {
    uint64_t token;
    uint32_t handled, diagnostic, caret, focus_end, offset, selected, page_size, count;
    const char *commit, *raw, *display, *words[9];
    uint32_t actions[9], chinese, url, prediction, tool, has_next;
} InkFrame;
// Single event-loop thread. Absolute UTF-8 paths. NULL profile forces read-only preview.
InkRuntime *ink_runtime_new(const char *resources, const char *work, const char *profile);
// Start dictionary preparation on activation. Finish before shutting down the engine.
void ink_prepare(const InkRuntime *, uint32_t personal_allowed);
void ink_finish_preparation(const InkRuntime *);
void ink_runtime_free(InkRuntime *);
InkSession *ink_session_new(const InkRuntime *);
void ink_session_free(InkSession *);
void ink_scene(InkSession *, const char *name);
void ink_clear(InkSession *);
// Call only after an idle composition has ended. Releases native candidate caches.
void ink_idle(InkSession *);
uint32_t ink_personal_active(const InkSession *);
// Drops the active engine on transition. No profile, prediction or surrounding context in private mode.
void ink_private(InkSession *, uint32_t enabled);
void ink_pair_closed(InkSession *, uint32_t opening);
// Optional UTF-8 prefix for the next composition only, up to 64 code points.
void ink_preceding(InkSession *, const char *);
// ASCII or InkKey. For INK_PICK or INK_REPLACE pass the visible token and zero-based page index.
// Pointer-triggered INK_PREV and INK_NEXT also take the visible token, with row zero.
// 0 = success, 5 = stale click (ignore), other = cancel composition.
int32_t ink_key(InkSession *, uint32_t key, uint32_t shift, uint64_t token, uint32_t row,
                InkFrame *);
// Live input only, after privacy checks. Synthetic replay uses ink_key.
int32_t ink_live_key(InkSession *, uint32_t key, uint32_t shift, uint64_t token, uint32_t row,
                     InkFrame *);
enum InkPress { INK_PRESS_TEXT, INK_PRESS_DELETE, INK_PRESS_ENTER };
void ink_text_press(const InkRuntime *, uint32_t kind);
void ink_language_changed(const InkRuntime *, uint32_t chinese);
int32_t ink_shutdown(void);
#ifdef __cplusplus
}
#endif
