// Run via tests/ibus.sh with a disposable daemon, user directory and D-Bus.
#include <ibus.h>
#include <cassert>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

static void pump(unsigned ms = 12) {
    auto end = g_get_monotonic_time() + ms * 1000;
    do {
        while (g_main_context_iteration(nullptr, false)) {}
        g_usleep(1000);
    } while (g_get_monotonic_time() < end);
}

struct Client {
    IBusInputContext *ic;
    std::vector<std::string> words;
    std::string committed, preedit, mode;
    unsigned selected = 0, caret = 0;
    Client(IBusBus *bus, const char *id) : ic(ibus_bus_create_input_context(bus, id)) {
        assert(ic);
        ibus_input_context_set_capabilities(ic, IBUS_CAP_FOCUS | IBUS_CAP_PREEDIT_TEXT |
                                                 IBUS_CAP_LOOKUP_TABLE | IBUS_CAP_AUXILIARY_TEXT |
                                                 IBUS_CAP_PROPERTY);
        g_signal_connect(ic, "register-properties", G_CALLBACK(+[](IBusInputContext *, IBusPropList *list,
                                                                   Client *c) {
            auto *prop = ibus_prop_list_get(list, 0);
            c->mode = prop ? ibus_text_get_text(ibus_property_get_symbol(prop)) : "";
        }), this);
        g_signal_connect(ic, "commit-text", G_CALLBACK(+[](IBusInputContext *, IBusText *t, Client *c) {
            c->committed += ibus_text_get_text(t);
        }), this);
        g_signal_connect(ic, "update-preedit-text", G_CALLBACK(+[](IBusInputContext *, IBusText *t,
                                                                   guint cursor, gboolean visible, Client *c) {
            c->preedit = visible ? ibus_text_get_text(t) : "";
            c->caret = cursor;
        }), this);
        g_signal_connect(ic, "update-lookup-table", G_CALLBACK(+[](IBusInputContext *, IBusLookupTable *t,
                                                                   gboolean visible, Client *c) {
            c->words.clear();
            if (visible) {
                c->selected = ibus_lookup_table_get_cursor_pos(t);
                for (guint i = 0; i < ibus_lookup_table_get_number_of_candidates(t); ++i)
                    c->words.emplace_back(ibus_text_get_text(ibus_lookup_table_get_candidate(t, i)));
            }
        }), this);
        g_signal_connect(ic, "hide-lookup-table", G_CALLBACK(+[](IBusInputContext *, Client *c) {
            c->words.clear();
        }), this);
    }
    ~Client() { g_object_unref(ic); }
    void key(guint sym, guint state = 0, bool expected = true) {
        bool handled = ibus_input_context_process_key_event(ic, sym, 0, state);
        assert(handled == expected);
        pump();
    }
    void type(const char *s) {
        while (*s)
            key(*s++);
    }
    void field(guint purpose, guint hints = 0) {
        ibus_input_context_set_content_type(ic, purpose, hints);
        pump(40);
    }
};

int main() {
    assert(g_strcmp0(g_getenv("INKFLOW_PRIVATE_TEST"), "yes") == 0);
    assert(g_str_has_prefix(g_getenv("IBUS_ADDRESS"), "unix:abstract=inkflow-test-"));
    ibus_init();
    auto *bus = ibus_bus_new();
    assert(ibus_bus_is_connected(bus));
    {
        Client a(bus, "gtk4:synthetic-a"), b(bus, "gtk4:synthetic-b");
        ibus_input_context_focus_in(a.ic);
        pump();
        assert(ibus_bus_set_global_engine(bus, "inkflow"));
        pump(140);
        a.type("nihao");
        assert(a.words.size() == 5 && a.words[0] == "你好" && !a.preedit.empty());
        assert(a.caret == g_utf8_strlen(a.preedit.c_str(), -1));
        a.key(' ');
        assert(a.committed == "你好" && a.preedit.empty() && a.words.empty());
        a.committed.clear();
        a.type("shi");
        auto page = a.words;
        a.key(IBUS_KEY_Page_Down);
        assert(a.words.size() == 5 && a.words != page);
        auto second = a.words[1];
        a.key(IBUS_KEY_Down);
        assert(a.selected == 1);
        a.key('2');
        assert(a.committed == second);
        a.committed.clear();
        a.type("ni");
        a.key(IBUS_KEY_BackSpace);
        a.key(IBUS_KEY_Escape);
        assert(a.preedit.empty() && a.words.empty());
        a.key(IBUS_KEY_Shift_R, 0, false);
        a.key(IBUS_KEY_Shift_R, IBUS_RELEASE_MASK | IBUS_SHIFT_MASK);
        assert(a.mode == "英");
        a.key('a', 0, false);
        a.key(IBUS_KEY_Shift_R, 0, false);
        a.key(IBUS_KEY_Shift_R, IBUS_RELEASE_MASK | IBUS_SHIFT_MASK);
        a.type("ni");
        ibus_input_context_focus_out(a.ic);
        ibus_input_context_focus_in(b.ic);
        pump(50);
        b.key(' ', 0, false);
        assert(a.committed.empty() && b.committed.empty() && b.preedit.empty() && b.words.empty());
        b.type("hao");
        b.field(IBUS_INPUT_PURPOSE_PASSWORD);
        assert(b.words.empty() && b.preedit.empty() && b.committed.empty());
        b.key('a', 0, false);
        b.field(IBUS_INPUT_PURPOSE_PIN);
        b.key('b', 0, false);
        b.field(IBUS_INPUT_PURPOSE_FREE_FORM, IBUS_INPUT_HINT_PRIVATE);
        b.key('c', 0, false);
        b.field(IBUS_INPUT_PURPOSE_EMAIL);
        b.key('d', 0, false);
        b.field(IBUS_INPUT_PURPOSE_FREE_FORM);
        auto base = std::filesystem::path(g_get_user_data_dir()) / "inkflow";
        std::ofstream(base / "input.conf") << "count=3\nvocabulary=srf 测试短语\n";
        b.type("srf");
        assert(b.words.size() == 3 && b.words[0] == "测试短语");
        b.key(IBUS_KEY_F12, IBUS_CONTROL_MASK | IBUS_SHIFT_MASK);
        assert(b.preedit.empty() && b.words.empty() && b.mode == "隐中");
        b.type("srf");
        assert(!b.words.empty() && b.words[0] != "测试短语");
        b.key(IBUS_KEY_F12, IBUS_CONTROL_MASK | IBUS_SHIFT_MASK);
        std::ofstream(base / "input.conf") << "scheme=xiaohe\n";
        b.type("nihc");
        b.key(' ');
        assert(b.committed == "你好");
        b.committed.clear();
        std::ofstream(base / "keymap.conf") << "switch=Control+space\npending=raw\n";
        b.type("ni");
        b.key(IBUS_KEY_space, IBUS_CONTROL_MASK);
        assert(b.committed == "ni" && b.mode == "英");
        b.key(IBUS_KEY_space, IBUS_CONTROL_MASK);
        assert(b.mode == "中");
        std::ofstream(base.parent_path() / "inkflow-studio/applications.conf")
            << "rule.synthetic-b=en\n";
        b.key('n', 0, false);
        assert(b.preedit.empty() && b.mode == "英");
        ibus_input_context_focus_out(b.ic);
        pump();
    }
    g_object_unref(bus);
    g_print("IBus input replay OK\n");
}
