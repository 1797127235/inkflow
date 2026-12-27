"""Inline workbench composition inside a real editable GTK buffer."""

from visual import Gtk, Gdk, GLib, Pango, css
import re

K = Gdk
PUNCT = {
    ",": "，",
    ".": "。",
    "!": "！",
    "?": "？",
    ";": "；",
    ":": "：",
    "(": "（",
    ")": "）",
    "[": "【",
    "]": "】",
}


class Editor:
    def __init__(self, scene, kind, initial, demo):
        self.scene = scene
        self.w = scene.w
        self.kind = kind
        self.initial = initial
        self.demo = demo
        self.raw = ""
        self.pos = self.start = 0
        self.fresh = False
        self.view = css(
            Gtk.TextView(wrap_mode=Gtk.WrapMode.WORD_CHAR, accepts_tab=False), kind
        )
        self.view.set_property("im-module", "gtk-im-context-simple")
        self.view.set_pixels_above_lines(3)
        self.view.set_pixels_below_lines(3)
        self.view.set_pixels_inside_wrap(4)
        self.buf = self.view.get_buffer()
        self.mark = self.buf.create_tag(
            "spelling",
            underline=Pango.Underline.SINGLE,
            foreground="#97F0CD" if kind == "editor" else "#066555",
            weight=600,
        )
        self.tags = {}
        if kind == "editor":
            for key, color in [
                ("kw", "#C5A6FF"),
                ("str", "#F5C78B"),
                ("comment", "#8CCAA8"),
            ]:
                self.tags[key] = self.buf.create_tag(key, foreground=color)
        self.editing = False
        self.recheck = 0
        self.buf.connect("mark-set", self.moved)
        self.buf.connect("changed", self.external)
        keys = Gtk.EventControllerKey()
        keys.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        keys.connect("key-pressed", self.key)
        self.view.add_controller(keys)
        self.reset()

    def at(self, n):
        return self.buf.get_iter_at_offset(n)

    def index(self):
        return self.buf.get_iter_at_mark(self.buf.get_insert()).get_offset()

    def text(self):
        return self.buf.get_text(*self.buf.get_bounds(), True)

    def highlight(self):
        if not self.tags:
            return
        b = self.buf
        for tag in self.tags.values():
            b.remove_tag(tag, *b.get_bounds())
        pattern = r'(?m)(?P<kw>\b(?:const|let|return|function|export|true|false|async|await)\b)|(?P<str>"[^"\n]*")|(?P<comment>//[^\n]*)'
        for hit in re.finditer(pattern, self.text()[:12000]):
            b.apply_tag(
                self.tags[hit.lastgroup], self.at(hit.start()), self.at(hit.end())
            )
        self.mark.set_priority(self.buf.get_tag_table().get_size() - 1)

    def reset(self, blank=False):
        self.editing = True
        a, _, b = ("" if blank else self.initial).partition("|")
        self.buf.set_text(a + b)
        self.buf.place_cursor(self.at(len(a)))
        self.raw = ""
        self.highlight()
        self.editing = False
        if not blank:
            self.compose(
                self.demo if self.w.opts["scheme"] == "quanpin" else "ni",
                sample=True,
                refresh=False,
            )

    def moved(self, b, it, mark):
        if (
            not self.editing
            and mark in (b.get_insert(), b.get_selection_bound())
            and self.raw
            and not self.recheck
        ):
            self.recheck = GLib.idle_add(self.reconcile)

    def reconcile(self):
        self.recheck = 0
        if not self.raw:
            return False
        index = self.index()
        if (
            self.start <= index <= self.start + len(self.raw)
            and not self.buf.get_has_selection()
        ):
            self.pos = index - self.start
        else:
            # Move the caret out of an unfinished composition without committing it.
            bound = self.buf.get_iter_at_mark(
                self.buf.get_selection_bound()
            ).get_offset()

            def corrected(p):
                return p - min(max(0, p - self.start), len(self.raw))

            index, bound = corrected(index), corrected(bound)
            self.compose("")
            self.buf.select_range(self.at(index), self.at(bound))
        return False

    def external(self, *_):
        if self.editing:
            return
        if self.raw:
            self.raw = ""
            self.buf.remove_tag(self.mark, *self.buf.get_bounds())
            self.refresh()
        if self.tags:
            GLib.idle_add(self.highlight)

    def refresh(self):
        if self.scene.current is self:
            self.w.selected = 0
            self.w.page = 1
            self.w.queue(14)

    def compose(self, raw, pos=None, sample=False, refresh=True, commit=""):
        b = self.buf
        self.editing = True
        if self.raw:
            b.delete(self.at(self.start), self.at(self.start + len(self.raw)))
        else:
            b.delete_selection(True, True)
            self.start = self.index()
        self.raw = raw
        self.pos = len(raw) if pos is None else pos
        self.fresh = sample
        if commit:
            b.insert(self.at(self.start), commit)
        if raw:
            b.insert_with_tags(self.at(self.start), raw, self.mark)
        b.place_cursor(self.at(self.start + len(commit) + self.pos))
        self.highlight()
        self.editing = False
        if self.view.get_mapped():
            self.view.scroll_mark_onscreen(b.get_insert())
        if refresh:
            self.refresh()

    def finish(self, word):
        self.compose("", commit=word)
        self.view.grab_focus()

    def key(self, ctrl, key, code, mods):
        if mods & (
            K.ModifierType.CONTROL_MASK
            | K.ModifierType.ALT_MASK
            | K.ModifierType.SUPER_MASK
        ):
            return False
        if not self.scene.chinese:
            return False
        if self.scene.pending:
            if key == K.KEY_Escape:
                self.scene.pending = None
                self.compose("")
            elif len(self.scene.pending[2]) < 80:
                self.scene.pending[2].append(key)
            return True
        return self.input(key)

    def input(self, key):
        w = self.w
        ch = chr(K.keyval_to_unicode(key) or 0)
        if self.raw:
            if key == K.KEY_Escape:
                self.compose("")
                return True
            if key in (K.KEY_Left, K.KEY_Right, K.KEY_Home, K.KEY_End):
                n = (
                    0
                    if key == K.KEY_Home
                    else len(self.raw)
                    if key == K.KEY_End
                    else self.pos + (1 if key == K.KEY_Right else -1)
                )
                self.pos = min(len(self.raw), max(0, n))
                self.fresh = False
                self.buf.place_cursor(self.at(self.start + self.pos))
                return True
            if key in (K.KEY_BackSpace, K.KEY_Delete):
                i = self.pos - (key == K.KEY_BackSpace)
                if 0 <= i < len(self.raw):
                    self.compose(self.raw[:i] + self.raw[i + 1 :], i)
                return True
            if key in (K.KEY_Down, K.KEY_Up):
                if w.words:
                    w.selected = (w.selected + (1 if key == K.KEY_Down else -1)) % len(
                        w.words
                    )
                    w.queue()
                return True
            if key in (K.KEY_equal, K.KEY_minus, K.KEY_Page_Down, K.KEY_Page_Up):
                w.page = max(
                    1, w.page + (1 if key in (K.KEY_equal, K.KEY_Page_Down) else -1)
                )
                w.selected = 0
                w.queue()
                return True
            if key in (K.KEY_Return, K.KEY_KP_Enter):
                self.finish(self.raw)
                return True
            if ch and ch in " 123456789":
                n = w.selected if ch == " " else int(ch) - 1
                if w.ready:
                    w.choose(n)
                else:
                    self.scene.pending = (w.ticket, n, [])
                return True
        elif self.kind == "conversation" and key in (K.KEY_Return, K.KEY_KP_Enter):
            self.scene.post()
            return True
        if (
            "a" <= ch <= "z"
            or (ch == "'" and self.raw)
            or (ch == ";" and w.opts["scheme"] in ("microsoft", "smart_abc"))
        ):
            if self.fresh:
                self.compose(ch)
            elif len(self.raw) < 80:
                self.compose(
                    self.raw[: self.pos] + ch + self.raw[self.pos :], self.pos + 1
                )
            return True
        if ch in PUNCT:
            char = PUNCT[ch] if w.opts["chinese"] == "1" else ch
            if self.raw:
                if not w.ready:
                    self.scene.pending = (w.ticket, w.selected, [key])
                    return True
                if w.words:
                    self.finish(w.words[w.selected % len(w.words)] + char)
                else:
                    self.finish(self.raw + char)
            else:
                self.finish(char)
            return True
        return False
