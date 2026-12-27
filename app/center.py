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
from studio import background, dropdown, install_dialog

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
          .sidebar07 {background:white; padding:18px 15px 12px; border-right:1px solid #dfebe5;}
          .sidebar07 button {padding:4px 10px; min-height:28px;}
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
        self.install_button = btn(lib.install_label(), self.trial)
        bar.pack_end(self.install_button)
        self.window.set_titlebar(bar)
        logo = Gtk.Image.new_from_file(str(lib.ASSETS / "inkflow.svg"))
        logo.set_pixel_size(38)
        side = col(
            box(
                logo,
                col(
                    label("InkFlow", "brand"),
                    label("拼音输入法   0.12", "minor"),
                    gap=1,
                ),
                gap=12,
            ),
            gap=5,
            cls="sidebar07",
        )
        side.set_size_request(206, -1)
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
            ("应用偏好", "preferences-system-symbolic", self.applications),
            ("外观与主题", "applications-graphics-symbolic", self.appearance),
            ("运行状态", "utilities-system-monitor-symbolic", self.health),
            ("入门与备份", "help-about-symbolic", self.setup),
        ]
        find = Gtk.SearchEntry(placeholder_text="搜索设置")
        find.set_max_width_chars(13)
        find.set_width_chars(10)
        side.append(find)
        self.nav = []
        for i, (title, icon, _) in enumerate(self.pages):
            button = btn(
                box(Gtk.Image.new_from_icon_name(icon), wide(label(title)), gap=12),
                lambda j=i: self.show(j),
                "item",
            )
            side.append(button)
            self.nav.append(button)
        self.empty_search = label("没有匹配的设置", "minor")
        self.empty_search.set_visible(False)
        side.append(self.empty_search)
        find.connect("search-changed", self.find_settings)
        find.connect("activate", self.go_result)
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
        self.install_status = label("", "minor")
        side.append(self.install_status)
        self.install_state()
        self.contents = wide(scroll(box()))
        navigation = scroll(side)
        navigation.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        navigation.set_propagate_natural_width(True)
        navigation.set_hexpand(False)
        self.window.set_child(box(navigation, self.contents, gap=0))
        self.timer = 0
        self.page = 0
        self.epoch = 0
        self.show(0 if lib.installed() else 7)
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

    def install_state(self):
        self.install_button.set_label(lib.install_label())
        self.install_status.set_text(
            "已安装  ·  Fcitx5"
            if lib.installed()
            else "可升级至 0.12"
            if lib.installed_version() in ("InkFlow 0.10", "InkFlow 0.11")
            else "本地预览  ·  尚未安装"
        )

    def trial(self):
        if not lib.installed():
            install_dialog(self.window, self.install_state)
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
        if k == "renderer" and lib.installed():
            background(diagnostics.reload_display, lambda *_: None)
        self.message(
            "已保存，下次组词生效" if lib.installed() else "已保存，安装时应用"
        )
        if k in (
            "personal",
            "learning",
            "neural",
            "mixed",
            "remember",
            "smart",
            "correct",
            "inline",
        ):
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
                    "versions",
                    "英文后接数字",
                    "英文词排第一时，数字接在原文后，如 python3。",
                    self.opts["mixed"] == "1",
                ),
                self.switch(
                    "numbers",
                    "保留数字后的半角符号",
                    "适用于 192.168.1.1、2026-12-27 和 3.14。",
                ),
                self.switch(
                    "paths",
                    "保留文件路径",
                    "以 / 或 ~/ 开头时原样输入，到空格或移动光标为止。",
                ),
                self.switch(
                    "suffix",
                    "在光标处改词",
                    "左右键移到拼音中间，保留前半句并重选后面的词。",
                ),
            ),
            label("中文标点", "h"),
            card(
                self.switch(
                    "paired",
                    "自动配对",
                    "自动补齐引号、括号和书名号。遇到预览的右符号，按 →、Tab 或对应符号键确认。",
                ),
                self.switch(
                    "corner", "使用直角引号", "输入「」和『』，关闭时使用弯引号。"
                ),
                self.switch("hollow", "使用空心方括号", "输入〖〗，关闭时使用【】。"),
            ),
            label("纠错", "h"),
            card(
                self.switch(
                    "correct",
                    "全拼纠错",
                    "回车保留原文。任一纠错方式开启时，水杉也检查漏键和多键。",
                ),
                self.switch(
                    "transpose",
                    "字母错序",
                    "例如 nihoa → 你好。",
                    self.opts["correct"] == "1",
                ),
                self.switch(
                    "neighbor", "相邻按键误触", enabled=self.opts["correct"] == "1"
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
                            {
                                "expand": "当前组词临时显示至多 9 个候选，再按一次收起。",
                                "reading": "查看候选原文、读音和可用的离线释义，结束组词自动收起。",
                                "calc": "输入 2*(3+4) 或 123，按 ↓ 选金额大写",
                                "date": "输入 rq、sj 或 mingtian",
                                "unicode": "输入 4e2d 得到「中」",
                                "symbol": "输入 alpha 或 jt",
                                "chaizi": "输入 renmu 得到「休」",
                                "emoji": "先打拼音选中一个词，再查表情。Esc 返回",
                            }.get(k, ""),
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

    def threshold(self):
        options = ["1", "2", "3", "5", "10"]
        d = dropdown(
            [n + " 次" for n in options],
            options.index(self.opts["learn_after"]),
            lambda i: self.setting("learn_after", options[i]),
        )
        d.set_sensitive(self.opts["learning"] == "1")
        return d

    def candidates(self):
        count = dropdown(
            [f"{n} 个" for n in range(3, 10)],
            int(self.opts["count"]) - 3,
            lambda i: self.setting("count", str(i + 3)),
        )
        self.add(
            card(
                line(
                    "每页候选数",
                    count,
                    "可用“展开或收起候选”临时显示至多 9 项，固定位置限前五位。",
                ),
                self.switch(
                    "split",
                    "按音节显示拼音",
                    "例如 ni'hao。移动到中间改拼音时显示原始字母。",
                ),
                self.switch(
                    "clock_phrases",
                    "优先识别时间",
                    "全拼混排中，明天九点、下午三点等带时间前缀的表达优先。",
                    self.opts["inline"] == "1",
                ),
                line(
                    "首页英文候选上限",
                    dropdown(
                        ["1 个", "2 个", "3 个"],
                        int(self.opts["english_rows"]) - 1,
                        lambda i: self.setting("english_rows", str(i + 1)),
                    ),
                ),
                self.switch(
                    "inline",
                    "简拼与快捷短语混排",
                    "在普通候选中显示匹配的短语。关闭后仍可用快捷键输入。",
                ),
                self.switch("symbols", "拼音输入符号", "按水杉内置符号名匹配。"),
                self.switch(
                    "personal",
                    "使用个人词库",
                    "关闭后仅使用基础词库，同时暂停学习与候选管理。",
                ),
                self.switch(
                    "learning",
                    "本地词频学习",
                    "按选择次数逐步调高词频，关闭后停止新增学习。",
                    self.opts["personal"] == "1",
                ),
                line(
                    "调频所需选择次数", self.threshold(), "次数越少，候选排序变化越快。"
                ),
                self.switch(
                    "learn_shortcuts",
                    "学习短语位置",
                    "根据选择习惯调节快捷短语组在候选中的位置。",
                    self.opts["learning"] == "1" and self.opts["inline"] == "1",
                ),
                self.switch(
                    "context",
                    "学习词语搭配",
                    "根据最近选中的词调整候选。",
                    self.opts["learning"] == "1",
                ),
            ),
            label("整句与联想", "h"),
            card(
                self.switch(
                    "neural",
                    "本地智能组句",
                    "用水杉离线模型比较整句读法，保留精确词条和固定位置。",
                ),
                self.switch(
                    "surrounding",
                    "使用光标前的正文",
                    "仅在普通文本框中读取当前行光标前最多 64 个字符。只用于本地排序，不保存或上传。",
                    self.opts["neural"] == "1",
                ),
                self.switch(
                    "predict",
                    "上屏后联想",
                    "显示水杉提供的后续词，点击插入。数字和空格仍直接输入。",
                ),
            ),
            label("隐私", "h"),
            card(
                line(
                    "临时无痕模式",
                    btn("修改快捷键", lambda: self.show(1)),
                    f"用 {key_name(self.keys['private'])} 切换。暂停个人词库、学习、正文读取与应用记忆写入。再次按键或重启输入法后退出。",
                )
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
            self.message("应用偏好已保存")

        def new_rule():
            win = self.dialog("添加应用规则")
            name = Gtk.Entry(placeholder_text="应用标识，例如 code 或 firefox")
            choices = dropdown(list(policies.values()), 3, lambda i: None)
            panel = dropdown(["跟随渲染设置", "原生候选"], 0, lambda i: None)
            notice = label(
                "用 Fcitx5 上报的应用标识。可从下方记忆列表查看。", "minor", wrap=True
            )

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
                self.message("已清除语言记忆")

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
                    "网址、邮箱、数字和终端优先英文。密码与敏感字段始终跳过。",
                ),
                self.switch(
                    "remember",
                    "按应用记忆中英文",
                    "只记录手动切换过的应用标识与语言。特殊输入框不改变记忆。",
                ),
            ),
            line(
                "应用规则",
                btn("添加规则", new_rule, "primary"),
                "规则在获得焦点时生效。候选窗错位的应用可单独使用 Fcitx5 原生候选。",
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
        else:
            self.add(
                card(
                    label("未指定单独规则", "h"),
                    label(
                        "例如让编辑器记住上次的语言，让聊天软件默认用中文。", "minor"
                    ),
                )
            )
        if saved:
            self.add(line("语言记忆", btn("清除记忆", clear, "flatbtn")))
            for name, mode in sorted(saved.items()):
                self.add(line(name, label("中文" if mode == "zh" else "英文", "badge")))
        self.add(
            label(
                "应用提供的字段信息可能不完整，未识别时按应用规则或默认模式处理。",
                "minor",
                wrap=True,
            )
        )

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
            self.message(error or "已请求重启候选窗，输入可以继续", bool(error))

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
                    "保留个人词库、应用规则和主题。",
                ),
            ),
            label(
                "仅在本机统计最近 128 次耗时，不记录输入内容。画面确认以 GNOME 扩展回执为准。",
                "minor",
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
            self.message("已恢复默认输入设置与快捷键")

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

    def find_settings(self, entry):
        # Keywords include the actions hidden below the fold and in dialogs.
        query = entry.get_text().strip().casefold()
        terms = [
            "拼音 全拼 双拼 小鹤 纠错 模糊音 混输 英文 标点 切换 shift 数字 路径",
            "键盘 组合键 热键 " + " ".join(TITLES.values()),
            "词表 词频 导入 导出 简拼 词语 备份 学习 专业",
            "排序 调频 上下文 整句 识别 时间 读音 音节 记忆 无痕 隐私 预测 联想 混排",
            "应用 规则 中英文 记忆 原生候选 邮箱 终端",
            "皮肤 样式 动画 渲染 轻量 rune gpu cpu 主题",
            "性能 延迟 内存 诊断 重启 恢复 默认",
            "环境 初次 使用 配置 设置 导出 导入 备份 恢复 升级 安装",
        ]
        for b, (title, _, _), words in zip(self.nav, self.pages, terms):
            b.set_visible(query in (title + " " + words).casefold())
        self.empty_search.set_visible(not any(b.get_visible() for b in self.nav))

    def go_result(self, entry):
        for i, b in enumerate(self.nav):
            if b.get_visible():
                entry.set_text("")
                self.show(i)
                break

    def setup(self):
        report = label("正在检查本机环境…", "minor", wrap=True)

        def check():
            report.set_text("检查中…")
            background(
                diagnostics.environment,
                lambda data, error: report.set_text(error or data),
            )

        self.add(
            card(
                line(
                    "开始输入",
                    btn(lib.install_label(), self.trial, "primary"),
                    "安装后重新登录，在 Fcitx5 选择 InkFlow。试打 nihao，再按空格确认。",
                ),
                line(
                    "如何切换中英文",
                    btn("输入与语言", lambda: self.show(0)),
                    "可以单独指定切换键。若左 Shift 被桌面占用，试试右 Shift。",
                ),
                line(
                    "选词和改字",
                    btn("快捷键", lambda: self.show(1)),
                    "默认用 Tab 展开候选，Shift 加方向键按音节移动，F2 在整句中改字。",
                ),
            ),
            label("本机环境", "h"),
            card(line("依赖与连接", btn("重新检查", check)), report),
            label("迁移与恢复", "h"),
            card(
                line(
                    "输入偏好",
                    box(
                        btn("导出设置", lambda: self.profile(True)),
                        btn("导入设置", lambda: self.profile(False)),
                    ),
                    "包含输入选项、快捷键和应用规则。导入前自动备份当前设置。",
                ),
                line(
                    "个人词库",
                    btn("词条管理", lambda: self.show(2)),
                    "个人词条和学习数据不随设置迁移。个人词条可单独备份和合并。",
                ),
                line(
                    "本地数据",
                    btn("隐私选项", lambda: self.show(3)),
                    "配置文件可能含应用名称，不含正文、API 密钥或输入历史。",
                ),
            ),
        )
        check()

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
                    self.message("设置已导出")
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
                self.message("导入完成，旧设置已备份")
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
        self.add(
            card(
                line(
                    "候选窗渲染",
                    dropdown(
                        ["轻量 · Fcitx5", "标准 · Rune 静态", "高级 · Rune 动画"],
                        lib.RENDERERS.index(self.opts["renderer"]),
                        lambda i: self.setting("renderer", lib.RENDERERS[i]),
                    ),
                    "轻量模式不启动 Rune。标准模式用 CPU 绘制静态主题，高级模式用 GPU 渲染并支持动画。",
                ),
                line(
                    "候选条与主题",
                    btn("打开工作台", self.studio, "primary"),
                    "挑选日常主题，调整字体和颜色，或使用 AI 设计。",
                ),
            )
        )
        for name in lib.DAILY:
            info = lib.conf(lib.original(name))
            self.add(line(info["name"], label(info.get("description", ""), "minor")))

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
            feedback.set_text(f"{len(rows)} 个基础词有调频记录，数值是水杉的排序权重。")
            if not rows:
                results.append(
                    label(
                        "试试开启本地词频学习，重复选择一个非首位的多字词。",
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
                        row["key"],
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
                    self.changed_words("已更新词频")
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
                label(
                    "仅显示基础词库里学过或调过权重的多字词。自建词语在个人词库管理。",
                    "minor",
                    wrap=True,
                ),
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
                    "个人词库当前停用。仍可编辑，启用后参与选词。",
                    btn("去启用", lambda: self.show(3)),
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
                    "查看水杉已调频的多字词，调整权重或移除候选。",
                ),
                line(
                    "简拼与英文写法",
                    btn("编辑词表", self.edit_vocabulary),
                    "例如 srf → 输入法、vscode → VS Code，可自定义。",
                ),
                line(
                    "专业词库",
                    btn("选择词库", self.packs),
                    "按需添加计算机、医学或游戏术语。",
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

    def edit_vocabulary(self):
        win = self.dialog("简拼与英文写法")
        view = Gtk.TextView(monospace=True, left_margin=12, top_margin=10)
        buf = view.get_buffer()
        buf.set_text(lib.vocabulary())
        pane = Gtk.ScrolledWindow(min_content_height=315, child=view)
        info = label(
            "每行输入小写编码、空格和词条。中文用于全拼简拼，英文用于修正写法。",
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
            self.message("已更新简拼与英文写法")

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
                label("选择一个词表合并到本机个人词库。", "minor"),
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
            self.message("没有要清理的词条")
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
                if error:
                    self.changed_words(f"操作已停止，前面批次可能已保存。{error}")
                else:
                    msg = "已清理" if remove else "已导入"
                    self.changed_words(
                        f"{msg} {n} 条，跳过 {len(rows) - n + skipped} 条"
                    )

            self.message("正在处理词库…")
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
                    write, lambda _, err: self.message(err or "导出完成", bool(err))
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
