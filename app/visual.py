"""Native dark preferences and shared window controls."""

import threading
import subprocess
import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("GdkPixbuf", "2.0")
from gi.repository import Gtk, Gdk, GLib, Pango, GdkPixbuf

CSS = """
window, window.background, headerbar {color:#ededeb; background:#101010; font: 14px "Noto Sans CJK SC", sans-serif;}
window.main.solid-csd {box-shadow:none;}
window.main {padding:0;border:1px solid #303030;background:#101010;border-radius:19px;outline:1px solid #303030;outline-offset:-1px;}
headerbar {border:0;box-shadow:none;}
windowcontrols button {background:transparent;border:none;box-shadow:none;padding:3px;min-height:22px;min-width:22px;}
windowcontrols button image {background:#ffffff0a;color:#aaa;box-shadow:none;}
windowcontrols button:hover image {background:#333;color:white;}
windowcontrols {background:transparent;box-shadow:none;margin:9px 13px 0 0;}
.rootview, .settings, window.main scrolledwindow,window.main viewport {background:#101010;box-shadow:none;border:none;outline:none;}
window.main button:focus-visible {outline:1px solid #aaa;outline-offset:1px;}
window.main .sidebar {background:#0c0c0c; padding:29px 17px 22px; border-right:1px solid #242424;}
.logo {padding:0 0 34px 6px;}
.brand {font: bold 21px Arial,sans-serif; letter-spacing:-0.7px;}
.big {font-size:23px;font-weight:600;color:#f4f4f2;}
.h {font-weight:500;color:#b4b4b4; margin-top:5px;}
.minor,.fine {color:#aaa; font-size:13px;}
.green {color:#eee;}
.bad, button.danger {color:#ffbbb8;}
.badge {color:#ccc;padding:4px 9px;background:#222;border-radius:6px;}
.dialog07, .block {padding:24px;}
.settings {padding:45px 0 23px;}
.line {min-height:68px;}
window.main button.flatbtn:focus-visible {outline:1px solid #707070;box-shadow:none;}
window.main windowcontrols button {min-height:18px;min-width:18px;margin:0;padding:0 2px;}
window.main windowcontrols button image {min-height:20px;min-width:20px;padding:2px;}
window.main windowcontrols {margin:8px 12px 0 0;}

.line>label {font-size:15px;font-weight:400;}
separator {min-height:1px;background:#222;}
button, button.btn,button.primary,button.flatbtn,dropdown>button,entry,spinbutton,searchentry,passwordentry,menubutton>button {
    background:#1c1c1c; color:#e4e4e4; border:1px solid #343434;border-radius:8px;
    box-shadow:none;text-shadow:none;min-height:22px;padding:6px 13px;font-weight:400;font-size:13px;
}
button:hover,dropdown>button:hover,menubutton>button:hover {background:#282828;border-color:#555;}
button:disabled,switch:disabled {opacity:0.43;}
button.item,button.flatbtn {background:transparent;border-color:transparent;color:#aaa;}
button.item {padding:9px 15px;min-height:24px;font-size:14px;}
button.item:hover,button.flatbtn:hover {color:white;background:#191919;}
button.current,button.current:hover {color:white;background:#252525;font-weight:500;}
button.flatbtn {padding:4px 7px;}
button.primary {color:#111;background:#f1f1ee;border-color:#f1f1ee;font-weight:500;}
button.primary:hover {background:#d2d2d2;}
button.keycap {min-width:92px;}
dropdown>button {min-width:112px;padding:5px 12px;}
switch {background:#444;border:0;border-radius:18px;box-shadow:none;min-height:15px;min-width:31px;padding:3px;}
switch image {opacity:0;min-width:0;min-height:0;-gtk-icon-size:1px;}
switch slider {min-height:15px;min-width:15px;border-radius:50%;background:#c9c9c9;box-shadow:none;border:none;}
switch:checked {background:#efefed;}
switch:checked slider {background:#121212;}
entry,searchentry,textview,textview text {background:#191919;color:#eee;caret-color:white;}
selection {color:#111;background:#ddd;}
textview {padding:12px;border-radius:9px;}
entry:focus-within,searchentry:focus-within {border-color:#777;}
popover contents,listview,list {background:#1b1b1b;color:#eee;}
popover contents {border:1px solid #393939;border-radius:12px;padding:6px;}
listview row {padding:7px;border-radius:5px;}
listview row:selected, listview row:hover,modelbutton:hover {background:#333;color:white;}
modelbutton {padding:6px 10px;}
scale trough {background:#444;}
scale trough highlight {background:#eee;}
scale slider {background:#eee;box-shadow:none;border:0;}
.toast {padding:12px 20px;border-radius:10px;background:#282828;margin-bottom:20px;}
"""


def style():
    p = Gtk.CssProvider()
    p.load_from_string(CSS)
    Gtk.StyleContext.add_provider_for_display(
        Gdk.Display.get_default(), p, Gtk.STYLE_PROVIDER_PRIORITY_USER + 10
    )


def css(obj, cls):
    if cls:
        obj.add_css_class(cls)
    return obj


def label(text, cls="", clip=False, wrap=False):
    l = css(Gtk.Label(label=text, xalign=0), cls)
    if clip:
        l.set_ellipsize(Pango.EllipsizeMode.END)
    if wrap:
        l.set_wrap(True)
        l.set_wrap_mode(Pango.WrapMode.WORD_CHAR)
        l.set_max_width_chars(26)
    return l


def wide(obj):
    obj.set_hexpand(True)
    return obj


def tall(obj):
    obj.set_vexpand(True)
    return obj


def box(*items, v=False, gap=8, cls=""):
    b = css(
        Gtk.Box(
            orientation=Gtk.Orientation.VERTICAL if v else Gtk.Orientation.HORIZONTAL,
            spacing=gap,
        ),
        cls,
    )
    for i in items:
        b.append(i)
    return b


def col(*args, **kw):
    return box(*args, v=True, **kw)


def divider():
    return Gtk.Separator(orientation=Gtk.Orientation.HORIZONTAL)


def btn(text, func, cls="btn", icon=False):
    b = css(Gtk.Button(), cls)
    if icon:
        b.set_icon_name(text)
    elif isinstance(text, str):
        b.set_label(text)
    else:
        b.set_child(text)
    b.connect("clicked", lambda *_: func())
    b.set_valign(Gtk.Align.CENTER)
    return b


def scroll(child):
    w = Gtk.ScrolledWindow()
    w.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
    w.set_child(child)
    return tall(w)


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


def install_dialog(parent, refresh):
    import library as lib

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
            "将升级 InkFlow，保留词库、快捷键和主题。"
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
                    tall(label(error or "InkFlow", wrap=True)),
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


# Fixed-size monochrome outline icons, independent of the desktop icon theme.
PATHS = {
    "tune": "M4 6h7m6 0h3M4 18h2m6 0h8M14 3a3 3 0 1 0 .01 6A3 3 0 0 0 14 3M9 15a3 3 0 1 0 .01 6A3 3 0 0 0 9 15",
    "keyboard": "M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2ZM6 9h.2M10 9h.2M14 9h.2M18 9h.2M6 12h.2M10 12h.2M14 12h.2M18 12h.2M8 15h8",
    "book": "M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14M5 9h3M16 9h3",
    "look": "M4 3h16q1 0 1 1v16q0 1-1 1H4q-1 0-1-1V4q0-1 1-1Zm0 14 5-6 4 4 3-3 5 5M16 6a1.4 1.4 0 1 0 .1 2.8A1.4 1.4 0 0 0 16 6",
    "shield": "M12 2 3 6v5c0 5 5 9 9 11 4-2 9-6 9-11V6ZM8.5 12l2.5 2.5 5-5",
    "help": "M12 2a10 10 0 1 0 .01 20A10 10 0 0 0 12 2M9 9a3 3 0 0 1 6 0c0 2-3 2-3 5m0 3h.01",
    "reset": "M4 4v6h6M4 10a8.5 8.5 0 1 1 .6 6",
}


def symbol(name, size=18):
    svg = (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{size * 3}" height="{size * 3}" viewBox="0 0 24 24">'
        f'<path d="{PATHS[name]}" fill="none" stroke="#bbbbbb" stroke-width="1.7" '
        'stroke-linejoin="round" stroke-linecap="round"/></svg>'
    )
    loader = GdkPixbuf.PixbufLoader.new_with_type("svg")
    loader.write(svg.encode())
    loader.close()
    image = Gtk.Image.new_from_paintable(
        Gdk.Texture.new_for_pixbuf(loader.get_pixbuf())
    )
    image.set_pixel_size(size)
    return image
