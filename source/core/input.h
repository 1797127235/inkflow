#pragma once
#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct InkRuntime InkRuntime;
typedef struct InkSession InkSession;
#include "../bindings/generated/actions.h"
#include "../bindings/generated/panel.h"
// UTF-8, borrowed until the session's next key/reset/destruction. Cursor/range are byte offsets.
typedef struct InkFrame {
    uint64_t token;
    uint32_t handled, caret, focus_end, offset, selected, page_size, count;
    const char *commit, *raw, *display, *words[PANEL_MAX_CANDIDATES];
    uint32_t actions[PANEL_MAX_CANDIDATES], chinese, url, tool, has_next, pending, button_count;
    const char *closing, *panel, *status, *annotations[PANEL_MAX_CANDIDATES];
} InkFrame;
// Single event-loop thread. Absolute UTF-8 paths. NULL profile forces read-only preview.
InkRuntime *ink_runtime_new(const char *resources, const char *work, const char *profile);
// Prepare the active Rime profile on activation.
void ink_prepare(const InkRuntime *, uint32_t personal_allowed);
void ink_runtime_free(InkRuntime *);
InkSession *ink_session_new(const InkRuntime *, uint32_t page_limit);
void ink_session_free(InkSession *);
void ink_clear(InkSession *);
// Call once per focus/field change. Null, unknown or invalid IDs select global packs only.
void ink_focus(InkSession *, const char *app, uint32_t bytes);
void ink_blur(InkSession *);
// Call only after an idle composition has ended. Releases native candidate caches.
void ink_idle(InkSession *);
uint32_t ink_personal_active(const InkSession *);
// Drops the active engine on transition. No profile, prediction or surrounding context in private mode.
void ink_private(InkSession *, uint32_t enabled);
void ink_pair_closed(InkSession *, uint32_t opening);
// ASCII or InkKey. For INK_PICK or INK_REPLACE pass the visible token and zero-based page index.
// Pointer-triggered INK_PREV and INK_NEXT also take the visible token, with row zero.
// 0 = success, 5 = stale click (ignore), other = cancel composition.
// 10 = engine startup/open timeout, 11 = request timeout. Never replay either.
int32_t ink_key(InkSession *, uint32_t key, uint32_t shift, uint64_t token, uint32_t row,
                InkFrame *);
// Live input only, after privacy checks. Synthetic replay uses ink_key.
int32_t ink_ui_command(InkSession *, uint64_t token, const uint8_t *data, size_t len, InkFrame *);
int32_t ink_live_key(InkSession *, uint32_t key, uint32_t shift, uint64_t token, uint32_t row,
                     InkFrame *);
enum InkPress { INK_PRESS_TEXT, INK_PRESS_DELETE, INK_PRESS_ENTER };
void ink_committed(const InkSession *, uint32_t count);
void ink_text_press(const InkSession *, uint32_t kind);
void ink_language_changed(const InkSession *, uint32_t chinese);
#ifdef __cplusplus
}
#endif
