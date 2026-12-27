"""InkFlow workbench. Runs from a read-only bundle or a user installation."""

import os, re, datetime, subprocess, time, threading
import library as lib
from visual import (
    Gtk,
    Gdk,
    GLib,
    Pango,
    style,
    label,
    wide,
    tall,
    btn,
    box,
    col,
    css,
    scroll,
    divider,
    circle,
)
from preview import Preview
from scenes import Scenes

ACCENTS = ["#1D6254", "#244690", "#4DF6DE", "#FFDA80", "#AB392C"]
TAGS = ["简约横排", "水晶胶囊", "动态声波", "环形布局", "扇形布局"]
FONTS = [
    "系统默认",
    "Noto Sans CJK SC",
    "Noto Serif CJK SC",
    "WenQuanYi Micro Hei",
    "Source Han Sans SC",
    "Source Han Serif SC",
]


def field(hint, value=""):
    return Gtk.Entry(placeholder_text=hint, text=value)


def buffer_text(b):
    return b.get_text(b.get_start_iter(), b.get_end_iter(), True)


def background(job, done):
    def go():
        try:
            result = job()
            err = None
        except Exception as ex:
            err = str(ex)
            result = None
        GLib.idle_add(done, result, err)

    threading.Thread(target=go, daemon=True).start()


def dropdown(options, idx, change):
    d = Gtk.DropDown.new_from_strings(options)
    d.set_selected(idx)
    d.connect("notify::selected", lambda o, *_: change(o.get_selected()))
    return d


def replace(b, *children):
    while b.get_first_child():
        b.remove(b.get_first_child())
    for w in children:
        b.append(w)


class Studio:
    def __init__(self, app):
        style()
        self.window = Gtk.ApplicationWindow(
            application=app, title="InkFlow · 主题工作台"
        )
        self.window.set_default_size(1210, 706)
        self.window.connect("close-request", self.close)
        self.busy = self.closed = False
        self.key = None
        self.tab = 0
        self.files = {}
        self.ready = False
        self.waiting = self.cycle = self.alert = 0
        self.ticket = 0
        self.selected = 0
        self.page = 1
        self.words = []
        self.image = None
        self.art = None
        self.opts = lib.settings()
        lib.put(
            lib.CACHE / "input.conf",
            "".join(f"{k}={v}\n" for k, v in self.opts.items()),
        )
        self.worker = Preview(self.deliver)
        self.header = Gtk.HeaderBar()
        self.header.set_title_widget(label(""))
        logo = Gtk.Image.new_from_file(str(lib.ASSETS / "inkflow.svg"))
        logo.set_pixel_size(34)
        self.mode = label("", "badge")
        self.mode.set_valign(Gtk.Align.CENTER)
        self.header.pack_start(
            box(
                logo,
                label("InkFlow", "brand"),
                label(" /  主题工作台", "minor"),
                self.mode,
                gap=12,
            )
        )
        self.save_button = btn("保存并应用", self.save, "primary")
        self.save_button.set_tooltip_text("Ctrl + S")
        self.system = btn("", self.install)
        self.header.pack_end(box(self.system, self.save_button, gap=10))
        self.update_mode()
        self.window.set_titlebar(self.header)
        self.menu = col(gap=4)
        self.menu_scroll = scroll(self.menu)
        self.side = col(
            box(wide(label("日常主题", "h")), label("10", "count"), cls="sidehead"),
            self.menu_scroll,
            divider(),
            btn(
                box(
                    Gtk.Image.new_from_icon_name("edit-copy-symbolic"),
                    label("另存为副本"),
                ),
                lambda: self.save(True),
            ),
            btn(
                box(
                    Gtk.Image.new_from_icon_name("document-open-recent-symbolic"),
                    label("版本记录"),
                ),
                self.history,
                "flatbtn",
            ),
            box(
                wide(btn("导入", lambda: self.exchange(False), "flatbtn")),
                wide(btn("导出", lambda: self.exchange(True), "flatbtn")),
            ),
            gap=5,
            cls="side",
        )
        self.side.set_size_request(192, -1)
        self.side.set_hexpand(False)
        self.name = label("", "big", True)
        self.scene = Scenes(self)
        self.picture = self.scene.surface
        self.down = None
        gest = Gtk.GestureClick(button=1)
        gest.connect("pressed", self.press)
        gest.connect("released", self.pick)
        self.picture.add_controller(gest)
        self.info = label("正在启动水杉引擎", "minor", True)
        self.size = label("", "fine")
        self.tip = label("", "green", True)
        self.compare = btn("全部对比", self.compare_themes, "btn")
        self.head = box(self.name, self.size, wide(Gtk.Box()), self.compare)
        reset = btn("重置示例", self.example, "flatbtn")
        toolbar = box(
            self.scene.tabs,
            wide(Gtk.Box()),
            self.scene.lang,
            btn("清空", self.clear, "flatbtn"),
            reset,
            gap=6,
        )
        keys = box(
            wide(self.info),
            label("↑ ↓ 选词   ·   − = 翻页   ·   空格确认", "fine", True),
        )
        center = wide(
            col(
                self.head,
                toolbar,
                tall(self.scene.overlay),
                keys,
                divider(),
                self.tip,
                cls="center",
                gap=13,
            )
        )
        tabs = box(gap=0, cls="tabs")
        tabs.set_homogeneous(True)
        self.buttons = []
        for i, n in enumerate(["外观", "源码", "AI 设计", "输入"]):
            b = btn(n, lambda n=i: self.show(n), "tab")
            tabs.append(b)
            self.buttons.append(b)
        self.inspector = col(gap=0)
        self.pane = col(tabs, tall(self.inspector), gap=0)
        self.pane.set_hexpand(False)
        self.pane.set_size_request(306, -1)
        self.window.set_child(box(self.side, center, self.pane, gap=0))
        shortcut = Gtk.EventControllerKey()
        shortcut.connect("key-pressed", self.shortcut)
        self.window.add_controller(shortcut)
        self.ai_scroll = None
        self.load(
            lib.current()
            if lib.current() in lib.DAILY
            or lib.custom(lib.current())
            and lib.current() in lib.items()
            else "jade"
        )
        self.window.present()
        self.scene.current.view.grab_focus()

    def update_mode(self):
        ok = lib.installed()
        self.mode.set_label("已安装" if ok else "免安装预览")
        self.system.set_label(lib.install_label())
        self.save_button.set_label("保存并应用" if ok else "保存主题")

    def notify(self, msg, bad=False):
        self.tip.set_css_classes(["bad" if bad else "green"])
        self.tip.set_label(msg)
        self.tip.set_tooltip_text(msg)

    def shortcut(self, _, k, code, mods):
        if mods & Gdk.ModifierType.CONTROL_MASK and k in (Gdk.KEY_s, Gdk.KEY_S):
            self.save()
            return True
        return False

    def close(self, *_):
        if self.busy:
            return True
        self.closed = True
        self.worker.close()
        return False

    def menu_update(self):
        from visual import swatch

        replace(self.menu)
        more = col(gap=2)
        self.rows = {}
        for key in lib.items():
            f = lib.original(key)
            m = lib.conf(f)
            daily = key in lib.DAILY
            subtitle = m.get("description", "")
            title = label(lib.title(f), "rowtitle", True)
            text = wide(box(title, gap=4))
            if key == lib.current() and lib.installed():
                text.append(label("已用", "fine"))
            mark = (
                Gtk.Image.new_from_icon_name("object-select-symbolic")
                if key == self.key
                else Gtk.Box()
            )
            b = btn(
                box(swatch(key, m), text, mark, gap=10),
                lambda k=key: self.select_theme(k),
                "current" if key == self.key else "item",
            )
            b.set_tooltip_text(
                lib.title(f)
                + ("  ·  " + subtitle if isinstance(subtitle, str) and subtitle else "")
            )
            self.rows[key] = b
            if daily:
                self.menu.append(b)
            elif key in lib.EXTRAS:
                more.append(b)
            else:
                if (
                    not hasattr(self, "custom_label")
                    or not self.custom_label.get_parent()
                ):
                    self.custom_label = label("我的主题", "minor")
                    self.menu.append(self.custom_label)
                self.menu.append(b)
        exp = Gtk.Expander(label="实验主题")
        exp.set_child(more)
        exp.set_expanded(self.key in lib.EXTRAS)
        self.menu.append(exp)
        self.more = exp

        def reveal():
            if self.key not in self.rows:
                return False
            row = self.rows[self.key]
            if not row.get_mapped():
                return False
            coord = row.translate_coordinates(self.menu, 0, 0)
            if coord:
                a = self.menu_scroll.get_vadjustment()
                a.clamp_page(coord[-1], coord[-1] + row.get_height() + 12)
            return False

        GLib.timeout_add(65, reveal)

    def compare_themes(self):
        from gallery import gallery

        gallery(self)

    def select_theme(self, key):
        self.load(key)
        self.scene.current.view.grab_focus()

    def load(self, key):
        self.key = key
        self.files = lib.draft(key)
        self.source = "index.tsx"
        colors = lib.HEX.findall(" ".join(self.files.values()))
        self.accent = lib.conf(self.files).get("studioAccent")
        if self.accent not in colors:
            self.accent = next(
                (c for c in ACCENTS if c in colors), colors[0] if colors else None
            )
        self.menu_update()
        self.show(self.tab)
        self.notify(
            "草稿已恢复，保存后生效"
            if self.files != lib.original(key)
            else "在正文直接输入拼音，选词后文字会留在当前场景"
        )
        self.queue()

    def show(self, tab):
        self.tab = tab
        for i, b in enumerate(self.buttons):
            b.set_css_classes(["tab", "here"] if i == tab else ["tab"])
        self.pane.set_size_request(407 if tab == 1 else 309, -1)
        if tab == 2 and getattr(self, "ai_scroll", None):
            replace(self.inspector, self.ai_scroll)
            return
        view = [self.appearance, self.editor, self.designer, self.settings][tab]()
        hosted = view if tab == 1 else scroll(view)
        if tab == 2:
            self.ai_scroll = hosted
        replace(self.inspector, hosted)

    def edit(self, **kw):
        m = lib.conf(self.files)
        if not m:
            return
        m.update(kw)
        self.files["manifest.json"] = lib.dump(m)
        self.changed()

    def changed(self):
        try:
            lib.store_draft(self.key, self.files)
        except Exception as ex:
            self.notify("未保存草稿  " + str(ex), True)
        else:
            self.notify(
                "已暂存草稿  ·  "
                + (
                    "保存时创建副本，保留内置主题"
                    if self.key in lib.STOCK
                    else "按 Ctrl + S 保存当前修改"
                )
            )
        self.queue(165)

    def queue(self, delay=1):
        self.ticket += 1
        for task in [self.waiting, self.cycle]:
            if task:
                GLib.source_remove(task)
        self.cycle = 0
        self.ready = False
        self.save_button.set_sensitive(False)
        self.name.set_label(lib.title(self.files))
        self.waiting = GLib.timeout_add(delay, self.send)

    def send(self):
        self.cycle = self.waiting = 0
        if self.closed:
            return False
        if not self.window.get_mapped() and self.ready:
            self.cycle = GLib.timeout_add(450, self.send)
            return False
        self.start = time.monotonic()
        self.worker.submit(
            self.ticket,
            self.files.copy(),
            self.scene.current.raw,
            self.selected,
            self.opts.copy(),
            self.page,
        )
        return False

    def deliver(self, ticket, info, pixels, words):
        if self.closed or ticket != self.ticket:
            return
        if "error" in info:
            err = info["error"]
            self.ready = False
            self.scene.pending = None
            self.save_button.set_sensitive(False)
            self.info.set_label("编译失败  ·  保留上次画面" if self.art else "无法预览")
            self.notify(err, True)
            if self.tab == 1:
                self.diagnostic.set_label(err[:220])
            return
        if not words and self.page > 1:
            self.page -= 1
            self.queue()
            return
        self.art = info
        self.words = words
        w, h = info["width"], info["height"]
        if not self.ready:
            self.info.set_label(
                ("第 " + str(self.page) + " 页   ·   " + str(len(words)) + " 个候选")
                if words
                else "在光标处输入拼音"
                if not self.scene.current.raw
                else "暂无候选"
            )
            self.dimensions()
            self.scene.geometry = None
            if self.tab == 1:
                self.diagnostic.set_label("编译通过   ·   Ctrl + S 保存")
            self.ready = True
            self.save_button.set_sensitive(True)
            if self.tip.has_css_class("bad"):
                self.notify("预览已恢复")
        self.scene.settled(ticket)
        if self.ticket != ticket:
            return
        self.image = Gdk.MemoryTexture.new(
            w, h, Gdk.MemoryFormat.R8G8B8A8_PREMULTIPLIED, GLib.Bytes.new(pixels), w * 4
        )
        self.picture.set_paintable(self.image)
        if info["fps"] and self.scene.current.raw and words:
            self.cycle = GLib.timeout_add(
                max(
                    8, int(1000 / info["fps"] - 1000 * (time.monotonic() - self.start))
                ),
                self.send,
            )

    def press(self, gesture, count, x, y):
        self.down = (self.ticket, self.row(x, y))

    def pick(self, gesture, count, x, y):
        i = self.row(x, y)
        if i is not None and self.down == (self.ticket, i):
            self.choose(i)
        self.down = None

    def row(self, x, y):
        if not self.ready or not self.words:
            return
        w, h = self.art["width"], self.art["height"]
        pw, ph = self.picture.get_width(), self.picture.get_height()
        ratio = min(pw / w, ph / h)
        x = (x - pw / 2) / ratio + w / 2
        y = (y - ph / 2) / ratio + h / 2
        for l, t, r, b, i in reversed(self.art["bands"]):
            if l <= x < r and t <= y < b:
                return i

    def dimensions(self, zoom=1):
        if not self.art:
            return
        suffix = "" if zoom >= 0.995 else f"  ·  {zoom:.0%}"
        self.size.set_label(
            f"{self.art['width']} × {self.art['height']} px" + suffix
            if self.scene.current.raw and self.words
            else ""
        )

    def example(self):
        self.scene.reset()

    def clear(self):
        self.scene.reset(True)

    def choose(self, i):
        if self.ready and 0 <= i < len(self.words) and self.scene.current.raw:
            self.scene.current.finish(self.words[i])

    def appearance(self):
        m = lib.conf(self.files)
        if not m:
            return col(
                label("请在源码页修复 manifest.json", "bad", wrap=True), cls="block"
            )
        b = col(gap=12, cls="block")
        self.rename = field("给主题起个名字", lib.title(self.files))
        self.rename.set_max_length(30)
        self.rename.connect("changed", lambda e: self.edit(name=e.get_text()))
        b.append(col(label("主题名称", "h"), self.rename))
        if self.accent:
            original = self.accent

            def recolor(c):
                if not lib.HEX.fullmatch(c):
                    return
                for name, src in self.files.items():
                    if name != "manifest.json":
                        self.files[name] = lib.HEX.sub(
                            lambda hit: c if hit[0] == self.accent else hit[0], src
                        )
                self.accent = c
                self.edit(studioAccent=c)
                replace(dot, circle(c))

            dot = box(circle(original))
            self.hex = field("#146450", original)
            self.hex.set_max_length(7)
            self.hex.set_width_chars(8)
            self.hex.set_max_width_chars(9)
            self.hex.connect("changed", lambda e: recolor(e.get_text()))
            b.append(divider())
            b.append(box(wide(label("强调色", "h")), dot, self.hex))
            palette = box(gap=8)
            for c in ["#AB392C", "#C77A22", "#1D6254", "#3166A9", "#7553AE", "#B03A69"]:
                sw = btn(circle(c), lambda v=c: self.hex.set_text(v), "chip")
                sw.set_tooltip_text(c)
                palette.append(sw)
            b.append(palette)
        b.append(divider())
        families = [
            f.get_name() for f in self.window.get_pango_context().list_families()
        ]
        names = [n for n in FONTS if n in families or n == FONTS[0]]
        for n in sorted(families):
            if n not in names:
                names.append(n)
        active = m.get("fontFamily") or names[0]
        if not isinstance(active, str):
            active = names[0]
        if active not in names:
            names.append(active)
        self.font = dropdown(
            names,
            names.index(active),
            lambda i: self.edit(fontFamily=names[i] if i else ""),
        )
        self.font.set_enable_search(True)
        b.append(col(label("候选文字", "h"), self.font))
        self.sliders = {}
        for key, text, lo, hi, step, default in [
            ("fontSize", "字号", 12, 27, 1, 18),
            ("weight", "字重", 300, 800, 100, 500),
            ("tracking", "字间距", -1, 4, 0.5, 0),
        ]:
            scale = Gtk.Scale.new_with_range(Gtk.Orientation.HORIZONTAL, lo, hi, step)
            value = m.get(key, default)
            if not isinstance(value, (float, int)):
                value = default
            scale.set_value(value)
            display = label(f"{value:g}", "green")

            def update(obj, k=key, num=display):
                v = (
                    round(obj.get_value(), 1)
                    if k == "tracking"
                    else round(obj.get_value())
                )
                num.set_label(f"{v:g}")
                self.edit(**{k: v})

            scale.connect("value-changed", update)
            self.sliders[key] = scale
            b.append(col(box(wide(label(text)), display), scale, gap=5))
        b.append(divider())
        b.append(btn("放弃草稿，恢复已保存版本", self.revert, "flatbtn"))
        return b

    def editor(self):
        names = ["index.tsx", "manifest.json"] + sorted(
            set(self.files) - {"index.tsx", "manifest.json"}
        )
        if self.source not in names:
            self.source = names[0]

        def switch(i):
            self.source = names[i]
            self.show(1)

        pick = dropdown(names, names.index(self.source), switch)
        self.code = css(
            Gtk.TextView(monospace=True, wrap_mode=Gtk.WrapMode.CHAR), "code"
        )
        buf = self.code.get_buffer()
        buf.set_text(self.files[self.source])
        buf.set_enable_undo(True)

        def on_edit(b):
            self.files[self.source] = buffer_text(b)
            self.changed()

        buf.connect("changed", on_edit)
        self.diagnostic = label(
            "编译通过   ·   Ctrl + S 保存" if self.ready else self.tip.get_text(),
            "minor",
            wrap=True,
        )
        self.diagnostic.set_lines(4)
        self.diagnostic.set_ellipsize(Pango.EllipsizeMode.END)
        self.diagnostic.set_selectable(True)
        return tall(
            col(
                box(
                    wide(pick),
                    btn("恢复", self.revert, "flatbtn"),
                    btn("SDK", self.sdk, "flatbtn"),
                ),
                scroll(self.code),
                self.diagnostic,
                cls="block",
            )
        )

    def sdk(self):
        v = Gtk.TextView(
            monospace=True, wrap_mode=Gtk.WrapMode.WORD_CHAR, editable=False
        )
        v.get_buffer().set_text((lib.HERE / "sdk/README.md").read_text())
        win = self.dialog("InkFlow UI SDK", 730, 550)
        win.set_child(scroll(v))

    def designer(self):
        from designer import panel

        return panel(self)

    def settings(self):
        def change(k, v):
            self.opts[k] = v
            try:
                self.opts = lib.settings() | {k: v}
                lib.save_settings(self.opts)
            except Exception as ex:
                self.notify(str(ex), True)
                return
            if k == "scheme":
                for e in self.scene.editors:
                    if e.raw:
                        e.compose("ni" if v != "quanpin" else e.demo, sample=True)
            self.page = 1
            self.selected = 0
            self.queue()
            self.notify(
                "输入设置已保存  ·  下一次组词时生效"
                if lib.installed()
                else "试打设置已保存  ·  安装后会沿用"
            )

        self.scheme = dropdown(
            ["全拼", "小鹤双拼", "自然码双拼", "微软双拼", "手道双拼", "智能 ABC 双拼"],
            lib.SCHEMES.index(self.opts["scheme"]),
            lambda i: change("scheme", lib.SCHEMES[i]),
        )
        self.count = dropdown(
            [f"{n} 个" for n in range(3, 10)],
            int(self.opts["count"]) - 3,
            lambda i: change("count", str(3 + i)),
        )
        b = col(
            label("输入方案", "h"),
            self.scheme,
            box(wide(label("每页候选数")), self.count),
            divider(),
            gap=18,
            cls="block",
        )
        for key, name, desc in [
            ("chinese", "中文标点", "在系统输入时使用中文标点"),
            ("mixed", "中英文混输", "全拼中可夹英文单词，如 jintianxierustdaima"),
            ("correct", "全拼智能纠错", "提示字母错序和邻键误触，保留原候选"),
            ("fuzzy", "平翘舌模糊音", "z / zh、c / ch、s / sh"),
            ("nasal", "前后鼻音", "an / ang、en / eng、in / ing 等"),
            ("nl", "鼻边音", "n / l"),
            (
                "learning",
                "本地词频学习",
                "选词两次后调频。关闭可恢复基础排序，卸载保留个人词库",
            ),
            ("context", "学习词语搭配", "仅在开启词频学习时生效"),
        ]:
            sw = Gtk.Switch(active=self.opts[key] == "1", valign=Gtk.Align.CENTER)
            sw.connect(
                "notify::active",
                lambda o, _, k=key: change(k, str(int(o.get_active()))),
            )
            if key == "learning":
                learn_switch = sw
                sw.set_sensitive(self.opts["personal"] == "1")
            if key == "context":
                sw.set_sensitive(learn_switch.get_active())
                learn_switch.connect(
                    "notify::active",
                    lambda obj, _, target=sw: target.set_sensitive(obj.get_active()),
                )
            b.append(
                box(wide(col(label(name), label(desc, "fine", wrap=True), gap=4)), sw)
            )
        b.append(divider())
        b.append(
            btn(
                "快捷键与个人词库",
                lambda: subprocess.Popen(
                    ["/usr/bin/python3", "-B", str(lib.HERE / "app/center.py")]
                ),
            )
        )
        b.append(label("基础操作", "h"))
        for left, right in [
            ("数字或空格", "选词"),
            ("← →", "改字时移动"),
            ("Enter", "确认改句"),
            ("Esc", "退回拼音或取消"),
        ]:
            b.append(box(wide(label(left)), label(right, "minor")))
        b.append(
            label(
                "工作台试打不学习。安装后点“系统试打”体验调频和改字。普通组词时回车提交原文。",
                "minor",
                wrap=True,
            )
        )
        return b

    def save(self, clone=False):
        if not self.ready:
            self.notify("请等预览通过后再保存", True)
            return
        try:
            f = self.files.copy()
            m = lib.conf(f)
            if (
                clone or self.key in lib.STOCK and f != lib.original(self.key)
            ) and lib.title(f) == lib.title(lib.original(self.key)):
                m["name"] = lib.title(f)[:24] + " · 副本"
                f["manifest.json"] = lib.dump(m)
            k = lib.save(self.key, f, clone)
            self.load(k)
            self.notify(
                "已保存并切换  ·  " + lib.title(f)
                if lib.installed()
                else "已保存到本地  ·  安装后将使用「" + lib.title(f) + "」"
            )
        except Exception as ex:
            self.notify(str(ex), True)

    def dialog(self, title, w, h):
        win = Gtk.Window(
            title=title, modal=True, transient_for=self.window, destroy_with_parent=True
        )
        win.set_default_size(w, h)
        win.present()
        return win

    def confirm(self, title, message, verb, fn):
        win = self.dialog(title, 400, 170)

        def accept():
            win.destroy()
            fn()

        text = label(message, wrap=True)
        text.set_max_width_chars(30)
        win.set_child(
            col(
                tall(text),
                box(
                    wide(Gtk.Box()),
                    btn("取消", win.destroy),
                    btn(verb, accept, "primary"),
                ),
                cls="block",
                gap=22,
            )
        )

    def revert(self):
        def reset():
            (lib.HOME / "drafts" / (self.key + ".json")).unlink(missing_ok=True)
            self.load(self.key)

        self.confirm("恢复主题", "将丢弃这个主题尚未保存的修改。", "恢复", reset)

    def restore(self, files):
        self.files = files
        lib.store_draft(self.key, self.files)
        self.load(self.key)
        self.notify("已载入草稿，检查预览后可保存")

    def history(self):
        win = self.dialog("版本记录", 430, 360)
        b = col(
            label(
                "保留最近 20 个已替换的版本。恢复后先预览，保存时才会生效。",
                "minor",
                wrap=True,
            ),
            divider(),
            cls="block",
            gap=13,
        )
        paths = lib.history(self.key)
        if not paths:
            b.append(label("此主题还没有历史版本", "minor"))
        for p in paths:
            f = lib.load(p)
            if not lib.valid(f) or not p.stem.isdigit():
                continue
            stamp = datetime.datetime.fromtimestamp(int(p.stem) / 1e9).strftime(
                "%m-%d  %H:%M:%S"
            )

            def back(d=f):
                win.destroy()
                self.restore(d)

            b.append(
                box(
                    wide(col(label(lib.title(f), "h", True), label(stamp, "minor"))),
                    btn("恢复到草稿", back),
                )
            )
        win.set_child(scroll(b))

    def exchange(self, export):
        from designer import parse, serialize
        from pathlib import Path

        if export and not self.ready:
            self.notify("请先修复预览错误", True)
            return
        data = serialize(self.files) if export else None
        dialog = Gtk.FileDialog(title="导出主题" if export else "导入可信主题")

        from gi.repository import Gio

        docs = Path(
            GLib.get_user_special_dir(GLib.UserDirectory.DIRECTORY_DOCUMENTS)
            or Path.home() / "Documents"
        )
        dialog.set_initial_folder(
            Gio.File.new_for_path(str(docs if docs.is_dir() else Path.home()))
        )

        def chosen(d, result):
            try:
                f = d.save_finish(result) if export else d.open_finish(result)
                if not f.get_path():
                    raise ValueError("请选择本地文件")
                path = Path(f.get_path())
                if export:
                    if path.suffix.lower() != ".json":
                        raise ValueError("请保存为 .inkflow.json 文件")
                    lib.put(path, data)
                    self.notify("已导出 " + path.name)
                else:
                    if path.stat().st_size > 550000:
                        raise ValueError("文件太大")
                    files = parse(path.read_text())

                    def use():
                        self.load(lib.create_design(files))
                        self.show(0)
                        self.notify("已导入独立草稿，请预览后保存")

                    self.confirm(
                        "导入本地主题",
                        "仅打开可信来源的脚本。将运行「"
                        + lib.title(files)
                        + "」的 TSX 并创建新草稿。",
                        "加载预览",
                        use,
                    )
            except GLib.Error as ex:
                if not ex.matches(Gtk.DialogError.quark(), Gtk.DialogError.DISMISSED):
                    self.notify(ex.message, True)
            except Exception as ex:
                self.notify(str(ex), True)

        if export:
            dialog.set_initial_name(
                re.sub(r"[^\w一-龥-]", "_", lib.title(self.files)) + ".inkflow.json"
            )
            dialog.save(self.window, None, chosen)
        else:
            dialog.open(self.window, None, chosen)

    def install(self):
        if self.busy:
            return
        if lib.installed():

            def trial():
                p = subprocess.run(
                    ["bash", str(lib.BASE / "scripts/try.sh")],
                    capture_output=True,
                    text=True,
                )
                if p.returncode:
                    raise ValueError(p.stderr[-250:])

            background(trial, lambda _, err: self.notify(err, True) if err else None)
            return

        def refresh():
            self.update_mode()
            self.menu_update()

        install_dialog(self.window, refresh)


def install_dialog(parent, refresh):
    upgrading = lib.installed_version() in ("InkFlow 0.10", "InkFlow 0.11")
    action = "升级" if upgrading else "安装"
    win = Gtk.Window(
        title=action + " InkFlow",
        transient_for=parent,
        modal=True,
        destroy_with_parent=True,
    )
    win.set_default_size(432, 200)
    text = label(
        (
            "将升级到 0.12，保留词库、快捷键和主题。"
            if upgrading
            else "将为当前用户添加 InkFlow 和 GNOME 扩展，保留默认输入法。"
        )
        + "请先结束正在输入的文字。操作会临时重启运行中的 Fcitx5，完成后请注销再登录。",
        wrap=True,
    )
    text.set_max_width_chars(32)
    buttons = box(wide(Gtk.Box()))

    def begin():
        win.set_deletable(False)
        buttons.set_visible(False)
        text.set_text("正在校验并" + action + "，请稍候…")

        def run():
            result = subprocess.run(
                ["bash", str(lib.HERE / "scripts/install.sh")],
                text=True,
                capture_output=True,
            )
            if result.returncode:
                raise ValueError((result.stderr or result.stdout)[-550:])
            return result.stdout.strip()

        def done(message, error):
            win.set_deletable(True)
            win.set_title(action + ("未完成" if error else "完成"))
            win.set_child(
                col(
                    tall(label(error or message, wrap=True)),
                    btn("知道了", win.destroy),
                    cls="block",
                )
            )
            refresh()

        background(run, done)

    buttons.append(btn("取消", win.destroy))
    buttons.append(btn("确认" + action, begin, "primary"))
    win.set_child(col(tall(text), buttons, cls="block", gap=20))
    win.present()


def main():
    os.umask(0o077)
    app = Gtk.Application(application_id="io.github.inkflow.Studio")

    def launch(a):
        if not a.get_windows():
            a.studio = Studio(a)
        else:
            a.studio.window.present()

    app.connect("activate", launch)
    app.run(None)


if __name__ == "__main__":
    main()
