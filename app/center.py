"""InkFlow settings. All writes are explicit and work without a running desktop IM."""

import json
import os
import shutil
import subprocess
from pathlib import Path

import library as lib
import lexicon
import diagnostics
import time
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
import night
from visual import background, dropdown, install_dialog, symbol

TITLES = {
    "switch": "切换中英文",
    "second": "选择第二候选",
    "third": "选择第三候选",
    "private": "切换临时无痕模式",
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
    "calc": "计算与金额大写",
    "date": "日期与时间",
    "unicode": "Unicode 字符",
    "symbol": "符号检索",
    "chaizi": "拆字查字",
    "emoji": "当前候选的表情",
    "pin": "置顶候选",
    "fix": "固定当前位置",
    "unfix": "取消固定",
    "remove": "移除候选 · 连按两次",
    "theme": "切换主题",
    "expand": "展开或收起候选",
    "reading": "候选详情与释义",
    "syllable_left": "上一个音节",
    "syllable_right": "下一个音节",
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
    group = col(gap=0, cls="paper")
    for i, row in enumerate(rows):
        if i:
            group.append(divider())
        group.append(row)
    return group


def line(name, control):
    control.set_valign(Gtk.Align.CENTER)
    return box(wide(label(name, clip=True)), control, gap=15, cls="line")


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
        self.window = css(
            Gtk.ApplicationWindow(application=app, title="InkFlow"), "main"
        )
        self.window.set_default_size(940, 570)
        self.window.set_size_request(810, 515)
        self.window.set_titlebar(Gtk.Box(visible=False))
        self.window.connect("close-request", self.close)
        self.timer = self.epoch = 0
        self.page = -1
        self.pages = [
            ("输入习惯", "tune", self.language),
            ("快捷键", "keyboard", self.shortcuts),
            ("个人词库", "book", self.words),
            ("外观", "look", self.appearance),
            ("隐私与数据", "shield", self.privacy),
            ("应用偏好", None, self.applications),
            ("更多输入设置", None, self.advanced),
            ("诊断", None, self.health),
        ]
        logo = Gtk.Image.new_from_file(str(lib.ASSETS / "inkflow.svg"))
        logo.set_pixel_size(43)
        brand = box(logo, label("InkFlow", "brand"), gap=9, cls="logo")
        side = col(Gtk.WindowHandle(child=brand), gap=6, cls="sidebar")
        side.set_size_request(202, -1)
        side.set_hexpand(False)
        self.nav = []
        for i, (title, icon, _) in enumerate(self.pages[:5]):
            button = btn(
                box(symbol(icon), wide(label(title)), gap=14),
                lambda j=i: self.show(j),
                "item",
            )
            side.append(button)
            self.nav.append(button)
        side.append(Gtk.WindowHandle(vexpand=True))
        if not lib.installed():
            self.install_button = btn(lib.install_label(), self.install, "primary")
            side.append(self.install_button)
        side.append(
            btn(
                box(
                    symbol("help"),
                    wide(label("帮助")),
                    gap=14,
                ),
                self.help,
                "item",
            )
        )
        self.contents = wide(scroll(box()))
        root = css(Gtk.Overlay(child=box(side, self.contents, gap=0)), "rootview")
        controls = Gtk.WindowControls(side=Gtk.PackType.END)
        controls.set_halign(Gtk.Align.END)
        controls.set_valign(Gtk.Align.START)
        root.add_overlay(controls)
        self.notice = label("", "toast", wrap=True)
        self.notice.set_visible(False)
        self.notice.set_halign(Gtk.Align.CENTER)
        self.notice.set_valign(Gtk.Align.END)
        root.add_overlay(self.notice)
        self.window.set_child(root)
        self.show(0)
        self.window.present()
        self.window.set_focus_visible(False)

    def close(self, *_):
        if self.timer:
            GLib.source_remove(self.timer)
        self.epoch += 1
        return False

    def message(self, text, error=True):
        if not text:
            return
        self.notice.set_text(text)
        if error:
            self.notice.add_css_class("bad")
        self.notice.set_visible(True)
        if self.timer:
            GLib.source_remove(self.timer)

        def clear():
            self.notice.set_visible(False)
            self.timer = 0

        self.timer = GLib.timeout_add(4300, clear)

    def install(self):
        def refresh():
            self.install_button.set_visible(not lib.installed())
            self.show(0)

        install_dialog(self.window, refresh)

    def dialog(self, title, width=440, height=-1):
        win = Gtk.Window(
            transient_for=self.window, modal=True, title=title, destroy_with_parent=True
        )
        win.set_default_size(width, height)
        return win

    def help(self):
        win = self.dialog("帮助")

        def diagnostics_page():
            win.destroy()
            self.show(7)

        win.set_child(
            col(
                card(
                    line("中英文切换", label(key_name(self.keys["switch"]))),
                    line("确认候选", label("空格")),
                    line("保留拼音", label("Enter")),
                    line("展开候选", label(key_name(self.keys["expand"]))),
                    line("取消组词", label("Esc")),
                    line("诊断", btn("打开", diagnostics_page)),
                ),
                cls="dialog07",
            )
        )
        win.present()

    def show(self, i):
        old = self.page
        adjustment = self.contents.get_vadjustment()
        offset = adjustment.get_value() if old == i else 0
        self.page = i
        self.epoch += 1
        self.opts, self.keys = lib.settings(), lib.keymap()
        for j, b in enumerate(self.nav):
            (b.add_css_class if (0 if i in (5, 6) else i) == j else b.remove_css_class)(
                "current"
            )
        title, _, build = self.pages[i]
        self.body = col(gap=16, cls="settings")
        self.body.set_valign(Gtk.Align.START)
        header = box(wide(label(title, "big")))
        if i >= 5:
            header.prepend(
                btn("go-previous-symbolic", lambda: self.show(0), "flatbtn", True)
            )
        if i in (0, 1, 3):
            action = {0: self.reset_home, 1: self.reset_keys, 3: self.reset_style}[i]
            header.append(
                btn(
                    box(
                        symbol("reset", 15),
                        label("恢复默认"),
                        gap=5,
                    ),
                    action,
                    "flatbtn",
                )
            )
        titlebar = Gtk.WindowHandle(child=header, focusable=True)
        self.add(titlebar)
        build()
        self.contents.set_child(self.body)
        adjustment.set_value(offset)
        if old != i:
            self.window.set_focus(titlebar)

    def confirm(self, title, action):
        win = self.dialog("InkFlow")

        def accept():
            win.destroy()
            try:
                action()
                self.show(self.page)
            except (ValueError, OSError) as err:
                self.message(str(err), True)

        win.set_child(
            col(
                label(title),
                box(
                    wide(box()),
                    btn("取消", win.destroy),
                    btn("恢复默认", accept, "primary"),
                ),
                gap=25,
                cls="block",
            )
        )
        win.present()

    def reset_home(self):
        def reset():
            settings = lib.settings()
            for k in ["scheme", "remember", "correct", "mixed"]:
                settings[k] = lib.DEFAULTS[k]
            if not self.set_key("switch", lib.default_keys()["switch"]):
                return
            lib.save_settings(settings)

        self.confirm("恢复输入习惯和中英文切换键？", reset)

    def reset_style(self):
        def reset():
            night.select_variant("ink", 17, True)
            self.setting("count", "5")
            self.setting("renderer", lib.DEFAULTS["renderer"])

        self.confirm("恢复候选窗样式、候选数和渲染方式？", reset)

    def add(self, *items):
        for item in items:
            item.set_margin_start(40)
            item.set_margin_end(40)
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
            self.show(self.page)
            return
        self.opts = data
        if k == "renderer" and lib.installed():
            background(diagnostics.reload_display, lambda *_: None)
        if k in (
            "personal",
            "learning",
            "neural",
            "mixed",
            "remember",
            "count",
            "scheme",
            "smart",
            "correct",
            "inline",
        ):
            self.show(self.page)

    def switch(self, k, title, enabled=True):
        control = Gtk.Switch(active=self.opts[k] == "1", sensitive=enabled)
        control.connect(
            "notify::active",
            lambda sw, *_: self.setting(k, "1" if sw.get_active() else "0"),
        )
        return line(title, control)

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
        scheme = dropdown(
            ["全拼", "小鹤双拼", "自然码", "微软双拼", "手道双拼", "智能 ABC"],
            lib.SCHEMES.index(self.opts["scheme"]),
            lambda i: self.setting("scheme", lib.SCHEMES[i]),
        )
        remember = Gtk.Switch(
            active=self.opts["remember"] == "1", valign=Gtk.Align.CENTER
        )
        remember.connect(
            "notify::active",
            lambda sw, *_: self.setting("remember", str(int(sw.get_active()))),
        )
        self.add(
            card(
                line("拼音方案", scheme),
                line("中英文切换", change),
                line(
                    "记住每个应用的输入语言",
                    box(
                        btn("管理应用  ›", lambda: self.show(5), "flatbtn"),
                        remember,
                        gap=14,
                    ),
                ),
                self.switch(
                    "correct", "智能纠错", enabled=self.opts["scheme"] == "quanpin"
                ),
                self.switch("mixed", "中英文混输"),
                line(
                    "更多输入设置",
                    btn("go-next-symbolic", lambda: self.show(6), "flatbtn", True),
                ),
            )
        )

    def advanced(self):
        states = ["raw", "finish", "cancel"]
        self.add(
            card(
                line(
                    "切换时的拼音",
                    dropdown(
                        ["提交原始拼音", "提交当前候选", "放弃这次输入"],
                        states.index(self.keys["pending"]),
                        lambda i: self.set_key("pending", states[i]),
                    ),
                ),
                self.switch(
                    "versions", "英文后接数字", enabled=self.opts["mixed"] == "1"
                ),
                self.switch("numbers", "数字后保留半角符号"),
                self.switch("paths", "保留文件路径"),
                self.switch("suffix", "在光标处改词"),
            ),
            label("标点", "h"),
            card(
                self.switch("chinese", "中文标点"),
                self.switch("paired", "自动配对"),
                self.switch("corner", "直角引号"),
                self.switch("hollow", "空心方括号"),
            ),
            label("纠错与模糊音", "h"),
            card(
                self.switch(
                    "transpose", "字母错序", enabled=self.opts["correct"] == "1"
                ),
                self.switch(
                    "neighbor", "相邻按键误触", enabled=self.opts["correct"] == "1"
                ),
                self.switch("fuzzy", "平翘舌  z / zh、c / ch、s / sh"),
                self.switch("nasal", "前后鼻音  an / ang、en / eng"),
                self.switch("nl", "鼻边音  n / l"),
            ),
            label("候选与组句", "h"),
            card(
                self.switch("split", "按音节显示拼音"),
                self.switch(
                    "clock_phrases", "优先识别时间", enabled=self.opts["inline"] == "1"
                ),
                line(
                    "首页英文候选上限",
                    dropdown(
                        ["1 个", "2 个", "3 个"],
                        int(self.opts["english_rows"]) - 1,
                        lambda i: self.setting("english_rows", str(i + 1)),
                    ),
                ),
                self.switch("inline", "简拼与快捷短语混排"),
                self.switch("symbols", "拼音输入符号"),
                self.switch("neural", "本地智能组句"),
                self.switch("predict", "上屏后联想"),
            ),
        )

    def privacy(self):
        enabled = self.opts["learning"] == "1"
        self.add(
            card(
                line(
                    "临时无痕快捷键",
                    btn(
                        key_name(self.keys["private"]), lambda: self.capture("private")
                    ),
                ),
                self.switch("personal", "使用个人词库"),
                self.switch(
                    "learning", "本地词频学习", enabled=self.opts["personal"] == "1"
                ),
                line("调频所需选择次数", self.threshold()),
                self.switch(
                    "learn_shortcuts",
                    "学习短语位置",
                    enabled=enabled and self.opts["inline"] == "1",
                ),
                self.switch("context", "学习词语搭配", enabled=enabled),
                self.switch(
                    "surrounding",
                    "参考光标前的文字",
                    enabled=self.opts["neural"] == "1",
                ),
            ),
            label("数据管理", "h"),
            card(
                line(
                    "设置与快捷键",
                    box(
                        btn("导入", lambda: self.profile(False)),
                        btn("导出", lambda: self.profile(True)),
                    ),
                ),
                line("应用语言记忆", btn("管理应用", lambda: self.show(5))),
                line("输入设置与快捷键", btn("恢复默认", self.reset_input)),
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
        for title, group in [
            (
                "输入模式",
                ["switch", "punct", "traditional", "width", "quick", "private"],
            ),
            (
                "候选与翻页",
                [
                    "prev",
                    "next",
                    "second",
                    "third",
                    "first",
                    "last",
                    "pin",
                    "fix",
                    "unfix",
                    "remove",
                ],
            ),
            ("日常工具", ["calc", "date", "unicode", "symbol", "chaizi", "emoji"]),
            (
                "编辑与外观",
                [
                    "expand",
                    "reading",
                    "syllable_left",
                    "syllable_right",
                    "edit",
                    "edit_right",
                    "theme",
                ],
            ),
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

        win.set_child(
            col(
                label("恢复全部快捷键和中英文切换设置？"),
                box(btn("取消", win.destroy), btn("恢复默认", reset, "primary")),
                cls="dialog07",
            )
        )
        win.present()

    def threshold(self):
        options = ["1", "2", "3", "5", "10"]
        d = dropdown(
            [n + " 次" for n in options],
            options.index(self.opts["learn_after"]),
            lambda i: self.setting("learn_after", options[i]),
        )
        d.set_sensitive(self.opts["learning"] == "1")
        return d

    def applications(self):
        policies = {
            "zh": "默认中文",
            "en": "默认英文",
            "remember": "记住上次",
            "default": "全局语言",
        }

        def encode(mode, native):
            return (
                ("native" if mode == "default" else mode + "-native")
                if native
                else mode
            )

        def controls(name, policy):
            lang = "default" if policy == "native" else policy.removesuffix("-native")
            native = policy.endswith("native")
            return box(
                dropdown(
                    list(policies.values()),
                    list(policies).index(lang),
                    lambda i: change(name, encode(list(policies)[i], native)),
                ),
                dropdown(
                    ["跟随渲染设置", "原生候选"],
                    int(native),
                    lambda i: change(name, encode(lang, i)),
                ),
                btn("移除", lambda: change(name, None), "flatbtn"),
            )

        rules = lib.rules()
        saved = lib.remembered()

        def change(name, mode):
            updated = lib.rules()
            if mode is None:
                updated.pop(name, None)
            else:
                updated[name] = mode
            try:
                lib.save_rules(updated)
            except OSError as exc:
                self.message(str(exc), True)
                return
            self.show(self.page)

        def new_rule():
            win = self.dialog("添加应用规则")
            name = Gtk.Entry(placeholder_text="应用标识，例如 code 或 firefox")
            choices = dropdown(list(policies.values()), 3, lambda i: None)
            panel = dropdown(["跟随渲染设置", "原生候选"], 0, lambda i: None)
            notice = label("", "minor", wrap=True)

            def accept():
                value = name.get_text().strip().lower()
                if not lib.APP_ID.fullmatch(value):
                    notice.set_text(
                        "请填写应用名，可使用英文、数字、句点、连字符和下划线。"
                    )
                    return
                if value in rules:
                    notice.set_text("应用已在列表中，请直接修改已有规则。")
                    return
                win.destroy()
                change(
                    value,
                    encode(
                        list(policies)[choices.get_selected()], panel.get_selected()
                    ),
                )

            win.set_child(
                col(
                    label("应用标识", "h"),
                    name,
                    notice,
                    line("获得焦点时", choices),
                    line("候选窗口", panel),
                    box(
                        wide(box()),
                        btn("取消", win.destroy),
                        btn("添加规则", accept, "primary"),
                    ),
                    cls="dialog07",
                    gap=14,
                )
            )
            win.present()

        def clear():
            win = self.dialog("清除语言记忆")

            def yes():
                lib.put(lib.HOME / "modes.conf", "")
                lib.publish_applications(lib.settings(), True)
                win.destroy()
                self.show(self.page)

            win.set_child(
                col(
                    label(
                        "清除各应用上次使用的语言？保留手动规则和个人词库。", wrap=True
                    ),
                    box(
                        wide(box()),
                        btn("取消", win.destroy),
                        btn("清除", yes, "primary"),
                    ),
                    gap=16,
                    cls="dialog07",
                )
            )
            win.present()

        self.add(
            card(
                line(
                    "默认输入模式",
                    dropdown(
                        ["中文", "英文"],
                        int(self.opts["english"]),
                        lambda i: self.setting("english", str(i)),
                    ),
                ),
                self.switch(
                    "smart",
                    "自动识别输入场景",
                ),
                self.switch(
                    "remember",
                    "按应用记忆中英文",
                ),
            ),
            line(
                "应用规则",
                btn("添加规则", new_rule, "primary"),
            ),
        )
        if rules:
            self.add(
                card(
                    *(
                        line(
                            name,
                            controls(name, mode),
                        )
                        for name, mode in sorted(rules.items())
                    )
                )
            )
        if saved:
            self.add(line("语言记忆", btn("清除记忆", clear, "flatbtn")))
            for name, mode in sorted(saved.items()):
                self.add(line(name, label("中文" if mode == "zh" else "英文", "badge")))

    def health(self):
        epoch = self.epoch
        status = label("正在连接…", "green")
        counts = label("本次 Fcitx5 会话", "minor")
        memory = label("—")
        keys, frames = label("—", "h"), label("—", "h")
        key_title, frame_title = label("水杉按键处理"), label("候选画面确认")
        model = label("—", "minor")
        reload_button = btn("重启候选窗", lambda: run(True))
        refresh = btn("刷新", lambda: run(False), "primary")

        def done(data, error):
            if epoch != self.epoch:
                return
            refresh.set_sensitive(True)
            reload_button.set_sensitive(
                bool(
                    data and data.get("renderer") != "native" and not data["recovering"]
                )
            )
            if error:
                status.set_text("未连接")
                model.set_text("请切换到 InkFlow 后刷新")
                self.message(error, True)
                for field in (memory, keys, frames, counts):
                    field.set_text("—")
                key_title.set_text("水杉按键处理")
                frame_title.set_text("候选画面确认")
                return
            status.set_text(diagnostics.state(data))
            profile = (
                "临时无痕"
                if data["private"]
                else "个人词库已加载"
                if data["personal"]
                else "个人词库未加载"
            )
            model.set_text(f"Fcitx5 在线   ·   {profile}")
            memory.set_text(
                f"Fcitx5  {data['fcitx_memory']}      Rune  {data['panel_memory']}"
            )
            for title, value, name, kind in (
                (key_title, keys, "水杉按键处理", "keys"),
                (frame_title, frames, "候选画面确认", "frames"),
            ):
                title.set_text(f"{name}    ·    {data[kind]['n']} 次")
                value.set_text(diagnostics.timing(data[kind]))
            counts.set_text(
                f"合并 {data['skipped']}    回退 {data['fallback']}    渲染故障 {data['failures']}    重启 {data['retries']}    引擎告警 {data['errors']}"
            )

        def restarted(_, error):
            if epoch != self.epoch:
                return
            if error:
                self.message(error, True)

            def refresh_later():
                if epoch == self.epoch:
                    run(False)
                return False

            GLib.timeout_add(1200, refresh_later)

        def run(reload):
            reload_button.set_sensitive(False)
            refresh.set_sensitive(False)
            if reload:
                background(diagnostics.restart, restarted)
            else:
                background(diagnostics.snapshot, done)

        self.add(
            card(
                box(wide(col(status, model, gap=4)), reload_button, refresh),
                box(wide(label("进程内存  ·  PSS")), memory),
            ),
            card(
                box(
                    wide(label("输入延迟", "h")),
                    label("中位数  /  P95  /  最大值", "minor"),
                ),
                box(wide(key_title), keys),
                box(wide(frame_title), frames),
            ),
            card(
                box(wide(label("本次会话")), counts),
                line(
                    "恢复输入设置与快捷键",
                    btn("恢复默认…", self.reset_input),
                ),
            ),
        )
        run(False)

    def reset_input(self):
        win = self.dialog("恢复默认输入设置")

        def reset():
            try:
                lib.save_settings(lib.DEFAULTS.copy())
                lib.save_keys(lib.default_keys())
            except OSError:
                self.message("部分设置未保存，请检查配置目录写入权限", True)
                return
            win.destroy()
            self.show(self.page)

        win.set_child(
            col(
                label("恢复输入、学习选项和所有快捷键？", "h"),
                label(
                    "将启用个人词库，关闭自动学习。保留已有词条、应用规则和主题。",
                    wrap=True,
                ),
                box(btn("取消", win.destroy), btn("恢复默认", reset, "primary")),
                cls="dialog07",
            )
        )
        win.present()

    def profile(self, export):
        picker = Gtk.FileDialog(title="导出设置" if export else "导入设置")

        def selected(d, res):
            try:
                file = d.save_finish(res) if export else d.open_finish(res)
                if not file.get_path():
                    raise ValueError("请选择本地文件。")
                path = Path(file.get_path())
                if export:
                    lib.put(path, lib.dump(lib.profile_data()))
                    return
                data = lib.read_profile(path)
            except GLib.Error:
                return
            except (OSError, ValueError, RecursionError) as e:
                self.message(str(e), True)
                return
            win = self.dialog("导入设置")
            details = label(
                f"替换输入选项、快捷键和 {len(data['applications'])} 条应用规则。\n"
                + (
                    "将开启本地学习。"
                    if data["settings"]["learning"] == "1"
                    else "本地学习将关闭。"
                )
                + (
                    "将允许在本地读取光标前正文。"
                    if data["settings"]["surrounding"] == "1"
                    else "不读取光标前正文。"
                )
                + "旧配置备份到 inkflow-studio/backups 目录。",
                wrap=True,
            )

            def apply():
                try:
                    lib.restore_profile(data)
                except OSError as exc:
                    details.set_text(str(exc))
                    return
                win.destroy()
                self.show(self.page)
                if lib.installed():
                    background(diagnostics.reload_display, lambda *_: None)

            win.set_child(
                col(
                    details,
                    box(
                        wide(box()),
                        btn("取消", win.destroy),
                        btn("备份并导入", apply, "primary"),
                    ),
                    gap=14,
                    cls="dialog07",
                )
            )
            win.present()

        if export:
            picker.set_initial_name("InkFlow-设置.json")
            picker.save(self.window, None, selected)
        else:
            picker.open(self.window, None, selected)

    def appearance(self):
        files = night.active_files()
        m = lib.conf(files)
        style = "ink" if lib.current() == "nocturne" else m.get("nightStyle")
        size = int(m.get("fontSize", 17)) if style else 17
        numbers = m.get("showNumbers", True)

        def select(mode, px, nums):
            try:
                night.select_variant(mode, px, nums)
                self.show(3)
            except (ValueError, OSError) as exc:
                self.message(str(exc), True)

        current = lib.current()
        variants = list(night.STYLES)
        custom = lib.load(night.CHOICE)
        themes = [k for k in lib.items() if k not in ("nocturne", custom)]
        names = list(night.STYLES.values()) + [
            lib.title(lib.original(k)) for k in themes
        ]
        if style in variants:
            selected = variants.index(style)
        elif current in themes:
            selected = len(variants) + themes.index(current)
        else:
            selected = len(names)
            names.append(lib.title(files))
            themes.append(current)

        def change(i):
            if i < len(variants):
                select(variants[i], size, numbers)
                return
            key = themes[i - len(variants)]
            try:
                if lib.installed():
                    lib.theme.select(key)
                lib.put(lib.HOME / "selection.json", lib.dump(key))
            except (OSError, ValueError) as exc:
                self.message(str(exc), True)
            self.show(3)

        count = int(self.opts["count"])

        def adjust(n, lo, hi, action):
            minus = btn("−", lambda: action(n - 1))
            plus = btn("+", lambda: action(n + 1))
            minus.set_sensitive(n > lo)
            plus.set_sensitive(n < hi)
            return box(minus, label(str(n)), plus, gap=14)

        counter = adjust(count, 3, 9, lambda n: self.setting("count", str(n)))
        nums = Gtk.Switch(active=numbers)
        nums.connect(
            "notify::active", lambda sw, *_: select(style, size, sw.get_active())
        )
        controls = [
            line("候选样式", dropdown(names, selected, change)),
            line("每页候选数", counter),
        ]
        if style:
            controls.extend(
                [
                    line(
                        "文字大小",
                        adjust(size, 14, 22, lambda n: select(style, n, numbers)),
                    ),
                    line("显示序号", nums),
                ]
            )
        controls.append(
            line(
                "渲染方式",
                dropdown(
                    ["系统候选", "Rune 静态", "Rune 动画"],
                    lib.RENDERERS.index(self.opts["renderer"]),
                    lambda i: self.setting("renderer", lib.RENDERERS[i]),
                ),
            )
        )
        controls.append(line("自定义主题", btn("AI 设计", self.ai_dialog)))
        self.add(card(*controls))

    def ai_dialog(self):
        import designer

        win = self.dialog("AI 设计", 500, 530)
        win.set_child(designer.panel(self, win))
        win.present()

    def learned_words(self):
        win = self.dialog("已学习词频")
        win.set_default_size(610, 520)
        query = Gtk.SearchEntry(placeholder_text="按拼音或词语查找")
        results = col(gap=10)
        feedback = label("正在读取…", "minor", wrap=True)
        items = []

        def render(start=0):
            while results.get_first_child():
                results.remove(results.get_first_child())
            term = query.get_text().casefold().replace("'", "").replace(" ", "")
            rows = [
                r
                for r in items
                if term in (r["key"] + r["value"]).replace("'", "").replace(" ", "")
            ]
            feedback.set_text(f"{len(rows)} 条")
            if not rows:
                results.append(
                    label(
                        "暂无记录",
                        "minor",
                        wrap=True,
                    )
                )
            for row in rows[start : start + 20]:
                results.append(
                    line(
                        row["value"],
                        box(
                            label(str(row["weight"]), "minor"),
                            btn("调整", lambda r=row: edit(r)),
                            btn("移除", lambda r=row: edit(r, True), "flatbtn"),
                        ),
                    )
                )
            pages = box()
            if start:
                pages.append(btn("上一页", lambda: render(start - 20)))
            if len(rows) > start + 20:
                pages.append(btn("下一页", lambda: render(start + 20)))
            results.append(pages)
            view.get_vadjustment().set_value(0)

        def reload():
            def loaded(rows, err):
                if err:
                    feedback.set_text(err)
                    return
                items[:] = sorted(rows, key=lambda r: -r["weight"])
                render()

            background(lambda: dictionary(action="learned"), loaded)

        def edit(row, remove=False):
            dialog = Gtk.Window(
                title="移除候选" if remove else "调整排序权重",
                modal=True,
                transient_for=win,
            )
            dialog.set_default_size(400, -1)
            value = Gtk.SpinButton.new_with_range(1, 100_000_000, 100)
            value.set_value(row["weight"])
            tip = label(
                "从本机候选中移除此词，会保留移除记录。请确认后操作。"
                if remove
                else "数值越大越靠前。其他候选的权重也会影响排序。",
                "minor",
                wrap=True,
            )

            def apply():
                weight = value.get_value_as_int()
                dialog.set_sensitive(False)

                def done(_, err):
                    if err:
                        tip.set_text(err)
                        dialog.set_sensitive(True)
                        return
                    dialog.destroy()
                    self.changed_words()
                    reload()

                background(
                    lambda: dictionary(
                        action="adjust", old=row, remove=remove, weight=weight
                    ),
                    done,
                )

            layout = col(label(row["value"], "h"), tip, cls="dialog07", gap=14)
            if not remove:
                layout.append(value)
            layout.append(
                box(
                    wide(box()),
                    btn("取消", dialog.destroy),
                    btn(
                        "确认移除" if remove else "保存",
                        apply,
                        "danger" if remove else "primary",
                    ),
                )
            )
            dialog.set_child(layout)
            dialog.present()

        query.connect("search-changed", lambda *_: render())
        view = tall(scroll(results))
        win.set_child(
            col(
                query,
                feedback,
                view,
                box(btn("刷新", reload), wide(box()), btn("关闭", win.destroy)),
                gap=12,
                cls="dialog07",
            )
        )
        win.present()
        reload()

    def words(self):
        if self.opts["personal"] != "1":
            self.add(
                line(
                    "个人词库已停用",
                    btn("去启用", lambda: self.show(4)),
                )
            )
        self.word_rows = []
        self.filtered = []
        self.search = wide(Gtk.SearchEntry(placeholder_text="搜索读音、单词或内容"))
        self.search.connect("search-changed", lambda *_: self.display_words())
        self.listbox = col(gap=10)
        self.word_count = label("正在读取个人词库…", "minor")
        self.add(
            card(
                line(
                    "已学习词频",
                    btn("查看与调整", self.learned_words),
                ),
                line(
                    "简拼与英文写法",
                    btn("编辑词表", self.edit_vocabulary),
                ),
                line(
                    "专业词库",
                    btn("选择词库", self.packs),
                ),
            ),
            box(self.search, btn("添加词条", self.edit_word, "primary")),
            box(
                wide(self.word_count),
                btn("清理结果", self.cleanup),
                btn("导入", lambda: self.exchange(False)),
                btn("备份词条", lambda: self.exchange(True)),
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
        self.filtered = rows
        self.word_count.set_text(f"{len(rows)} 条")
        if not rows:
            self.listbox.append(label("没有匹配的词条" if q else "暂无词条", "minor"))
        for row in rows[offset : offset + 30]:
            title = label(row["value"], "h", clip=True)
            title.set_tooltip_text(row["value"])
            self.listbox.append(
                box(
                    label(KINDS.get(row["kind"], row["kind"]), "badge"),
                    wide(box(title, label(row["key"], "minor", clip=True), gap=12)),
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
        name = Gtk.Entry(text=old["key"] if old else "")
        value = Gtk.Entry(text=old["value"] if old else "")

        def change(i):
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
                self.changed_words()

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

    def changed_words(self):
        # Explicit dictionary maintenance invalidates outstanding session caches at the next composition.
        lib.save_settings(lib.settings())
        if self.page == 2:
            self.show(2)

    def edit_vocabulary(self):
        win = self.dialog("简拼与英文写法")
        view = Gtk.TextView(monospace=True, left_margin=12, top_margin=10)
        buf = view.get_buffer()
        buf.set_text(lib.vocabulary())
        pane = Gtk.ScrolledWindow(min_content_height=315, child=view)
        info = label(
            "",
            "minor",
            wrap=True,
        )

        def save():
            try:
                text = lexicon.vocabulary(buf.get_text(*buf.get_bounds(), True))
                lib.put(lib.HOME / "vocabulary.txt", text)
                lib.save_settings(lib.settings())
            except (ValueError, OSError) as exc:
                info.set_text(str(exc))
                return
            win.destroy()

        win.set_child(
            col(
                info,
                pane,
                box(
                    btn("填入默认词表", lambda: buf.set_text(lib.vocabulary(True))),
                    wide(box()),
                    btn("取消", win.destroy),
                    btn("保存", save, "primary"),
                ),
                cls="dialog07",
            )
        )
        win.present()

    def packs(self):
        win = self.dialog("专业词库")

        def choose(name):
            win.destroy()
            self.import_file(lexicon.ROOT / "dictionaries" / (name + ".tsv"))

        win.set_child(
            col(
                card(
                    *(
                        line(title, btn("查看并导入", lambda n=name: choose(n)))
                        for title, name in lexicon.PACKS.items()
                    )
                ),
                cls="dialog07",
            )
        )
        win.present()

    def import_file(self, path):
        try:
            rows, skipped = lexicon.load_words(path, self.word_rows)
        except (OSError, ValueError, RecursionError) as exc:
            self.message(f"无法读取词表。{exc}", True)
            return
        if not rows:
            self.message(
                "没有新词条。支持 InkFlow JSON、制表符分隔的词表及 Rime 明码词表。"
            )
            return
        self.batch(rows, False, skipped)

    def cleanup(self):
        if not self.filtered:
            self.message("没有可清理的词条", True)
            return
        self.batch(list(self.filtered), True)

    def batch(self, rows, remove, skipped=0):
        win = self.dialog("清理个人词条" if remove else "导入个人词条")
        preview = "、".join(r["value"][:20] for r in rows[:6])
        summary = (
            f"将删除当前筛选的 {len(rows)} 条个人词条。清理前自动备份这些词条，保留自动学习记录。"
            if remove
            else f"准备合并 {len(rows)} 条。已跳过重复或格式不符的 {skipped} 条。最终以水杉校验为准。"
        )
        backup = lib.HOME / "backups" / f"words-{time.time_ns()}.json"

        def begin():
            win.destroy()

            def job():
                if remove:
                    lib.put(backup, lib.dump(rows))
                total = 0
                for i in range(0, len(rows), 500):
                    total += dictionary(
                        action="prune" if remove else "import", rows=rows[i : i + 500]
                    )
                return total

            def done(n, error):
                self.changed_words()
                if error:
                    self.message(str(error), True)

            background(job, done)

        win.set_child(
            col(
                label(summary, wrap=True),
                label(preview, "minor", wrap=True),
                label(
                    f"备份位置  {backup}" if remove else "保留已有词条。",
                    "minor",
                    wrap=True,
                ),
                box(
                    wide(box()),
                    btn("取消", win.destroy),
                    btn("确认清理" if remove else "开始导入", begin, "primary"),
                ),
                cls="dialog07",
            )
        )
        win.present()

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
                    write, lambda _, err: self.message(err, True) if err else None
                )
                return
            self.import_file(path)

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
