"""A plain GTK text editor for the installed IM. No key handling, IPC with InkFlow or disk persistence."""

import gi, subprocess
import theme as skin
import library as lib

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gtk, Gdk, GLib


def css(widget, c):
    widget.add_css_class(c)
    return widget


def label(text, c):
    return css(Gtk.Label(label=text, xalign=0), c)


theme = Gtk.CssProvider()
theme.load_from_data(
    """
window, headerbar { background: #f2f6f6; color: #19364a; font-family: "Inter", "Noto Sans CJK SC", sans-serif; }
headerbar { box-shadow:none; border:none; }
.surface { padding: 0 34px 25px; }
.titleline { padding: 2px 0 22px; }
.mark { font-size: 21px; font-weight: bold; color: #aeefd8; background: #1e394c; border-radius: 12px;
       padding: 6px 13px; }
.name { font-size: 21px; font-weight: bold; }
.info { font-size: 14px; color: #50707b; }
.btn { background: #dcece9; color: #165b52; font-size: 14px; font-weight: bold;
    border: 1px solid #cbe3df; box-shadow:none; padding:6px 14px; border-radius: 10px; }
.btn:hover { background:#c2eada; }
.paper { border-radius:16px; border:1px solid #ccdbdc; background:white; padding: 10px; }
textview, textview text {font-family: "Noto Sans CJK SC", sans-serif; font-size: 26px;
    color:#1d374a; background:white; caret-color:#138273; }
.key { background: #fff; color:#214154; border:1px solid #d5dfe2; border-bottom-width:2px;
       border-radius: 6px; font-weight: 600; font-size:13px; padding: 2px 7px; }
.keys { padding-top: 18px; }
.themes { padding: 0 0 16px; }
.switch { background: #e6eded; border:none; box-shadow:none; border-radius:9px; padding:6px 9px; color:#345261; font-weight:600; }
.switch:hover {background: #d7e8e5;}
.switch.chosen { background:#1e394c; color:#cdf7e6; }
.live {font-size: 13px; color:#246354;}
.bad {font-size: 13px; color:#953049;}

""".encode()
)
Gtk.StyleContext.add_provider_for_display(
    Gdk.Display.get_default(), theme, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
)
w = Gtk.Window(title="InkFlow    /    系统试打")
w.set_default_size(980, 640)
box = css(Gtk.Box(orientation=Gtk.Orientation.VERTICAL), "surface")
w.set_child(box)
row = css(Gtk.Box(spacing=14), "titleline")
box.append(row)
row.append(label("IF", "mark"))
titles = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=3, hexpand=True)
titles.append(label("InkFlow", "name"))
info = label("试试 woyonggithub、nihoa，或右键管理候选词。", "info")
titles.append(info)
row.append(titles)
button = css(
    Gtk.Button(label="切换到 InkFlow", valign=Gtk.Align.CENTER, focusable=False), "btn"
)
row.append(button)
strip = css(Gtk.Box(spacing=8), "themes")
box.append(strip)
tabs = {}


def change(_, name):
    skin.select(name)
    v.grab_focus()


for name in skin.stock:
    tab = css(Gtk.Button(label=skin.title(name), focusable=False), "switch")
    tab.connect("clicked", change, name)
    strip.append(tab)
    tabs[name] = tab
live = label("等候输入法启动", "live")
live.set_hexpand(True)
live.set_xalign(1)
box.append(live)
seen = None


def refresh():
    global seen
    m = skin.status()
    if m != seen and m:
        seen = m
        active = m.get("active")
        for name, tab in tabs.items():
            if active == name:
                tab.add_css_class("chosen")
            else:
                tab.remove_css_class("chosen")
        if m.get("error"):
            live.add_css_class("bad")
            live.set_text(f"编辑未应用  ·  {m['error']}  ·  保留 {skin.title(active)}")
        else:
            live.remove_css_class("bad")
            live.set_text(
                f"当前主题  ·  {skin.title(active)}     /     修订 {m['generation']:02d}"
            )
    return True


GLib.timeout_add(180, refresh)
paper = css(Gtk.ScrolledWindow(vexpand=True, hexpand=True), "paper")
v = Gtk.TextView(
    wrap_mode=Gtk.WrapMode.WORD_CHAR,
    left_margin=70,
    top_margin=23,
    bottom_margin=52,
    right_margin=18,
    pixels_below_lines=10,
)
paper.set_child(v)
box.append(paper)
keys = css(Gtk.Box(spacing=21), "keys")
bindings = lib.keymap()
for key, title in [
    ("空格", "确认"),
    ("1 – " + lib.settings()["count"], "选词"),
    (bindings["expand"], "展开"),
    ("↑ ↓", "移动"),
    (bindings["next"].split(",")[0].replace("equal", "="), "下页"),
    ("Esc", "取消"),
    (bindings["edit"].split(",")[0], "改字"),
]:
    if not key:
        continue
    group = Gtk.Box(spacing=7)
    group.append(label(key, "key"))
    group.append(label(title, "info"))
    keys.append(group)
note = label("关闭后不保留正文", "info")
note.set_hexpand(True)
note.set_xalign(1)
keys.append(note)
box.append(keys)


def im(*args):
    try:
        return subprocess.check_output(
            ["fcitx5-remote", *args], text=True, timeout=3
        ).strip()
    except (subprocess.SubprocessError, OSError):
        return ""


def activate(attempt=0):
    if not w.is_active() or not v.has_focus():
        return False
    # Wait for the editor to own the input context. Do not synthesize text
    # or redirect the switch to a window that acquired focus in the meantime.
    if im("-n") or attempt >= 2:
        im("-s", "inkflow")
    if im("-n") != "inkflow":
        if attempt < 3:
            GLib.timeout_add(160, activate, attempt + 1)
            return False
        info.set_text("切换失败。请聚焦正文，再从 Fcitx5 菜单选择“InkFlow”。")
    else:
        info.set_text("试试 woyonggithub、nihoa，或右键管理候选词。")
    return False


def choose(*args):
    v.grab_focus()
    GLib.timeout_add(250, activate)


button.connect("clicked", choose)
loop = GLib.MainLoop()
w.connect("close-request", lambda *_: loop.quit())
w.present()
v.grab_focus()


def on_first_focus(*_):
    if w.is_active():
        w.disconnect(first)
        choose()


first = w.connect("notify::is-active", on_first_focus)
if w.is_active():
    on_first_focus()
loop.run()
