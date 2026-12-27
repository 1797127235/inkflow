"""Compare all daily themes with a consistent live engine query."""

from visual import Gtk, GLib, Gdk, box, col, wide, tall, btn, label, css, scroll
from preview import Preview
from scenes import Surface
import library as lib


def gallery(w):
    raw = w.scene.current.raw or ("xihu" if w.opts["scheme"] == "quanpin" else "ni")
    win = Gtk.Window(
        modal=True,
        destroy_with_parent=True,
        transient_for=w.window,
        title="日常主题对比",
    )
    win.set_default_size(1080, 665)
    head = Gtk.HeaderBar()
    head.set_title_widget(label("日常主题对比", "h"))
    mode = label("拼音   " + raw[:24], "badge", True)
    mode.set_valign(Gtk.Align.CENTER)
    head.pack_start(mode)
    win.set_titlebar(head)
    grid = Gtk.Grid(
        column_spacing=12, row_spacing=10, column_homogeneous=True, row_homogeneous=True
    )
    cells = []

    def pick(key):
        win.close()
        if not w.scene.current.raw:
            w.scene.current.compose(raw, sample=True)
        w.load(key)
        w.scene.current.view.grab_focus()

    for i, key in enumerate(lib.DAILY):
        meta = lib.conf(lib.original(key))
        name = label(meta["name"], "h")
        tag = label(meta["description"], "minor")
        dim = label("渲染中…", "fine")
        card = col(box(name, tag, wide(Gtk.Box()), dim, gap=12), gap=3)
        surface = Surface()
        surface.set_halign(Gtk.Align.CENTER)
        surface.set_valign(Gtk.Align.CENTER)
        layer = Gtk.Overlay()
        layer.set_child(Gtk.Box(height_request=62))
        layer.add_overlay(surface)
        card.append(layer)
        button = btn(card, lambda k=key: pick(k), "comparison")
        if w.key == key:
            button.add_css_class("picked")
        wide(button)
        button.set_valign(Gtk.Align.FILL)
        button.set_cursor_from_name("pointer")
        grid.attach(button, i % 2, i // 2, 1, 1)
        cells.append((layer, surface, dim))

    def render(i):
        worker.submit(i, lib.original(lib.DAILY[i]), raw, 0, w.opts.copy(), 1)

    def receive(i, info, pixels, words):
        if worker.done:
            return
        layer, surface, dim = cells[i]
        if "error" in info:
            dim.set_label("未能渲染")
            dim.set_tooltip_text(info["error"])
        else:
            a, b = info["width"], info["height"]
            z = min(1, max(250, layer.get_width() - 10) / a)
            surface.set_size_request(round(a * z), round(b * z))
            surface.set_paintable(
                Gdk.MemoryTexture.new(
                    a,
                    b,
                    Gdk.MemoryFormat.R8G8B8A8_PREMULTIPLIED,
                    GLib.Bytes.new(pixels),
                    a * 4,
                )
            )
            surface.set_visible(True)
            dim.set_label(f"{a} × {b} px" + (f"  ·  {z:.0%}" if z < 0.995 else ""))
        if i + 1 < len(cells):
            render(i + 1)
        else:
            worker.close()
            w.gallery_ready = True

    w.gallery_ready = False
    w.gallery_win = win
    worker = Preview(receive)
    win.connect("close-request", lambda *_: worker.close())
    scrollbox = scroll(col(grid, cls="comparebody", gap=0))
    win.set_child(scrollbox)

    def key(_, code, *args):
        if code == Gdk.KEY_Escape:
            win.close()
            return True
        return False

    ctrl = Gtk.EventControllerKey()
    ctrl.connect("key-pressed", key)
    win.add_controller(ctrl)
    win.present()
    GLib.timeout_add(100, lambda: render(0) if not worker.done else None)
