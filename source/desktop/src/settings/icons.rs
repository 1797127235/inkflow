use rune::{Color, El, Icon, icon};
static MARK: Icon = Icon::svg("mark", include_str!("../../../../app/assets/inkflow.svg"));
pub fn glyph(name: &str, size: f32, color: Color) -> El {
    let img: &'static Icon = match name {
        "edit" => &Icon {
            name: "edit",
            view: 24.,
            body: r#"<path d="M4 16 16.5 3.5a2.83 2.83 0 0 1 4 4L8 20l-5 1 1-5Zm10-10 4 4" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        "mic" => &Icon {
            name: "mic",
            view: 24.,
            body: r#"<g fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"><rect x="8.5" y="2" width="7" height="12.5" rx="3.5"/><path d="M5 10.5a7 7 0 0 0 14 0M12 17.5V22M9 22h6"/></g>"#,
        },
        "phrase" => &Icon {
            name: "phrase",
            view: 24.,
            body: r#"<path d="M5 4h14q2 0 2 2v10q0 2-2 2h-9l-5 3v-3q-2 0-2-2V6q0-2 2-2ZM7 9h10M7 13h6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>"#,
        },
        "connect" => &Icon {
            name: "connect",
            view: 24.,
            body: r#"<path d="M9.5 13.5a4.5 4.5 0 0 0 6.36 0l4-4a4.5 4.5 0 0 0-6.36-6.36L11.4 5.3M14.5 10.5a4.5 4.5 0 0 0-6.36 0l-4 4a4.5 4.5 0 0 0 6.36 6.36l2.1-2.16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "tune" => &Icon {
            name: "tune",
            view: 24.,
            body: r#"<path d="M4 6h7m6 0h3M4 18h2m6 0h8M14 3a3 3 0 1 0 .01 6A3 3 0 0 0 14 3M9 15a3 3 0 1 0 .01 6A3 3 0 0 0 9 15" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "keyboard" => &Icon {
            name: "keyboard",
            view: 24.,
            body: r#"<path d="M4 5h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2ZM6 9h.2M10 9h.2M14 9h.2M18 9h.2M6 12h.2M10 12h.2M14 12h.2M18 12h.2M8 15h8" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "book" => &Icon {
            name: "book",
            view: 24.,
            body: r#"<path d="M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14M5 9h3M16 9h3" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "waveform" => &Icon {
            name: "waveform",
            view: 36.,
            body: r##"<rect width="36" height="36" rx="9" fill="#44342f"/>
<path d="M6 16v4m4-9v14m4-18v22m4-15v8m4-12v16m4-13v10m4-7v4" stroke="#ffcba7" stroke-width="2.3" stroke-linecap="round"/>"##,
        },
        "play" => &Icon {
            name: "play",
            view: 16.,
            body: r#"<path d="M4 2.7Q4 1.7 5 2.3L13 7.3Q14 8 13 8.7L5 13.7Q4 14.3 4 13.3Z" fill="currentColor"/>"#,
        },
        "landscape" => &Icon {
            name: "landscape",
            view: 36.,
            body: r##"<rect width="36" height="36" rx="9" fill="#36383e"/>
<circle cx="24" cy="11" r="5" fill="#fff1d1"/>
<path d="M0 22 9 12Q10 11 11 12L23 24 30 18 36 22V27Q36 36 27 36H9Q0 36 0 27Z" fill="#878892"/>
<path d="M0 26 8 21Q10 20 12 21L22 26 36 20V27Q36 36 27 36H9Q0 36 0 27Z" fill="#555861"/>
<path d="M3 33Q9 32 16 28T36 24V27Q36 36 27 36H9Q5 36 3 33Z" fill="#24262c"/>"##,
        },
        "look" => &Icon {
            name: "look",
            view: 24.,
            body: r#"<path d="M4 3h16q1 0 1 1v16q0 1-1 1H4q-1 0-1-1V4q0-1 1-1Zm0 14 5-6 4 4 3-3 5 5M16 6a1.4 1.4 0 1 0 .1 2.8A1.4 1.4 0 0 0 16 6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "shield" => &Icon {
            name: "shield",
            view: 24.,
            body: r#"<path d="M12 2 3 6v5c0 5 5 9 9 11 4-2 9-6 9-11V6ZM8.5 12l2.5 2.5 5-5" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "help" => &Icon {
            name: "help",
            view: 24.,
            body: r#"<path d="M12 2a10 10 0 1 0 .01 20A10 10 0 0 0 12 2M9 9a3 3 0 0 1 6 0c0 2-3 2-3 5m0 3h.01" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "reset" => &Icon {
            name: "reset",
            view: 24.,
            body: r#"<path d="M4 4v6h6M4 10a8.5 8.5 0 1 1 .6 6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "down" => &Icon {
            name: "down",
            view: 24.,
            body: r#"<path d="M7 10l5 5 5-5" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "next" => &Icon {
            name: "next",
            view: 24.,
            body: r#"<path d="M9 6l6 6-6 6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "back" => &Icon {
            name: "back",
            view: 24.,
            body: r#"<path d="M15 6l-6 6 6 6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "close" => &Icon {
            name: "close",
            view: 24.,
            body: r#"<path d="M6 6l12 12M6 18L18 6" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "maximize" => &Icon {
            name: "maximize",
            view: 24.,
            body: r#"<path d="M6 6h12v12H6z" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "minimize" => &Icon {
            name: "minimize",
            view: 24.,
            body: r#"<path d="M5 12h14" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        "tick" => &Icon {
            name: "tick",
            view: 24.,
            body: r#"<path d="M5 12l4 4 10-10" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round" stroke-linecap="round"/>"#,
        },
        _ => &MARK,
    };
    icon(img, size).color(color)
}
