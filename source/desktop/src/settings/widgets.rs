use super::*;
pub fn c(v: u32) -> Color {
    Color::srgb(v)
}
pub fn label(t: &str, color: u32) -> El {
    text(t.to_owned())
        .font(TextStyle::new(14., 400.).lh(22.))
        .color(c(color))
}
pub fn hint(t: &str) -> El {
    label(t, 0xaaaaaa)
}
pub fn section(t: &str) -> El {
    row().w_full().h(46.).center_y().child(hint(tr(t)))
}
pub fn bar() -> El {
    row().gap(9.).center_y()
}
pub fn spacer() -> El {
    el().grow(1.)
}
pub fn line_h(title: &str, widget: El, height: f32) -> El {
    col()
        .w_full()
        .min_h(height)
        .child(
            row()
                .w_full()
                .h(height - 1.)
                .center_y()
                .gap(14.)
                .child(
                    text(title.to_string())
                        .font(TextStyle::new(15., 400.).lh(23.))
                        .color(c(0xededeb))
                        .min_w(0.)
                        .shrink()
                        .truncate()
                        .grow(1.),
                )
                .child(widget),
        )
        .child(el().w_full().h(1.).fill(c(0x222222)))
}
pub fn line(title: &str, widget: El) -> El {
    line_h(tr(title), widget, 69.)
}
pub fn compact(title: &str, widget: El) -> El {
    data_row(tr(title), widget)
}
pub fn data_row(title: &str, widget: El) -> El {
    line_h(title, widget, 50.)
}
pub fn nav(title: &'static str, icon: &str, i: usize, sel: bool) -> El {
    let title = tr(title);
    let color = if sel { 0xffffff } else { 0xaaaaaa };
    row()
        .key(format!("nav{i}"))
        .w_full()
        .h(44.)
        .center_y()
        .px(15.)
        .gap(14.)
        .role("button")
        .label(title)
        .focusable(true)
        .radius(8.)
        .fill(c(if sel { 0x252525 } else { 0x0c0c0c }))
        .hover(c(if sel { 0x252525 } else { 0x191919 }))
        .cursor(Cursor::Pointer)
        .child(glyph(icon, 18., c(0xbbbbbb)))
        .child(label(title, color))
        .on_press(move |s: &mut State| s.page(i))
}
#[cfg(not(windows))]
pub fn win_button(id: &'static str, title: &str, action: fn(&mut Tx)) -> El {
    let title = tr(title);
    el().key(id)
        .role("button")
        .label(title.to_owned())
        .size(23., 23.)
        .radius(12.)
        .center()
        .cursor(Cursor::Pointer)
        .fill(c(0x1b1b1b))
        .hover(c(if id == "close" { 0x683532 } else { 0x333333 }))
        .child(glyph(id, 14., c(0xcdcdcd)))
        .on_press(move |_: &mut State, tx: &mut Tx| action(tx))
}
pub fn btn(title: &str, cb: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    button(title, false, cb)
}
pub fn primary(title: &str, cb: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    button(title, true, cb)
}
fn button(title: &str, primary: bool, cb: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    let title = tr(title);
    row()
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .h(36.)
        .px(13.)
        .radius(8.)
        .center()
        .cursor(Cursor::Pointer)
        .fill(c(if primary { 0xf1f1ee } else { 0x1c1c1c }))
        .hover(c(if primary { 0xdbdbd9 } else { 0x282828 }))
        .press(c(0x505050))
        .border(1., c(if primary { 0xf1f1ee } else { 0x343434 }))
        .child(label(title, if primary { 0x111111 } else { 0xe4e4e4 }))
        .on_press(cb)
}
pub fn toggle(key: &str, enabled: bool, on: bool, act: impl Fn(&mut State) + 'static) -> El {
    let name = match key {
        "show" => "显示序号",
        "enabled" => "AI 管理（MCP 和 CLI）",
        _ => REG["settings"][key]["title"]
            .as_str()
            .or_else(|| REG["permissions"][key].as_str())
            .unwrap_or(key),
    };
    let track = el()
        .key(key.to_owned())
        .label(tr(name).to_owned())
        .role("switch")
        .checked(on)
        .focusable(enabled)
        .size(37., 21.)
        .radius(11.)
        .fill(c(if on { 0xf1f1ee } else { 0x444444 }))
        .child(
            el().key("knob")
                .absolute(if on { 19. } else { 3. }, 3.)
                .size(15., 15.)
                .radius(8.)
                .fill(c(if on { 0x121212 } else { 0xc9c9c9 })),
        );
    if enabled {
        track.cursor(Cursor::Pointer).on_press(act)
    } else {
        track.opacity(0.4)
    }
}
pub fn pairs(values: &[(&str, &str)]) -> Items {
    values
        .iter()
        .map(|(x, y)| (x.to_string(), tr(y).to_string()))
        .collect()
}
pub fn labeled_dropdown(key: &str, selected: &str) -> El {
    let spec = &REG["settings"][key];
    let items = spec["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            let id = v.as_str().unwrap();
            (
                id.to_owned(),
                tr(spec["labels"][id].as_str().unwrap()).to_owned(),
            )
        })
        .collect();
    dropdown(key, selected, items)
}
pub fn dropdown(key: &str, selected: &str, items: Items) -> El {
    let (key, selected) = (key.to_string(), selected.to_string());
    let cursor = items.iter().position(|(v, _)| *v == selected).unwrap_or(0);
    let title = items
        .get(cursor)
        .map(|(_, label)| label.as_str())
        .unwrap_or("—");
    row()
        .key(key.clone())
        .role("combobox")
        .label(title.to_string())
        .focusable(true)
        .cursor(Cursor::Pointer)
        .h(34.)
        .min_w(138.)
        .max_w(246.)
        .px(12.)
        .gap(10.)
        .center_y()
        .radius(8.)
        .border(1., c(0x343434))
        .fill(c(0x1c1c1c))
        .hover(c(0x282828))
        .child(
            label(title, 0xe4e4e4)
                .grow(1.)
                .shrink()
                .min_w(0.)
                .truncate(),
        )
        .child(glyph("down", 15., c(0xcccccc)))
        .on_press(move |s: &mut State| {
            s.menu = Some(Menu {
                key: key.clone(),
                items: items.clone(),
                selected: selected.clone(),
                cursor,
                wheel: wheel::Wheel::for_setting(&key),
            });
            s.load_preview();
        })
}
pub fn menu_view(menu: &Menu, h: f32) -> El {
    if let Some(wheel) = &menu.wheel {
        return wheel.view(menu);
    }
    let height = (menu.items.len() as f32 * 35. + 12.).min(h * 0.56);
    let mut list = col()
        .key("menu")
        .role("listbox")
        .w(226.)
        .h(height)
        .padding(6.)
        .radius(10.)
        .fill(c(0x1b1b1b))
        .border(1., c(0x393939))
        .shadow(6., 22., Color::BLACK.alpha(0.55))
        .anchored_fit(menu.key.clone(), rune::Side::Bottom, rune::Align::End, 4.)
        .modal(true, |s: &mut State| s.menu = None);
    let mut content = col()
        .key("choices")
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec::default());
    for (i, (id, title)) in menu.items.iter().enumerate() {
        let id = id.clone();
        let mut item = row()
            .key(format!("choice{i}"))
            .w_full()
            .h(35.)
            .min_h(35.)
            .center_y()
            .px(10.)
            .gap(5.)
            .radius(6.)
            .cursor(Cursor::Pointer)
            .role("option")
            .label(title.clone())
            .focusable(true)
            .fill(c(if i == menu.cursor { 0x313131 } else { 0x1b1b1b }))
            .hover(c(0x393939))
            .child(
                label(title, 0xeeeeee)
                    .grow(1.)
                    .min_w(0.)
                    .shrink()
                    .truncate(),
            );
        if id == menu.selected {
            item = item.child(glyph("tick", 16., Color::WHITE));
        }
        content = content
            .child(item.on_press(move |s: &mut State, tx: &mut Tx| s.choose(id.clone(), tx)));
    }
    list = list.child(content);
    list
}
pub fn field(
    key: &'static str,
    edit: &TextEdit,
    placeholder: &str,
    multi: bool,
    get: fn(&mut State) -> &mut TextEdit,
) -> El {
    let placeholder = tr(placeholder);
    let input = text_input(edit, TextStyle::new(15., 400.).lh(23.))
        .key(key)
        .w_full()
        .min_w(0.)
        .shrink()
        .color(c(0xededed))
        .label(if multi && key == "vocab" {
            tr("简拼与英文写法").to_owned()
        } else {
            placeholder.to_owned()
        })
        .placeholder(placeholder.to_owned(), c(0x888888))
        .on_edit(get);
    let inner = if multi {
        col()
            .key("multiscroll")
            .grow(1.)
            .min_h(0.)
            .scroll(ScrollSpec::default())
            .child(input.wrap())
    } else {
        input.single_line()
    };
    col()
        .h(if key == "phrase-body" {
            148.
        } else if multi {
            228.
        } else {
            38.
        })
        .min_w(0.)
        .px(11.)
        .py(6.)
        .center_y()
        .radius(8.)
        .border(1., c(0x383838))
        .fill(c(0x111111))
        .child(inner)
}
