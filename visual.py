"""Small GTK widgets and workbench artwork. The candidate scene itself comes from Rune."""

import gi, math, cairo

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gtk, Gdk, GLib, Pango

CSS = """
window, headerbar, window.background { background:#ffffff; color:#233933; font:14px "Noto Sans CJK SC",sans-serif; }
headerbar {min-height:62px; border-bottom:1px solid #e4eae7; box-shadow:none; padding:0 14px;}
headerbar button {box-shadow:none;}
.brand {font: bold 19px "Noto Sans CJK SC"; letter-spacing:-0.3px;}
.big {font-size:21px; font-weight:700;}
.h {font-weight:700; font-size:15px;}
.minor {color:#5f716c; font-size:13px;}
.fine {color:#667773; font-size:12px;}
.block {padding:20px 18px;}
.green {color:#186952; font-weight:600; font-size:13px;}
.bad {color:#ac362c; font-size:13px;}
.badge {border-radius:7px;background:#e3f3ea;color:#23634e;padding:4px 9px;font-weight:600;font-size:12px;}
.side {background:#f8faf9; border-right:1px solid #e5ebe8; padding:18px 10px 12px;}
.sidehead {padding:0 8px 9px;}
button.btn,button.flatbtn,button.primary,button.item,button.tab,button.current,button.iconbtn,button.chip {
  font-size:14px; font-weight:500; color:#304a43; background:#fff; border:1px solid #dce5e0;
  border-radius:9px; box-shadow:none; text-shadow:none; min-height:22px; padding:6px 12px;
}
button.flatbtn,button.item,button.iconbtn {border-color:transparent; background:transparent;}
button.flatbtn {font-size:13px; color:#226551; padding:4px 6px;}
button.iconbtn {padding:4px;}
button.item,button.current {padding:9px 8px;}
button.item:hover,button.flatbtn:hover,button.btn:hover,button.iconbtn:hover {background:#f0f5f2;}
button.current {background:#e2f1e9; border:1px solid #bddccc;color:#0e5543;}
button.primary {background:#146450; color:white; border-color:#146450; padding:7px 18px; font-weight:bold;}
button.primary:hover {background:#0d5441;}
button:disabled {opacity:.45;}
button.tab {border:none; border-radius:0; background:transparent; padding:13px 7px 11px;color:#61736c;border-bottom:2px solid transparent;}
button.tab:hover {background:#f0f5f2;}
button.tab.here {border-bottom-color:#146450; color:#135e4c; font-weight:bold;}
.tabs {padding:0 14px; border-bottom:1px solid #e5ebe8;}
button.chip {padding:2px;min-height:26px;min-width:26px;border-radius:22px;}
button.chip:hover {border-color:#677773;}
.center {background:#f4f7f5; padding:22px 22px 18px; border-right:1px solid #e5ebe8;}
.board {background-color:#edf3ef; background-image:radial-gradient(circle at center, #cddbd4 1px, transparent 1.1px); background-size:18px 18px;
   border:1px solid #d8e4dd;border-radius:16px;}
.canvaslabel {border-radius:6px; background:#fafcfa; color:#466457; padding:3px 9px; font-size:12px; margin:12px;}
.paper {padding:14px 16px; border-radius:14px; border:1px solid #dce5e0; background:white;}
entry, passwordentry, dropdown button, spinbutton {background:#f7f9f8; color:#233933; border:1px solid #dee6e1; box-shadow:none;border-radius:8px; padding:5px 9px;}
entry:focus-within, passwordentry:focus-within {border-color:#348568;}
entry.spell {background:#fff; font-size:20px; font-weight:600; padding:5px 12px; caret-color:#146450;}
.result {font-size:17px; color:#174f40;}
separator {background:#e4eae7;}
scale {padding:9px 3px;}
scale trough {background:#dfe8e3; min-height:4px;}
scale trough highlight, switch:checked {background:#18795e;}
scale slider {background:white;border:1px solid #539880;min-height:16px;min-width:16px;box-shadow:none;}
textview, textview text {color:#243833; background:#f6f9f7;}
textview {padding:9px; border-radius:8px;}
textview.code, textview.code text {font:13px monospace; background:#172f2d; color:#d6f4e6; caret-color:#98f0c2;}
textview.code {padding:12px; border-radius:10px;}
popover contents, listview {background:white; color:#233933;}
listview row:selected {background:#d9f0e6; color:#114b3a;}
"""


def style():
    p = Gtk.CssProvider()
    p.load_from_string(CSS)
    Gtk.StyleContext.add_provider_for_display(
        Gdk.Display.get_default(), p, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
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


def bitmap(sz, draw):
    s = cairo.ImageSurface(cairo.FORMAT_ARGB32, sz, sz)
    c = cairo.Context(s)

    def ink(h):
        c.set_source_rgb(*[int(h[i : i + 2], 16) / 255 for i in (1, 3, 5)])

    draw(c, ink)
    paint = Gdk.MemoryTexture.new(
        sz,
        sz,
        Gdk.MemoryFormat.B8G8R8A8_PREMULTIPLIED,
        GLib.Bytes.new(bytes(s.get_data())),
        sz * 4,
    )
    img = Gtk.Image.new_from_paintable(paint)
    img.set_pixel_size(sz // 2)
    return img


def circle(color):
    def paint(c, ink):
        ink(color)
        c.arc(22, 22, 21, 0, math.tau)
        c.fill()

    return bitmap(44, paint)


def icon(key, color):
    def paint(c, ink):
        bg = dict(
            minimal="#e0eae5",
            cyber="#16233d",
            orbit="#192952",
            fan="#f4e6d4",
            glass="#d6e7fb",
        ).get(key, "#e9eae5")
        ink(bg)
        c.set_line_width(34)
        c.set_line_join(cairo.LINE_JOIN_ROUND)
        c.rectangle(18, 18, 44, 44)
        c.stroke_preserve()
        c.fill()
        ink(color)
        if key == "fan":
            for i in range(5):
                a = -2.82 + i * 0.5
                c.move_to(40, 58)
                c.arc(40, 58, 40, a, a + 0.46)
                c.close_path()
                c.fill()
            ink("#a87937")
            c.arc(40, 58, 4, 0, math.tau)
            c.fill()
        elif key == "orbit":
            c.translate(40, 40)
            c.rotate(-0.5)
            c.scale(1, 0.52)
            c.set_line_width(3)
            ink("#b2c5ff")
            c.arc(0, 0, 31, 0, math.tau)
            c.stroke()
            c.scale(1, 1 / 0.52)
            ink(color)
            c.arc(0, 0, 13, 0, math.tau)
            c.fill()
        elif key == "cyber":
            for i, h in enumerate([12, 24, 43, 21, 33, 10]):
                ink("#ff659a" if i > 3 else color)
                c.rectangle(16 + 8 * i, 40 - h / 2, 5, h)
                c.fill()
        elif key == "glass":
            c.arc(34, 43, 20, 0, math.tau)
            c.fill()
            ink("#75aaea")
            c.arc(50, 30, 13, 0, math.tau)
            c.fill()
            ink("#ffffff")
            c.arc(53, 26, 4, 0, math.tau)
            c.fill()
        else:
            c.set_line_width(7)
            c.set_line_cap(cairo.LINE_CAP_ROUND)
            for i, w in enumerate([37, 27, 15]):
                c.move_to(21, 26 + i * 14)
                c.rel_line_to(w, 0)
                c.stroke()

    return bitmap(80, paint)


CSS += """
.side {padding:14px 10px 10px;background:#f9fbfa;}
button.item,button.current {padding:4px 8px;min-height:32px;border-radius:8px;}
.rowtitle {font-size:14px;font-weight:600;}
.count {font:600 12px monospace;color:#416557;border-radius:10px;background:#e8efeb;padding:2px 7px;}
expander {padding:7px;color:#6b7871;font-size:13px;}
.center {padding:18px 19px 15px;background:#f2f5f3;}
.switches {border-radius:9px;background:#e1e8e4;padding:3px;}
button.mode,button.lang {background:transparent;border:1px solid transparent;box-shadow:none;color:#526960;
 font-weight:500; font-size:14px; min-width:43px;padding:3px 9px;min-height:23px;border-radius:7px;}
button.mode.on,button.lang {background:white;color:#145945;font-weight:700;
  box-shadow:0 1px 3px #263A3020;}
button.mode:hover,button.lang:hover {color:#103c30;background:#f4faf6;}
button.lang {min-width:17px;}
.sheet,.chat,.darkscene {border-radius:14px; border:1px solid #d8e1dc;background:#fff;}
.sheet,.chat,.darkscene {box-shadow:0 2px 4px #243F3509;}
.sceneheader {border-bottom:1px solid #eaf0ed; padding:12px 19px;}
.sceneheader image {color:#558675;}
.cover {padding:19px 26px 12px;}
.doctitle { font: bold 26px "Noto Serif CJK SC",serif; color:#19382e; }
textview.document,textview.document text {font:17px "Noto Sans CJK SC";background:#fff;color:#273837;caret-color:#126550;}
textview.document {padding:2px 26px 22px;}
.chat {background:#f3f5f6;}
.chat .sceneheader {background:#fff;border-radius:14px 14px 0 0;}
.avatar {font:600 18px "Noto Serif CJK SC";color:#fff;background:#548379;padding:3px 11px;border-radius:18px;}
.conversationlist {padding:12px 20px;}
.mine,.theirs {font-size:16px; border-radius:13px;padding:9px 14px;}
.mine {background:#cfeddf;color:#153d32;border-bottom-right-radius:3px;}
.theirs {background:#fff;color:#2b393b;border-bottom-left-radius:3px;}
.composer {background:#fff;border-radius:0 0 14px 14px;border-top:1px solid #dee6e2;padding:9px 18px 13px;}
textview.conversation,textview.conversation text {font-size:17px; color:#1d3933;background:white;caret-color:#126550;}
textview.conversation {padding:1px 0;}
.darkscene {background:#182430;border:1px solid #1d2b38;}
.codehead {background:#223443;border-radius:14px 14px 0 0;padding:12px 18px;}
.filename {color:#e2ecf5;font:14px monospace;}
.codehint {font:12px monospace;color:#a5bacb;}
.codefoot {padding:10px 16px;border-top:1px solid #354452;}
.ts {font:bold 12px monospace;color:#9bc8fe;}
textview.editor,textview.editor text {font:15px monospace; color:#deeaf3;background:#182430;caret-color:#79efc2;}
textview.editor {padding:14px 15px;}
textview selection {background:#a8d6c6;color:#142f26;}
"""


def swatch(key, m):
    def paint(c, ink):
        import re

        base = m.get("studioBase")
        fg = m.get("studioAccent")
        if not isinstance(base, str) or not re.fullmatch("#[0-9a-fA-F]{6}", base):
            base = "#ecf1eb"
        if not isinstance(fg, str) or not re.fullmatch("#[0-9a-fA-F]{6}", fg):
            fg = "#33836d"

        def rect(x, y, w, h, r, colour):
            c.new_path()
            for i, (cx, cy) in enumerate(
                [
                    (x + w - r, y + r),
                    (x + w - r, y + h - r),
                    (x + r, y + h - r),
                    (x + r, y + r),
                ]
            ):
                c.arc(cx, cy, r, (i - 1) * math.pi / 2, i * math.pi / 2)
            c.close_path()
            ink(colour)
            c.fill()

        rect(1, 7, 62, 50, 12, base)
        c.set_line_width(1.5)
        c.set_source_rgba(0.11, 0.19, 0.16, 0.15)
        c.rectangle(10, 54, 44, 1.2)
        c.fill()
        rect(8, 20, 22, 24, 10 if key in ("lilac", "dusk") else 5, fg)
        col = "#f0f4ff" if m.get("studioDark") else "#687a74"
        for x in [35, 47]:
            rect(x, 26, 8, 12, 3, col)

    return bitmap(64, paint)


CSS += """
.comparebody {padding:12px 17px;background:#f2f5f3;}
button.comparison {padding:7px 13px; min-height:88px; border-radius:13px; background:white;
 border:1px solid #dfe7e3;color:#213e36;box-shadow:none;text-shadow:none;}
button.comparison:hover {background:#faffe9;border-color:#8bb89d;}
button.comparison.picked {background:#f5fffa;border-color:#5f9f8f;}
"""
