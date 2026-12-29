// Native IBus host. The daemon can move one engine between multiple input contexts.
#include "keys.h"
#include "../../plugins/client.h"
#include "../plugin/applications.h"
#include <memory>
#include <optional>
#include <string_view>

namespace {
using std::string;
using Field = Applications::Field;
const string base = string(g_get_user_data_dir()) + "/inkflow";
Applications apps(base);
Shortcuts shortcuts;
InkRuntime *runtime;
bool privateMode = false;

Field inputField(guint purpose, guint hints) {
    if (hints & IBUS_INPUT_HINT_PRIVATE)
        return Field::Private;
    switch (purpose) {
    case IBUS_INPUT_PURPOSE_PASSWORD:
    case IBUS_INPUT_PURPOSE_PIN: return Field::Private;
    case IBUS_INPUT_PURPOSE_URL:
    case IBUS_INPUT_PURPOSE_EMAIL: return Field::Address;
    case IBUS_INPUT_PURPOSE_TERMINAL: return Field::Terminal;
    case IBUS_INPUT_PURPOSE_DIGITS:
    case IBUS_INPUT_PURPOSE_NUMBER:
    case IBUS_INPUT_PURPOSE_PHONE:
    case IBUS_INPUT_PURPOSE_DATE:
    case IBUS_INPUT_PURPOSE_TIME:
    case IBUS_INPUT_PURPOSE_DATETIME: return Field::Number;
    default: return Field::Text;
    }
}

struct Engine : DirectInput {
    IBusEngine *bus;
    EditTask pluginTask;
    std::optional<guint> cursor;
    bool selectedText = false;
    guint serviceTimer = 0, speech = 0, taskKey = 0, errorTimer = 0, holdTimer = 0;
    ActionGesture gesture;
    std::unique_ptr<InkSession, decltype(&ink_session_free)> session{
        ink_session_new(runtime, PANEL_IBUS_PAGE_LIMIT), ink_session_free};
    Applications::Choice choice;
    string context, program;
    bool enabled = false, english = false, composing = false, url = false;
    bool history = false;
    guint buttons=0;
    guint tap = 0, tool = 0, count = 0, selected = 0, idle = 0;
    gint64 pressed = 0;
    uint64_t token = 0;

    explicit Engine(IBusEngine *engine) : bus(engine) {}
    ~Engine() {
        if (serviceTimer) g_source_remove(serviceTimer);
        cancelHold();
        if (errorTimer) g_source_remove(errorTimer);
        if (speech) g_source_remove(speech);
        if (idle)
            g_source_remove(idle);
    }
    void retireLater() {
        if (idle)
            g_source_remove(idle);
        idle = g_timeout_add_seconds(30, [](gpointer data) -> gboolean {
            auto *s = static_cast<Engine *>(data);
            s->idle = 0;
            if (!s->composing)
                ink_idle(s->session.get());
            return G_SOURCE_REMOVE;
        }, this);
    }
    void preview(const char *text) {
        ibus_engine_update_preedit_text_with_mode(bus, ibus_text_new_from_string(text),
            g_utf8_strlen(text, -1), *text != 0, IBUS_ENGINE_PREEDIT_CLEAR);
    }
    gboolean pollTask() {
        if (!enabled || context.empty() || choice.field == Field::Private || privateMode) {
            speech = 0;
            pluginTask.cancel();
            preview("");
            ibus_engine_hide_auxiliary_text(bus);
            return G_SOURCE_REMOVE;
        }
        string text;
        auto event = pluginTask.poll(text);
        if (event == EditTask::Commit || event == EditTask::Failed) {
            speech = 0;
            ink_clear(session.get());
            preview("");
            ibus_engine_hide_auxiliary_text(bus);
            if (event == EditTask::Failed || !g_utf8_validate(text.c_str(), -1, nullptr))
                taskError();
            else if (!text.empty()) {
                ibus_engine_commit_text(bus, ibus_text_new_from_string(text.c_str()));
                ink_committed(runtime,g_utf8_strlen(text.c_str(),-1));
            }
            return G_SOURCE_REMOVE;
        }
        if (event == EditTask::Preview && g_utf8_validate(text.c_str(), -1, nullptr))
            preview(text.c_str());
        if (pluginTask.reviewing() && !pluginTask.instruction().empty())
            ibus_engine_update_auxiliary_text(bus,ibus_text_new_from_string(pluginTask.instruction().c_str()),TRUE);
        return G_SOURCE_CONTINUE;
    }
    void hideError() {
        if (!errorTimer) return;
        g_source_remove(errorTimer);
        errorTimer = 0;
        ibus_engine_hide_auxiliary_text(bus);
    }
    void taskError() {
        hideError();
        errorTimer = g_timeout_add_seconds(3, [](gpointer data) -> gboolean {
            auto *s = static_cast<Engine *>(data);
            s->errorTimer = 0;
            ibus_engine_hide_auxiliary_text(s->bus);
            return G_SOURCE_REMOVE;
        }, this);
        ibus_engine_update_auxiliary_text(bus, ibus_text_new_from_string(apps.tr(
            "插件任务失败", "外掛任務失敗", "Plugin action failed.")), TRUE);
    }
    void cancelHold() {
        gesture.reset();
        if (holdTimer) g_source_remove(holdTimer);
        holdTimer = 0;
    }
    void clear() {
        cancelHold();
        hideError();
        if (serviceTimer) {
            g_source_remove(serviceTimer);
            serviceTimer=0;
        }
        if (composing) ibus_engine_hide_auxiliary_text(bus);
        if (speech) {
            g_source_remove(speech);
            speech = 0;
            pluginTask.cancel();
            preview("");
            ibus_engine_hide_auxiliary_text(bus);
        }
        if (composing || count) {
            ibus_engine_update_preedit_text_with_mode(bus, ibus_text_new_from_string(""), 0,
                                                      FALSE, IBUS_ENGINE_PREEDIT_CLEAR);
            ibus_engine_hide_lookup_table(bus);
        }
        tap = count = selected = tool = buttons = 0;
        token = 0;
        composing = numeric = pathInput = tilde = history = url = false;
        ink_clear(session.get());
    }
    void showMode() {
        if (!enabled || context.empty())
            return;
        auto *props = ibus_prop_list_new();
        const char *symbol = english ? "英" : "中";
        const char *label = english ? apps.tr("英文", "英文", "English")
                                    : apps.tr("中文", "中文", "Chinese");
        if (privateMode || choice.field == Field::Private) {
            symbol = english ? "隐英" : "隐中";
            label = apps.tr("无痕", "無痕", "Private");
        }
        auto *mode = ibus_property_new("InputMode", PROP_TYPE_NORMAL,
                                       ibus_text_new_from_string(label), nullptr, nullptr,
                                       FALSE, TRUE, PROP_STATE_UNCHECKED, nullptr);
        ibus_property_set_symbol(mode, ibus_text_new_from_string(symbol));
        ibus_prop_list_append(props, mode);
        ibus_engine_register_properties(bus, props);
    }
    void apply(Field field) {
        clear();
        if (field == Field::Private || choice.field == Field::Private) {
            cursor.reset();
            selectedText = false;
        }
        apps.reload();
        choice = apps.choose(program, field);
        shortcuts.app = choice.app;
        ink_focus(session.get(), choice.app.data(), choice.app.size());
        english = choice.english;
        ink_private(session.get(), privateMode || field == Field::Private);
        showMode();
    }
    void focus(const char *id, std::string_view client) {
        if (context != id) {
            taskKey = 0;
            cursor.reset();
            selectedText = false;
        }
        context = id;
        // A toolkit name on its own is not an application ID.
        auto sep = client.find(':');
        program = sep == client.npos ? "" : client.substr(sep + 1);
        guint purpose, hints;
        ibus_engine_get_content_type(bus, &purpose, &hints);
        apply(inputField(purpose, hints));
    }
    void blur() {
        taskKey = 0;
        cursor.reset();
        selectedText = false;
        clear();
        context.clear();
        program.clear();
        retireLater();
    }
    bool dispatch(guint key, bool shift = false, guint row = 0) {
        InkFrame frame{};
        ink_private(session.get(), privateMode);
        auto rc = ink_live_key(session.get(), key, shift, token, row, &frame);
        if (rc == 5)
            return true;
        if (rc) {
            clear();
            return false;
        }
        if (serviceTimer) g_source_remove(serviceTimer);
        serviceTimer = 0;
        if (frame.pending)
            serviceTimer = g_timeout_add(40, [](gpointer data) -> gboolean {
                auto *s = static_cast<Engine *>(data);
                s->serviceTimer = 0;
                if (s->enabled && s->composing && !s->context.empty()) s->dispatch(INK_POLL);
                return G_SOURCE_REMOVE;
            }, this);
        if (key == INK_POLL && !frame.handled) return true;
        // IBus expects character indices. InkFrame supplies UTF-8 byte offsets.
        auto *preedit = ibus_text_new_from_string(frame.display);
        auto caret = g_utf8_strlen(frame.display, frame.caret);
        auto end = g_utf8_strlen(frame.display, frame.focus_end);
        if (*frame.display)
            ibus_text_append_attribute(preedit, IBUS_ATTR_TYPE_UNDERLINE,
                                       IBUS_ATTR_UNDERLINE_SINGLE, 0, -1);
        if (end > caret)
            ibus_text_append_attribute(preedit, IBUS_ATTR_TYPE_UNDERLINE,
                                       IBUS_ATTR_UNDERLINE_DOUBLE, caret, end);
        const std::string commit(frame.commit);
        composing = *frame.raw;
        token = frame.token;
        tool = frame.tool;
        url = frame.url;
        selected = frame.selected;
        count = frame.count;
        buttons=frame.button_count;
        const std::string status(frame.status);
        IBusLookupTable *table = nullptr;
        if (count) {
            table = ibus_lookup_table_new(frame.page_size, 0, TRUE, FALSE);
            ibus_lookup_table_set_orientation(table, IBUS_ORIENTATION_HORIZONTAL);
            for (guint i = 0; i < count; ++i) {
                std::string label(frame.words[i]);
                if (*frame.annotations[i]) label += std::string("  ") + frame.annotations[i];
                ibus_lookup_table_append_candidate(table, ibus_text_new_from_string(label.c_str()));
            }
            ibus_lookup_table_set_cursor_pos(table, selected);
        }
        if (!commit.empty()) {
            history = true;
            numeric = g_ascii_isdigit(commit.back());
            ibus_engine_commit_text(bus, ibus_text_new_from_string(commit.c_str()));
            if (!privateMode) ink_committed(runtime,g_utf8_strlen(commit.c_str(),-1));
        }
        ibus_engine_update_preedit_text_with_mode(bus, preedit, caret, composing,
                                                  IBUS_ENGINE_PREEDIT_CLEAR);
        ibus_engine_update_auxiliary_text(bus,ibus_text_new_from_string(status.c_str()),!status.empty());
        if (table)
            ibus_engine_update_lookup_table(bus, table, TRUE);
        else
            ibus_engine_hide_lookup_table(bus);
        if (!composing)
            retireLater();
        return frame.handled;
    }
    void toggle() {
        if (auto action = pendingAction(shortcuts.pending); composing && action)
            dispatch(action);
        clear();
        english = !english;
        showMode();
        if (privateMode)
            return;
        ink_language_changed(runtime, !english);
        if (!apps.remember(choice, english, [](const string &text) {
                auto file = base + "-studio/modes.conf";
                return g_file_set_contents_full(file.c_str(), text.data(), text.size(),
                                                G_FILE_SET_CONTENTS_CONSISTENT, 0600, nullptr);
            }))
            g_warning("InkFlow cannot save language choice");
    }
    bool handle(guint sym, guint mods, const string &op) {
        if (op == "switch") {
            toggle();
            return true;
        }
        if (op == "private") {
            clear();
            cursor.reset();
            selectedText = false;
            privateMode = !privateMode;
            ink_private(session.get(), privateMode);
            showMode();
            return true;
        }
        if (english)
            return false;
        if (op == "punct")
            return dispatch(INK_PUNCT);
        const ShortcutState shortcutsHere{composing, count != 0, tool != 0, url, tool == INK_EXPRESSION};
        if (auto action = (composing || !pathInput) ? shortcutsHere.action(op, sym == '-' && !mods) : 0) {
            if (action == pickSecond || action == pickThird) {
                auto row = pickRow(action);
                return row >= count || dispatch(INK_PICK, false, row);
            }
            if (action == INK_FIRST || action == INK_LAST)
                return dispatch(action, false, selected);
            if (action != INK_REMOVE)
                return dispatch(action);
        }
        if ((mods & ~IBUS_SHIFT_MASK) || (sym == IBUS_KEY_Insert && mods == IBUS_SHIFT_MASK)) {
            if (composing)
                clear();
            return false;
        }
        if (composing && !mods && sym >= IBUS_KEY_F1 && sym < IBUS_KEY_F1+buttons)
            return dispatch(INK_F1 + sym - IBUS_KEY_F1);
        auto code = inputKey(sym);
        if (!code)
            return false;
        if (!composing && ((apps.paths() && pathKey(code)) || passKey(code, apps.numbers())))
            return false;
        return dispatch(code, mods & IBUS_SHIFT_MASK);
    }
    void startTask(guint physical, bool toggle, bool modifier = false) {
        clear();
        // Consume repeats and key-up even if the selection prevents dictation.
        if (!modifier) taskKey = physical;
        if (selectedText) return;
        if (bus->client_capabilities & IBUS_CAP_SURROUNDING_TEXT)
            ibus_engine_get_surrounding_text(bus, nullptr, nullptr, nullptr);
        if (modifier && !toggle) gesture.arm(physical, false);
        if (!pluginTask.start(base + "/lib/inkflow-plugins", physical, toggle, shortcuts.route)) {
            taskError();
            return;
        }
        speech = g_timeout_add(20, [](gpointer self) {
            return static_cast<Engine *>(self)->pollTask();
        }, this);
    }
    void waitForHold(guint sym) {
        gesture.arm(sym, false);
        holdTimer = g_timeout_add(ActionGesture::holdMs, [](gpointer self) -> gboolean {
            auto *s = static_cast<Engine *>(self);
            s->holdTimer = 0;
            auto trigger = s->gesture.hold();
            if (trigger && s->enabled && !s->context.empty() && s->choice.field != Field::Private &&
                !privateMode && !s->composing && shortcuts.lookup(base, trigger, 0) == "hold")
                s->startTask(trigger, false, true);
            return G_SOURCE_REMOVE;
        }, this);
    }
    bool key(guint sym, guint code, guint flags) {
        if (!enabled || context.empty() || choice.field == Field::Private)
            return false;
        guint mods = flags & modifiers;
        if (flags & IBUS_MOD4_MASK)
            mods |= IBUS_SUPER_MASK;
        const auto edge = gesture.event(sym, flags & IBUS_RELEASE_MASK);
        if (edge == ActionGesture::Repeat) return false;
        if (edge == ActionGesture::Toggle) {
            if (!privateMode && !composing && shortcuts.lookup(base, sym, 0) == "toggle") {
                if (pluginTask.toggled() && pluginTask.matchesRoute(shortcuts.route)) pluginTask.finish();
                else if (!pluginTask.active()) startTask(sym, true, true);
            }
            return false;
        }
        if (edge == ActionGesture::Release || edge == ActionGesture::CancelHold) {
            cancelHold();
            if (edge == ActionGesture::Release) {
                pluginTask.release();
                return false;
            }
            if (pluginTask.active()) {
                clear();
                if (sym == IBUS_KEY_Escape) return true;
            }
        }
        // Keep consuming repeats after Escape or a device failure until key-up.
        const guint physical = code ? code : ibus_keyval_to_lower(sym);
        if (taskKey && physical == taskKey) {
            if (flags & IBUS_RELEASE_MASK) {
                taskKey = 0;
                pluginTask.release();
            }
            return true;
        }
        if (pluginTask.active()) {
            if (!(flags & IBUS_RELEASE_MASK) && !(sym >= IBUS_KEY_Shift_L && sym <= IBUS_KEY_Hyper_R)) {
                if (pluginTask.reviewKey(sym, session.get(), !english)) return true;
                if (pluginTask.toggled() && shortcuts.lookup(base, sym, mods) == "toggle" &&
                    pluginTask.matchesRoute(shortcuts.route)) {
                    taskKey = physical;
                    pluginTask.finish();
                    return true;
                }
                clear();
                if (sym == IBUS_KEY_Escape) return true;
            }
        }
        if (flags & IBUS_RELEASE_MASK) {
            if (!tap || sym != tap)
                return false;
            tap = 0;
            if (g_get_monotonic_time() - pressed > 400000)
                return false;
            toggle();
            return true;
        }
        hideError();
        tap = 0;
        if (!composing) {
            apps.reload();
            if (choice.generation != apps.generation)
                apply(choice.field);
        }
        if (flags & (IBUS_MOD5_MASK | IBUS_META_MASK | IBUS_HYPER_MASK))
            return false;
        auto op = url && !mods ? string{} : shortcuts.lookup(base, sym, mods);
        if (sym >= IBUS_KEY_Shift_L && sym <= IBUS_KEY_Hyper_R) {
            if (op == "hold" && !privateMode && !composing && !pluginTask.active()) {
                waitForHold(sym);
            } else if (op == "toggle" && !privateMode && !composing) {
                gesture.arm(sym, true);
            } else if (op == "switch") {
                tap = sym;
                pressed = g_get_monotonic_time();
            }
            return false;
        }
        if (flags & IBUS_LOCK_MASK && !mods && sym >= 'A' && sym <= 'Z')
            return false;
        if ((op == "press" || op == "hold" || op == "toggle") && !privateMode && !composing) {
            startTask(physical, op == "toggle");
            return true;
        }
        bool handled = handle(sym, mods, op);
        if (!handled && !composing) {
            if (history) {
                ink_clear(session.get());
                history = false;
            }
            if (mods & ~IBUS_SHIFT_MASK || !inputKey(sym))
                pathInput = tilde = numeric = false;
        }
        return handled;
    }
};

IBusEngine *create(IBusFactory *factory, const char *name, gpointer) {
    if (std::string_view(name) != "inkflow")
        return nullptr;
    static unsigned serial = 0;
    string path = "/org/freedesktop/IBus/Engine/InkFlow/" + std::to_string(++serial);
    auto *bus = IBUS_ENGINE(g_object_new(IBUS_TYPE_ENGINE, "engine-name", name, "object-path",
                                         path.c_str(), "has-focus-id", TRUE, "connection",
                                         ibus_service_get_connection(IBUS_SERVICE(factory)), nullptr));
    auto *engine = new Engine(bus);
    g_object_set_data_full(G_OBJECT(bus), "inkflow", engine,
                           [](gpointer p) { delete static_cast<Engine *>(p); });
    g_signal_connect(bus, "enable", G_CALLBACK(+[](IBusEngine *, Engine *s) {
        s->enabled = true;
        s->showMode();
        ink_prepare(runtime, !privateMode && s->choice.field != Field::Private);
    }), engine);
    g_signal_connect(bus, "disable", G_CALLBACK(+[](IBusEngine *, Engine *s) {
        s->enabled = false;
        s->clear();
        s->retireLater();
    }), engine);
    g_signal_connect(bus, "focus-in-id", G_CALLBACK(+[](IBusEngine *, const char *id,
                                                        const char *client, Engine *s) {
        s->focus(id, client);
    }), engine);
    g_signal_connect(bus, "focus-out-id", G_CALLBACK(+[](IBusEngine *, const char *id, Engine *s) {
        if (s->context == id || s->context == "legacy")
            s->blur();
    }), engine);
    // The initial focus can arrive before the daemon learns we support focus IDs.
    g_signal_connect(bus, "focus-in", G_CALLBACK(+[](IBusEngine *, Engine *s) {
        s->focus("legacy", "");
    }), engine);
    g_signal_connect(bus, "focus-out", G_CALLBACK(+[](IBusEngine *, Engine *s) {
        s->blur();
    }), engine);
    g_signal_connect(bus, "reset", G_CALLBACK(+[](IBusEngine *, Engine *s) {
        s->clear();
    }), engine);
    // Only offsets are needed. The first report can arrive after recording starts.
    g_signal_connect(bus, "set-surrounding-text", G_CALLBACK(+[](IBusEngine *, IBusText *,
                                            guint cursor, guint anchor, Engine *s) {
        if (!s->enabled || s->context.empty() || privateMode || s->choice.field == Field::Private)
            return;
        bool moved = s->cursor && *s->cursor != cursor;
        s->cursor = cursor;
        s->selectedText = cursor != anchor;
        if ((s->pluginTask.active() || s->gesture.pending()) && (moved || s->selectedText))
            s->clear();
    }), engine);
    g_signal_connect(bus, "set-content-type", G_CALLBACK(+[](IBusEngine *, guint purpose,
                                                             guint hints, Engine *s) {
        s->apply(inputField(purpose, hints));
    }), engine);
    g_signal_connect(bus, "process-key-event", G_CALLBACK(+[](IBusEngine *, guint sym, guint code,
                                                              guint flags, Engine *s) -> gboolean {
        return s->key(sym, code, flags);
    }), engine);
    return bus;
}
} // namespace

int main() {
    ibus_init();
    auto *bus = ibus_bus_new();
    if (!ibus_bus_is_connected(bus))
        return 1;
    runtime = ink_runtime_new((base + "/resources").c_str(), base.c_str(), (base + "-user").c_str());
    if (!runtime)
        return 1;
    auto *factory = ibus_factory_new(ibus_bus_get_connection(bus));
    g_signal_connect(factory, "create-engine", G_CALLBACK(create), nullptr);
    g_signal_connect(bus, "disconnected", G_CALLBACK(+[](IBusBus *, gpointer) {
        ibus_quit();
    }), nullptr);
    auto owner = ibus_bus_request_name(bus, "org.freedesktop.IBus.InkFlow",
                                       IBUS_BUS_NAME_FLAG_DO_NOT_QUEUE);
    if (owner == IBUS_BUS_REQUEST_NAME_REPLY_PRIMARY_OWNER)
        ibus_main();
    g_object_unref(factory);
    g_object_unref(bus);
    ink_runtime_free(runtime);
    return owner == IBUS_BUS_REQUEST_NAME_REPLY_PRIMARY_OWNER ? 0 : 1;
}
