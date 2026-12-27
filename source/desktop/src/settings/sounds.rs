use super::*;
use inkflow_sound::{EVENTS, Event};
use rune::{Drag, Phase};

impl State {
    fn volume(&self, key: &'static str, width: f32) -> El {
        let value = self
            .volume_drag
            .filter(|(k, _)| *k == key)
            .map(|(_, v)| v)
            .unwrap_or_else(|| self.p["settings"][key].as_i64().unwrap());
        let travel = width - 14.;
        let x = travel * value as f32 / 100.;
        let track = el()
            .key(key)
            .size(width, 32.)
            .role("slider")
            .label(tr(REG["settings"][key]["title"].as_str().unwrap()))
            .range_value(value as f64, 0., 100.)
            .range_step(1.)
            .focusable(true)
            .focus_ring(1., 2., c(0xbababa))
            .cursor(Cursor::Pointer)
            .hover_group()
            .child(
                el().absolute(7., 14.)
                    .size(travel, 4.)
                    .radius(2.)
                    .fill(c(0x414141)),
            )
            .child(
                el().absolute(7., 14.)
                    .size(x, 4.)
                    .radius(2.)
                    .fill(c(0xe9c2a5)),
            )
            .child(
                el().absolute(x, 9.)
                    .size(14., 14.)
                    .radius(7.)
                    .fill(c(0xefefed))
                    .group_fill(Color::WHITE)
                    .group_scale(1.12),
            )
            .on_drag(move |s: &mut State, d: &mut Drag, tx: &mut Tx| {
                let n = ((d.x - 7.) * 100. / travel).round().clamp(0., 100.) as i64;
                match d.phase {
                    Phase::Down | Phase::Move => {
                        tx.instant();
                        s.volume_drag = Some((key, n));
                    }
                    Phase::Up => {
                        s.volume_drag = None;
                        if !d.cancelled() && s.p["settings"][key] != n {
                            s.set(key, json!(n));
                        }
                    }
                }
            })
            .on_step(move |s: &mut State, step, _| {
                s.set(key, json!((value + i64::from(step)).clamp(0, 100)))
            })
            .on_key(move |s: &mut State, ev: &KeyEvent, _| {
                let next = match ev.key {
                    Key::Left | Key::Down => value - 1,
                    Key::Right | Key::Up => value + 1,
                    Key::Home => 0,
                    Key::End => 100,
                    _ => return false,
                };
                s.set(key, json!(next.clamp(0, 100)));
                true
            });
        bar()
            .child(track)
            .child(label(&format!("{value}%"), 0xbdbdbd).w(44.))
    }
    fn preview(&mut self, event: Event, volume: &str) {
        let settings = &self.p["settings"];
        if settings["sound_volume"] == 0 || settings[volume] == 0 {
            self.note("音量为 0，调高后可以试听");
            return;
        }
        let config = inkflow_desktop::sound_config(settings);
        self.player.play(config, event, true);
    }
    pub(super) fn sounds(&self, mut body: El) -> El {
        let settings = &self.p["settings"];
        let pack = settings["sound_pack"].as_str().unwrap();
        let spec = &REG["settings"]["sound_pack"];
        let choices = spec["enum"]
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
        body = body
            .child(compact("启用打字音效", self.switch("sound_enabled")))
            .child(compact("音效包", dropdown("sound_pack", pack, choices)))
            .child(compact("总音量", self.volume("sound_volume", 253.)))
            .child(section("按操作设置"));
        for (event, key, volume) in EVENTS {
            let title = REG["settings"][key]["title"].as_str().unwrap();
            let preview = bar()
                .key(format!("preview-{key}"))
                .h(30.)
                .px(10.)
                .gap(5.)
                .radius(8.)
                .fill(c(0x212121))
                .hover(c(0x303030))
                .press(c(0x414141))
                .cursor(Cursor::Pointer)
                .focusable(true)
                .role("button")
                .label(message("试听{}", &[&tr(title)]))
                .child(glyph("play", 13., c(0xf0c6a7)))
                .child(label(tr("试听"), 0xe6e6e6))
                .on_press(move |s: &mut State| s.preview(event, volume));
            let controls = bar()
                .gap(18.)
                .child(self.volume(volume, 150.))
                .child(preview)
                .child(self.switch(key));
            body = body.child(compact(title, controls));
        }
        body
    }
}
