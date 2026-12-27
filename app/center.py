"""InkFlow settings. All writes are explicit and work without a running desktop IM."""

import json
import os
import shutil
import subprocess
from pathlib import Path

import library as lib
from visual import (
    Gtk,
    Gdk,
    GLib,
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
)
from studio import background, dropdown

TITLES = {
    "switch": "切换中英文",
    "punct": "切换中英文标点",
    "traditional": "切换简繁体",
    "width": "切换全半角",
    "prev": "上一页",
    "next": "下一页",
    "edit": "整句改字 · 向左",
    "edit_right": "改字向右",
    "first": "以词定字 · 首字",
    "last": "以词定字 · 末字",
    "quick": "快捷短语",
    "pin": "置顶候选",
    "fix": "固定当前位置",
    "unfix": "取消固定",
    "remove": "移除候选 · 连按两次",
    "theme": "切换主题",
}
TAPS = {
    "Shift_L,Shift_R": "左右 Shift",
    "Shift_L": "左 Shift",
    "Shift_R": "右 Shift",
    "Control_L,Control_R": "左右 Ctrl",
    "": "禁用",
}
KINDS = {"pinyin": "拼音", "english": "英文", "quick": "短语"}
NAMES = {
    "Control": "Ctrl",
    "Super": "Super",
    "space": "空格",
    "period": ".",
    "minus": "−",
    "equal": "=",
    "bracketleft": "[",
    "bracketright": "]",
    "Page_Up": "PgUp",
    "Page_Down": "PgDn",
    "Up": "↑",
    "Down": "↓",
    "Left": "←",
    "Right": "→",
    "BackSpace": "退格",
}


def key_name(combo):
    if combo in TAPS:
        return TAPS[combo]
    return "  /  ".join(
        " + ".join(
            NAMES.get(k, k.upper() if len(k) == 1 else k) for k in entry.split("+")
        )
        for entry in combo.split(",")
    )


def card(*rows):
    group = col(gap=11, cls="paper")
    for i, row in enumerate(rows):
        if i:
            group.append(divider())
        group.append(row)
    return group


def line(name, control, tip=None):
    text = col(label(name), gap=3)
    if tip:
        sub = label(tip, "minor", wrap=True)
        sub.set_max_width_chars(47)
        text.append(sub)
    control.set_valign(Gtk.Align.CENTER)
    return box(wide(text), control, gap=15)


def dictionary(**request):
    # Use the same version and profile as the installed plugin.
    root = lib.BASE if lib.installed() else lib.HERE
    result = subprocess.run(
        [
            str(root / "lib/inkflow-dict"),
            str(root / "resources"),
            str(lib.BASE.parent / "inkflow-user"),
        ],
        input=json.dumps(request, ensure_ascii=False),
        capture_output=True,
        text=True,
        timeout=30,
    )
    if result.returncode:
        raise ValueError(result.stderr.strip() or "水杉无法访问个人词库")
    return json.loads(result.stdout)


class Center:
    def __init__(self, app):
        style()
        paint = Gtk.CssProvider()
        paint.load_from_string("""
          .settings {background:#f5f8f7; padding:24px 28px 30px;}
          .settings .paper {padding:16px 20px; border-radius:14px;}
          .settings .big {font-size:23px; letter-spacing:0.2px;}
          .settings switch:checked {background:#146450;}
          .settings switch {min-width:42px;}
          .sidebar07 {background:white; padding:24px 15px 16px; border-right:1px solid #dfebe5;}
          .sidebar07 button {padding:11px 12px;}
          .sidebar07 .minor {font-size:12px;}
          .settings .h {margin-top:4px;}
          .settings .keycap {font-weight:600; border-radius:7px; padding:4px 12px;}
          .settings .keycap:hover {color:#0f614b;}
          button.danger {color:#a43429;}
          .dialog07 {padding:22px;}
        """)
        Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), paint, 650)
        self.window = Gtk.ApplicationWindow(application=app, title="InkFlow · 设置中心")
        self.window.set_default_size(930, 670)
        self.notice = label("", "green", clip=True)
        bar = Gtk.HeaderBar()
        bar.set_title_widget(label("输入法设置", "h"))
        bar.pack_start(self.notice)
        bar.pack_end(btn("系统试打" if lib.installed() else "预览与安装", self.trial))
        self.window.set_titlebar(bar)
        logo = Gtk.Image.new_from_file(str(lib.ASSETS / "inkflow.svg"))
        logo.set_pixel_size(38)
        side = col(
            box(
                logo,
                col(
                    label("InkFlow", "brand"), label("拼音输入法   0.7", "minor"), gap=1
                ),
                gap=12,
            ),
            label("", "fine"),
            gap=5,
            cls="sidebar07",
        )
        side.set_size_request(198, -1)
        side.set_hexpand(False)
        self.pages = [
            ("输入与语言", "input-keyboard-symbolic", self.language),
            (
                "快捷键",
                "preferences-desktop-keyboard-shortcuts-symbolic",
                self.shortcuts,
            ),
            ("个人词库", "accessories-dictionary-symbolic", self.words),
            ("候选与学习", "view-list-symbolic", self.candidates),
            ("外观与主题", "applications-graphics-symbolic", self.appearance),
        ]
        self.nav = []
        for i, (title, icon, _) in enumerate(self.pages):
            button = btn(
                box(Gtk.Image.new_from_icon_name(icon), wide(label(title)), gap=12),
                lambda j=i: self.show(j),
                "item",
            )
            side.append(button)
            self.nav.append(button)
        side.append(tall(box()))
        side.append(divider())
        side.append(
            btn(
                box(
                    Gtk.Image.new_from_icon_name("open-menu-symbolic"),
                    wide(label("主题工作台")),
                ),
                self.studio,
                "item",
            )
        )
        side.append(
            label(
                "已安装  ·  Fcitx5" if lib.installed() else "本地预览  ·  尚未安装",
                "minor",
            )
        )
        self.contents = wide(scroll(box()))
        self.window.set_child(box(side, self.contents, gap=0))
        self.timer = 0
        self.page = 0
        self.epoch = 0
        self.show(0)
        self.window.present()

    def message(self, text, error=False):
        self.notice.set_text(text)
        self.notice.set_tooltip_text(text)
        (self.notice.add_css_class if error else self.notice.remove_css_class)("bad")
        if self.timer:
            GLib.source_remove(self.timer)

        def clear():
            self.notice.set_text("")
            self.timer = 0

        self.timer = GLib.timeout_add(4300, clear)

    def studio(self):
        subprocess.Popen(["/usr/bin/python3", "-B", str(lib.HERE / "app/studio.py")])

    def trial(self):
        if not lib.installed():
            self.studio()
            return
        subprocess.Popen(["/bin/bash", str(lib.BASE / "try.sh")])

    def dialog(self, title):
        win = Gtk.Window(transient_for=self.window, modal=True, title=title)
        win.set_default_size(440, -1)
        return win

    def show(self, i):
        self.page = i
        self.epoch += 1
        self.opts = lib.settings()
        self.keys = lib.keymap()
        for j, b in enumerate(self.nav):
            (b.add_css_class if i == j else b.remove_css_class)("current")
        title, _, build = self.pages[i]
        self.body = col(label(title, "big"), gap=15, cls="settings")
        self.body.set_valign(Gtk.Align.START)
        self.contents.set_child(self.body)
        self.contents.get_vadjustment().set_value(0)
        build()

    def add(self, *items):
        for item in items:
            self.body.append(item)

    def setting(self, k, v):
        data = lib.settings()
        data[k] = v
        if data["personal"] == "0":
            data["learning"] = "0"
        if data["learning"] == "0":
            data["context"] = "0"
        try:
            lib.save_settings(data)
        except OSError as e:
            self.message(str(e), True)
            return
        self.opts = data
        self.message(
            "已保存，下次组词生效" if lib.installed() else "已保存，安装时应用"
        )
        if k in ("personal", "learning"):
            self.show(self.page)

    def switch(self, k, title, hint=None, enabled=True):
        control = Gtk.Switch(active=self.opts[k] == "1", sensitive=enabled)
        control.connect(
            "notify::active",
            lambda sw, *_: self.setting(k, "1" if sw.get_active() else "0"),
        )
        return line(title, control, hint)

    def set_key(self, k, v, warning=None):
        mapping = lib.keymap()
        for other, val in mapping.items():
            if other in (k, "pending") or not v:
                continue
            if set(val.lower().split(",")) & set(v.lower().split(",")):
                error = "已分配给“" + TITLES[other] + "”"
                if warning is not None:
                    warning.set_text(error)
                else:
                    self.message(error, True)
                    self.show(self.page)
                return False
        mapping[k] = v
        try:
            lib.save_keys(mapping)
        except OSError as e:
            self.message(str(e), True)
            return False
        self.message("快捷键已保存")
        self.show(self.page)
        return True

    def language(self):
        mapping = self.keys["switch"]
        choices = list(TAPS)
        if mapping not in choices:
            choices.append(mapping)

        def choose(i):
            if i == len(choices):
                self.capture("switch", True)
            else:
                self.set_key("switch", choices[i])

        change = dropdown(
            [key_name(x) for x in choices] + ["录制组合键…"],
            choices.index(mapping),
            choose,
        )
        states = ["raw", "finish", "cancel"]
        if self.keys["pending"] not in states:
            self.keys["pending"] = "raw"
        pending = dropdown(
            ["提交原始拼音", "提交当前候选", "放弃这次输入"],
            states.index(self.keys["pending"]),
            lambda i: self.set_key("pending", states[i]),
        )
        scheme = dropdown(
            ["全拼", "小鹤双拼", "自然码", "微软双拼", "手道双拼", "智能 ABC"],
            lib.SCHEMES.index(self.opts["scheme"]),
            lambda i: self.setting("scheme", lib.SCHEMES[i]),
        )
        self.add(
            card(
                line("拼音方案", scheme),
                line(
                    "中英文切换",
                    change,
                    "Fcitx5 默认接管左 Shift。若有冲突，请改用右 Shift 或其他按键。",
                ),
                line("切换时正在输入的拼音", pending),
            ),
            label("输入习惯", "h"),
            card(
                self.switch("chinese", "中文标点", "英文模式保留原始按键。"),
                self.switch("mixed", "中英文混输", "全拼试试 jintianxierustdaima"),
                self.switch(
                    "correct", "全拼纠错", "识别邻键和字母错序。回车保留原文。"
                ),
            ),
            label("模糊音", "h"),
            card(
                self.switch("fuzzy", "平翘舌  z / zh、c / ch、s / sh"),
                self.switch("nasal", "前后鼻音  an / ang、en / eng"),
                self.switch("nl", "鼻边音  n / l"),
            ),
        )

    def capture(self, k, reset=False):
        win = self.dialog(TITLES[k])
        notice = label("按下组合键或功能键，Esc 取消。", "minor", wrap=True)
        preview = label(key_name(self.keys[k]), "big")

        def close(*_):
            if reset:
                self.show(self.page)

        win.connect("close-request", close)
        defaults = lib.default_keys()

        def apply(v):
            if self.set_key(k, v, notice):
                win.destroy()

        save = btn("使用此按键", lambda: apply(win.result), "primary")
        save.set_sensitive(False)
        win.set_child(
            col(
                label("录制快捷键", "h"),
                preview,
                notice,
                box(
                    btn("恢复默认", lambda: apply(defaults[k])),
                    btn("禁用", lambda: apply("")),
                    wide(box()),
                    save,
                ),
                gap=16,
                cls="dialog07",
            )
        )

        def key(_, sym, code, mods):
            if sym == Gdk.KEY_Escape:
                win.close()
                return True
            name = Gdk.keyval_name(Gdk.keyval_to_lower(sym)) or ""
            if name.startswith(
                ("Control_", "Shift_", "Alt_", "Super_", "Meta_", "ISO_")
            ):
                return True
            parts = [
                n
                for n, mask in (
                    ("Control", Gdk.ModifierType.CONTROL_MASK),
                    ("Alt", Gdk.ModifierType.ALT_MASK),
                    ("Super", Gdk.ModifierType.SUPER_MASK),
                    ("Shift", Gdk.ModifierType.SHIFT_MASK),
                )
                if mods & mask
            ]
            if not name or (
                not parts
                and not (
                    Gdk.KEY_F1 <= sym <= Gdk.KEY_F35
                    or (
                        k in ("prev", "next", "first", "last")
                        and name
                        in (
                            "bracketleft",
                            "bracketright",
                            "minus",
                            "equal",
                            "Page_Up",
                            "Page_Down",
                            "comma",
                            "period",
                        )
                    )
                )
            ):
                notice.set_text("请使用带修饰键的组合或功能键，避免覆盖正常打字。")
                save.set_sensitive(False)
                return True
            if "Shift" in parts:
                name = Gdk.keyval_name(sym) or name
            win.result = "+".join(parts + [name])
            preview.set_text(key_name(win.result))
            notice.set_text("请确认没有与系统快捷键冲突。")
            save.set_sensitive(True)
            return True

        keys = Gtk.EventControllerKey.new()
        keys.set_propagation_phase(Gtk.PropagationPhase.CAPTURE)
        keys.connect("key-pressed", key)
        win.add_controller(keys)
        win.present()

    def shortcuts(self):
        self.add(
            line(
                "点击按键可重新录制、恢复默认或禁用。",
                btn("恢复全部默认", self.reset_keys),
            )
        )
        for title, group in [
            ("输入模式", ["switch", "punct", "traditional", "width", "quick"]),
            (
                "候选与翻页",
                ["prev", "next", "first", "last", "pin", "fix", "unfix", "remove"],
            ),
            ("编辑与外观", ["edit", "edit_right", "theme"]),
        ]:
            self.add(
                label(title, "h"),
                card(
                    *(
                        line(
                            TITLES[k],
                            css(
                                btn(
                                    key_name(self.keys[k]),
                                    lambda key=k: self.capture(key),
                                ),
                                "keycap",
                            ),
                        )
                        for k in group
                    )
                ),
            )
        self.add(
            label(
                "全局切换优先。简繁和全半角调用 Fcitx5 附加组件。单独的 Shift 或 Ctrl 在“输入与语言”中选择。",
                "minor",
                wrap=True,
            )
        )
        if shutil.which("fcitx5-configtool"):
            self.add(
                btn(
                    "打开 Fcitx5 全局配置",
                    lambda: subprocess.Popen(["fcitx5-configtool"]),
                )
            )

    def reset_keys(self):
        win = self.dialog("恢复快捷键")

        def reset():
            lib.save_keys(lib.default_keys())
            win.destroy()
            self.show(1)
            self.message("已恢复默认快捷键")

        win.set_child(
            col(
                label("恢复全部快捷键和中英文切换设置？"),
                box(btn("取消", win.destroy), btn("恢复默认", reset, "primary")),
                cls="dialog07",
            )
        )
        win.present()

    def candidates(self):
        count = dropdown(
            ["3 个", "4 个", "5 个"],
            int(self.opts["count"]) - 3,
            lambda i: self.setting("count", str(i + 3)),
        )
        self.add(
            card(
                line("每页候选数", count),
                self.switch(
                    "personal",
                    "使用个人词库",
                    "关闭后仅使用基础词库，同时暂停学习与候选管理。",
                ),
                self.switch(
                    "learning",
                    "本地词频学习",
                    "两次选择相同候选可提升排序，关闭后停止新增学习。",
                    self.opts["personal"] == "1",
                ),
                self.switch(
                    "context",
                    "学习词语搭配",
                    "根据最近选中的词调整候选。",
                    self.opts["learning"] == "1",
                ),
            ),
            label("管理候选", "h"),
            card(
                line(
                    "右键点候选词",
                    btn("设置快捷键", lambda: self.show(1)),
                    "可以置顶、固定、取消固定或移除。单个汉字受到保护。",
                ),
                line(
                    "键盘操作",
                    label("↑  ↓", "badge"),
                    "先上下选择，固定快捷键会记住当前页内的位置。移除需在 2.5 秒内连按两次。",
                ),
            ),
            label("工作台预览独立运行，不读写个人词库。", "minor"),
        )

    def appearance(self):
        self.add(
            card(
                line(
                    "候选条与主题",
                    btn("打开工作台", self.studio, "primary"),
                    "挑选日常主题，调整字体和颜色，或使用 AI 设计。",
                )
            )
        )
        for name in lib.DAILY:
            info = lib.conf(lib.original(name))
            self.add(line(info["name"], label(info.get("description", ""), "minor")))

    def words(self):
        if self.opts["personal"] != "1":
            self.add(
                line(
                    "个人词库当前停用。仍可编辑，启用后参与选词。",
                    btn("去启用", lambda: self.show(3)),
                )
            )
        self.word_rows = []
        self.search = wide(Gtk.SearchEntry(placeholder_text="搜索读音、单词或内容"))
        self.search.connect("search-changed", lambda *_: self.display_words())
        self.listbox = col(gap=10)
        self.word_count = label("正在读取个人词库…", "minor")
        self.add(
            box(self.search, btn("添加词条", self.edit_word, "primary")),
            box(
                wide(self.word_count),
                btn("导入", lambda: self.exchange(False)),
                btn("导出", lambda: self.exchange(True)),
            ),
            self.listbox,
        )
        epoch = self.epoch

        def done(rows, error):
            if epoch != self.epoch:
                return
            if error:
                self.word_count.set_text(error)
                return
            self.word_rows = rows
            self.display_words()

        background(lambda: dictionary(action="list"), done)

    def display_words(self, offset=0):
        while self.listbox.get_first_child():
            self.listbox.remove(self.listbox.get_first_child())
        q = self.search.get_text().casefold().replace("'", "").replace(" ", "")
        rows = [
            r
            for r in self.word_rows
            if q in (r["key"] + r["value"]).casefold().replace("'", "").replace(" ", "")
        ]
        self.word_count.set_text(f"{len(rows)} 条  ·  本机保存")
        if not rows:
            self.listbox.append(
                card(
                    label("没有匹配的词条" if q else "记住常用的名字、英文和短语", "h"),
                    label(
                        "拼音按音节分开，如 mo liu → 墨流。英文可保留大小写。", "minor"
                    ),
                    label(
                        "短语可用 "
                        + key_name(self.keys["quick"])
                        + " 进入，再输入缩写选词。",
                        "minor",
                    ),
                )
            )
        for row in rows[offset : offset + 30]:
            title = label(row["value"], "h", clip=True)
            title.set_tooltip_text(row["value"])
            self.listbox.append(
                box(
                    label(KINDS.get(row["kind"], row["kind"]), "badge"),
                    wide(col(title, label(row["key"], "minor", clip=True), gap=3)),
                    btn("编辑", lambda r=row: self.edit_word(r), "flatbtn"),
                    css(
                        btn("删除", lambda r=row: self.edit_word(r, True), "flatbtn"),
                        "danger",
                    ),
                    cls="paper",
                )
            )
        if len(rows) > 30:
            pages = box()
            if offset:
                pages.append(btn("上一页", lambda: self.display_words(offset - 30)))
            if len(rows) > offset + 30:
                pages.append(btn("下一页", lambda: self.display_words(offset + 30)))
            self.listbox.append(pages)

    def edit_word(self, old=None, delete=False):
        win = self.dialog("删除词条" if delete else "编辑词条" if old else "添加词条")
        tip = label("", "minor", wrap=True)
        name = Gtk.Entry(text=old["key"] if old else "")
        value = Gtk.Entry(text=old["value"] if old else "")

        def change(i):
            tip.set_text(
                [
                    "每个汉字对应一个音节，音节用空格隔开。",
                    "输入码用小写英文字母，内容可保留大小写。",
                    "输入码使用字母，按快捷短语键后输入。",
                ][i]
            )
            name.set_placeholder_text(["mo liu", "inkflow", "yx"][i])
            value.set_placeholder_text(["墨流", "InkFlow", "hello@example.org"][i])

        i = list(KINDS).index(old["kind"]) if old else 0
        kind = dropdown(list(KINDS.values()), i, change)
        change(i)
        error = label("", "bad", wrap=True)

        def go():
            after = None
            if not delete:
                after = dict(
                    kind=list(KINDS)[kind.get_selected()],
                    key=name.get_text().strip(),
                    value=value.get_text().strip(),
                )
                if after["kind"] == "quick" and not after["key"].isalpha():
                    error.set_text("快捷短语的输入码请使用英文字母。")
                    return
                if not after["key"] or not after["value"]:
                    error.set_text("请输入完整的输入码与内容。")
                    return
                if old:
                    after["weight"] = min(old["weight"], 100_000_000)
            win.set_sensitive(False)

            def done(_, problem):
                win.set_sensitive(True)
                if problem:
                    error.set_text("未保存，请检查输入码和内容。\n" + problem)
                    return
                win.destroy()
                self.changed_words("已删除" if delete else "词条已保存")

            background(lambda: dictionary(action="edit", old=old, new=after), done)

        layout = col(gap=12, cls="dialog07")
        if delete:
            layout.append(label("确认删除这个个人词条？", "h"))
            layout.append(label(old["value"], wrap=True))
        else:
            for child in [
                line("类型", kind),
                label("输入码", "h"),
                name,
                label("内容", "h"),
                value,
                tip,
            ]:
                layout.append(child)
        layout.append(error)
        layout.append(
            box(
                wide(box()),
                btn("取消", win.destroy),
                btn("删除" if delete else "保存词条", go, "primary"),
            )
        )
        win.set_child(layout)
        win.present()

    def changed_words(self, message):
        # Explicit dictionary maintenance invalidates outstanding session caches at the next composition.
        lib.save_settings(lib.settings())
        if self.page == 2:
            self.show(2)
        self.message(message)

    def exchange(self, export):
        chooser = Gtk.FileDialog(title="导出个人词条" if export else "导入个人词条")
        if export:
            chooser.set_initial_name("InkFlow-个人词库.json")

        def chosen(d, res):
            try:
                f = d.save_finish(res) if export else d.open_finish(res)
            except GLib.Error:
                return
            if not f.get_path():
                self.message("请选择本地文件", True)
                return
            path = Path(f.get_path())
            if export:

                def write():
                    entries = dictionary(action="list")
                    lib.put(path, lib.dump(entries))

                background(
                    write, lambda _, err: self.message(err or "导出完成", bool(err))
                )
                return
            data = lib.load(path)
            if (
                not isinstance(data, list)
                or not data
                or len(data) > 1000
                or any(
                    not isinstance(row, dict)
                    or not isinstance(row.get("kind"), str)
                    or row.get("kind") not in KINDS
                    or not all(isinstance(row.get(k), str) for k in ("key", "value"))
                    for row in data
                )
            ):
                self.message("请选择 InkFlow 词库 JSON，单批最多 1000 条。", True)
                return
            win = self.dialog("导入个人词条")

            def begin():
                win.destroy()

                def job():
                    return dictionary(action="import", rows=data)

                def done(n, err):
                    if err:
                        self.message(err, True)
                    else:
                        self.changed_words(f"已导入 {n} 条，跳过 {len(data) - n} 条")

                self.message("正在导入…")
                background(job, done)

            win.set_child(
                col(
                    label(f"将导入 {len(data)} 条词条，保留原有词库。"),
                    box(btn("取消", win.destroy), btn("开始导入", begin, "primary")),
                    cls="dialog07",
                )
            )
            win.present()

        if export:
            chooser.save(self.window, None, chosen)
        else:
            chooser.open(self.window, None, chosen)


def main():
    os.umask(0o077)
    app = Gtk.Application(application_id="io.github.inkflow.Settings")

    def launch(a):
        if not a.get_windows():
            a.center = Center(a)
        else:
            a.center.window.present()

    app.connect("activate", launch)
    app.run(None)


if __name__ == "__main__":
    main()
