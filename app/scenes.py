"""Editable local examples with a shared Rune surface anchored to GtkTextView."""

import gi

gi.require_version("Graphene", "1.0")
from gi.repository import Graphene
from visual import (
    Gtk,
    GLib,
    Gdk,
    box,
    col,
    wide,
    tall,
    scroll,
    label,
    css,
    btn,
    divider,
)
from composer import Editor
import library as lib


class Surface(Gtk.Widget):
    def __init__(self):
        super().__init__(halign=Gtk.Align.START, valign=Gtk.Align.START, visible=False)
        self.texture = None

    def set_paintable(self, texture):
        self.texture = texture
        self.queue_draw()

    def do_snapshot(self, snapshot):
        if self.texture:
            snapshot.append_texture(
                self.texture,
                Graphene.Rect().init(0, 0, self.get_width(), self.get_height()),
            )


def doc(e):
    b = box(
        Gtk.Image.new_from_icon_name("text-x-generic-symbolic"),
        wide(label("我的文档   /   旅行手记", "minor")),
        label("本地编辑", "fine"),
        cls="sceneheader",
    )
    cover = Gtk.Picture.new_for_filename(str(lib.ASSETS / "lake.svg"))
    cover.set_size_request(138, 70)
    cover.set_content_fit(Gtk.ContentFit.CONTAIN)
    head = box(
        wide(
            col(
                label("杭州周末漫游", "doctitle"),
                label("旅行计划     /     两天一夜", "minor"),
                gap=5,
            )
        ),
        cover,
        cls="cover",
    )
    body = scroll(e.view)
    return col(b, head, body, cls="sheet", gap=0)


def chat(e, scene):
    top = box(
        label("林", "avatar"),
        wide(col(label("林夏", "h"), label("本地聊天预览", "fine"), gap=0)),
        cls="sceneheader",
        gap=11,
    )
    messages = col(gap=13, cls="conversationlist")
    scene.messages = messages
    scene.history = scroll(messages)

    def bubble(text, me=False):
        msg = label(text, "mine" if me else "theirs", wrap=True)
        msg.set_max_width_chars(18)
        msg.set_halign(Gtk.Align.END if me else Gtk.Align.START)
        messages.append(msg)

    scene.bubble = bubble

    def initial():
        while messages.get_first_child():
            messages.remove(messages.get_first_child())
        stamp = label("昨天  18:30", "fine")
        stamp.set_halign(Gtk.Align.CENTER)
        messages.append(stamp)
        bubble("明天去湖边走走吗？")
        bubble("好呀，我带相机！", True)
        bubble("那我们几点见？")

    scene.start_chat = initial
    initial()
    send = btn("发送", scene.post, "primary")
    wrap = scroll(e.view)
    wrap.set_min_content_height(60)
    wrap.set_vexpand(False)
    return col(
        top,
        scene.history,
        col(wrap, box(wide(label("消息仅在此处显示", "fine")), send), cls="composer"),
        gap=0,
        cls="chat",
    )


class Gutter(Gtk.Widget):
    def __init__(self, e):
        super().__init__()
        self.e = e
        self.set_size_request(40, -1)
        self.set_overflow(Gtk.Overflow.HIDDEN)
        self.color = Gdk.RGBA()
        self.color.parse("#8096AF")
        e.buf.connect("changed", lambda *_: self.queue_draw())

    def do_snapshot(self, snapshot):
        from visual import Pango

        v = self.e.view
        if not v.get_mapped():
            return
        first, _ = v.get_line_at_y(v.get_visible_rect().y)
        for i in range(
            first.get_line(), min(first.get_line() + 50, self.e.buf.get_line_count())
        ):
            _, it = self.e.buf.get_iter_at_line(i)
            rect = v.get_iter_location(it)
            _, y = v.buffer_to_window_coords(Gtk.TextWindowType.WIDGET, 0, rect.y)
            coords = v.translate_coordinates(self, 0, y)
            if coords:
                y = coords[-1]
            if y >= self.get_height():
                break
            layout = v.create_pango_layout(str(i + 1))
            layout.set_font_description(
                Pango.FontDescription.from_string("monospace 10")
            )
            w, h = layout.get_pixel_size()
            snapshot.save()
            snapshot.translate(Graphene.Point().init(38 - w, y + (rect.height - h) / 2))
            snapshot.append_layout(layout, self.color)
            snapshot.restore()


def code(e):
    numbers = Gutter(e)
    pane = wide(scroll(e.view))
    pane.get_vadjustment().connect("value-changed", lambda *_: numbers.queue_draw())
    top = box(
        label("TS", "ts"),
        label("journey.ts", "filename"),
        wide(Gtk.Box()),
        label("TypeScript", "codehint"),
        cls="codehead",
    )
    return col(
        top,
        box(numbers, pane, gap=0),
        box(
            wide(label("UTF-8     LF", "codehint")),
            label("Spaces: 2", "codehint"),
            cls="codefoot",
        ),
        gap=0,
        cls="darkscene",
    )


CONTENT = [
    (
        "document",
        "周六早上坐高铁到杭州。放下行李，沿着湖边慢慢走。\n\n第一站，|\n\n\n下午去龙井村喝茶，傍晚看日落。",
        "xihu",
    ),
    ("conversation", "我们|", "zaoshang"),
    (
        "editor",
        'export const trip = {\n  city: "杭州",\n  days: 2,\n}\n\n// 获取目的地的|\n\n\nasync function getForecast(city: string) {\n  return await weather.fetch(city)\n}',
        "tianqi",
    ),
]


class Scenes:
    def __init__(self, w):
        self.w = w
        self.current = self.pending = None
        self.chinese = True
        self.overlay = Gtk.Overlay()
        self.overlay.set_size_request(337, 244)
        self.overlay.set_overflow(Gtk.Overflow.HIDDEN)
        self.stack = Gtk.Stack()
        self.stack.set_hhomogeneous(False)
        self.stack.set_vhomogeneous(False)
        self.overlay.set_child(self.stack)
        self.editors = []
        self.tabs = box(cls="switches", gap=3)
        self.tabs.set_homogeneous(True)
        self.buttons = []
        for i, (name, info) in enumerate(zip(["文档", "聊天", "代码"], CONTENT)):
            e = Editor(self, *info)
            self.editors.append(e)
            child = doc(e) if i == 0 else chat(e, self) if i == 1 else code(e)
            self.stack.add_named(child, str(i))
            button = btn(name, lambda j=i: self.show(j), "mode")
            self.buttons.append(button)
            self.tabs.append(button)
        self.surface = Surface()
        self.surface.set_cursor_from_name("pointer")
        self.overlay.add_overlay(self.surface)
        self.show(0, True)
        self.geometry = None
        self.lang = btn("中", self.toggle, "lang")
        self.lang.set_tooltip_text("切换中英文输入")
        GLib.timeout_add(32, self.tick)

    def show(self, i, init=False):
        self.index = i
        self.pending = None
        self.current = self.editors[i]
        for j, button in enumerate(self.buttons):
            button.set_css_classes(["mode", "on"] if i == j else ["mode"])
        self.stack.set_visible_child_name(str(i))
        self.surface.set_visible(False)
        if not init:
            if not self.chinese:
                self.toggle()
            self.current.view.grab_focus()
            self.current.refresh()

    def toggle(self):
        self.chinese = not self.chinese
        self.lang.set_label("中" if self.chinese else "英")
        if self.current.raw:
            self.current.compose("")
        self.current.view.grab_focus()

    def reset(self, blank=False):
        if not self.chinese:
            self.toggle()
        self.pending = None
        self.current.reset(blank)
        if self.index == 1 and not blank:
            self.start_chat()
        self.current.view.grab_focus()
        self.current.refresh()

    def post(self):
        if self.index != 1:
            return
        e = self.current
        if e.raw:
            if not self.w.ready or not self.w.words:
                return
            self.w.choose(self.w.selected)
        msg = e.text().strip()
        if msg:
            self.bubble(msg[:500], True)
            self.reset(True)

            def down():
                adj = self.history.get_vadjustment()
                adj.set_value(adj.get_upper())
                return False

            GLib.timeout_add(40, down)

    def settled(self, ticket):
        if self.pending is not None:
            seq, i, keys = self.pending
            self.pending = None
            if seq == ticket:
                self.w.choose(i)
                for key in keys:
                    if self.pending:
                        self.pending[2].append(key)
                    else:
                        self.current.input(key)

    def tick(self, *_):
        w = self.w
        e = self.current
        if w.closed:
            return False
        if not w.art or not e.raw or not w.words or not e.view.get_mapped():
            self.surface.set_visible(False)
            return True
        if not w.ready:
            return True
        rect = e.view.get_iter_location(e.at(e.start))
        x, y = e.view.buffer_to_window_coords(Gtk.TextWindowType.WIDGET, rect.x, rect.y)
        coords = e.view.translate_coordinates(self.overlay, x, y)
        if not coords:
            return True
        if y + rect.height < 2 or y >= e.view.get_height():
            self.surface.set_visible(False)
            return True
        x, y = coords[-2:]
        height = max(rect.height, 20)
        width = self.overlay.get_width()
        full = self.overlay.get_height()
        above = y - 6
        below = full - y - height - 6
        a = w.art["width"]
        b = w.art["height"]
        zoom = max(0.05, min(1, (width - 16) / a, (max(above, below) - 6) / b))
        pw, ph = round(a * zoom), round(b * zoom)
        px = round(min(max(x, 8), width - pw - 8))
        # Keep the lower chat composer clear for multiline text and Send.
        prefer_above = self.index == 1 and above >= ph + 4
        py = round(
            y + height + 5 if below >= ph + 4 and not prefer_above else y - ph - 5
        )
        geom = (px, py, pw, ph)
        if self.geometry != geom:
            self.geometry = geom
            self.surface.set_size_request(pw, ph)
            self.surface.set_margin_start(max(0, px))
            self.surface.set_margin_top(max(0, py))
            self.w.dimensions(zoom)
        self.surface.set_visible(True)
        return True
