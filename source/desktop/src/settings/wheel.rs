//! Two modal wheels. The cursor is transient until the user confirms it.
use super::*;
use rune::{Curve, Easing, Pixels, WheelEvent};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Wheel {
    // Unwrapped position keeps row identities stable across the last/first seam.
    position: i64,
    fraction: f32,
    last_scroll: f64,
    audition: Option<(f64, u8)>,
    previews: Option<Previews>,
}

#[derive(Default)]
struct Previews {
    generation: u128,
    loading: bool,
    frames: HashMap<usize, Option<Pixels>>,
}

fn offset(index: usize, distance: i64, len: usize) -> usize {
    (index as i64 + distance).rem_euclid(len as i64) as usize
}

impl Wheel {
    pub(super) fn for_setting(key: &str) -> Option<Self> {
        match key {
            "sound_pack" => Some(Self::default()),
            "style" => Some(Self {
                previews: Some(Previews {
                    generation: timestamp(),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            _ => None,
        }
    }

    fn scroll(&mut self, event: WheelEvent, now: f64) -> i64 {
        // Rune reports content motion. A downward wheel selects the next row.
        let delta = -event.ticks.unwrap_or(event.dy / 48.);
        if event.cancelled || !delta.is_finite() {
            self.fraction = 0.;
            return 0;
        }
        if now - self.last_scroll > 0.22 || delta * self.fraction < 0. {
            self.fraction = 0.;
        }
        self.last_scroll = now;
        self.fraction += delta;
        let rows = self.fraction.trunc();
        self.fraction -= rows;
        rows.clamp(-3., 3.) as i64
    }

    pub(super) fn view(&self, menu: &Menu) -> El {
        let theme = self.previews.is_some();
        let (width, height) = if theme { (570., 440.) } else { (356., 212.) };
        let frame = |index| self.previews.as_ref()?.frames.get(&index)?.as_ref();
        let tall = frame(menu.cursor).is_some_and(|p| p.size().1 > 112);
        let step = if tall {
            184.
        } else if theme {
            138.
        } else {
            62.
        };
        let motion = Curve::tween_proportional(0.16, Easing::EASE_OUT);
        let list = el()
            .key("picker")
            .role("listbox")
            .label(menu.items[menu.cursor].1.clone())
            .size(width, height)
            .fill(c(0x191919))
            .radius(18.)
            .border(1., c(0x353535))
            .shadow(10., 32., Color::BLACK.alpha(0.45))
            .hit();
        let mut strip = el().size(width, height).clip_fade(0., 34., 0., 34.);
        for d in -2i64..=2 {
            let index = offset(menu.cursor, d, menu.items.len());
            let title = &menu.items[index].1;
            let active = d == 0;
            let row_h = if tall {
                if active { 288. } else { 80. }
            } else {
                step
            };
            let y = (height - row_h) / 2. + d as f32 * step;
            let mut item = col()
                .key(format!("pick-{}", self.position + d))
                .absolute(0., y)
                .size(width, row_h)
                .center()
                .gap(10.)
                .frame_motion(motion)
                .scale(if active { 1. } else { 0.84 })
                .scale_motion(motion)
                .opacity(match d.abs() {
                    0 => 1.,
                    1 => 0.38,
                    _ => 0.,
                })
                .opacity_motion(motion);
            if theme && let Some(image) = frame(index) {
                let (w, h) = image.size();
                let limit = if tall && active {
                    246.
                } else if tall {
                    48.
                } else {
                    98.
                };
                let scale = (492. / w as f32).min(limit / h as f32).min(1.);
                item = item.child(el().pixels(image).size(w as f32 * scale, h as f32 * scale));
            }
            item = item.child(
                text(title.clone())
                    .font(TextStyle::new(if theme { 16. } else { 23. }, 500.))
                    .max_w(width - 44.)
                    .truncate()
                    .color(c(0xf5f5f5)),
            );
            if d.abs() <= 1 {
                item = item
                    .role("option")
                    .label(title.clone())
                    .a11y_selected(active)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        if active {
                            s.confirm_wheel(tx);
                        } else {
                            s.turn_wheel(d, tx);
                        }
                    });
            }
            strip = strip.child(item);
        }
        // The pointer is typically still above the trigger when the first
        // notch arrives. Capture the entire window, including the backdrop.
        el().key("wheel-overlay")
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .center()
            .modal(true, |s: &mut State| s.menu = None)
            .on_wheel(|s: &mut State, event, tx| {
                if let Some(w) = s.menu.as_mut().and_then(|m| m.wheel.as_mut()) {
                    let delta = w.scroll(event, tx.clock());
                    s.turn_wheel(delta, tx);
                }
                true
            })
            .child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .fill(Color::BLACK.alpha(0.54))
                    .on_press(|s: &mut State| s.menu = None),
            )
            .child(list.child(strip))
    }
}

impl State {
    pub(super) fn wheel_key(&mut self, key: &Key, tx: &mut Tx) -> bool {
        match key {
            Key::Up | Key::Left => self.turn_wheel(-1, tx),
            Key::Down | Key::Right => self.turn_wheel(1, tx),
            Key::Escape => self.menu = None,
            Key::Enter => self.confirm_wheel(tx),
            _ => return false,
        }
        true
    }

    fn confirm_wheel(&mut self, tx: &mut Tx) {
        let Some(menu) = self.menu.as_ref() else {
            return;
        };
        let value = menu.items[menu.cursor].0.clone();
        if value == menu.selected {
            self.menu = None;
        } else {
            self.choose(value, tx);
        }
    }

    fn turn_wheel(&mut self, delta: i64, tx: &mut Tx) {
        let Some(menu) = self.menu.as_mut() else {
            return;
        };
        let Some(w) = menu.wheel.as_mut() else { return };
        let next = offset(menu.cursor, delta, menu.items.len());
        if next == menu.cursor {
            return;
        }
        menu.cursor = next;
        w.position += delta;
        tx.animated();
        if w.previews.is_none() {
            w.audition = Some((tx.clock() + 0.12, 3));
        }
        self.load_preview();
    }

    // At most one isolated renderer at a time. On completion, look at the
    // current cursor again so fast scrolling doesn't queue offscreen work.
    pub(super) fn load_preview(&mut self) {
        let Some(menu) = &mut self.menu else { return };
        let Some(cache) = menu.wheel.as_mut().and_then(|w| w.previews.as_mut()) else {
            return;
        };
        if cache.loading {
            return;
        }
        let Some(index) = [0, 1, -1, 2, -2]
            .into_iter()
            .map(|d| offset(menu.cursor, d, menu.items.len()))
            .find(|i| !cache.frames.contains_key(i))
        else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        cache.loading = true;
        let generation = cache.generation;
        let id = menu.items[index].0.clone();
        let db = self.db.clone();
        let (size, numbers) = (self.size, self.numbers);
        std::thread::spawn(move || {
            let files = match id.strip_prefix('@') {
                Some(mode) => db.style(mode, size, numbers),
                None => db.files(&id),
            };
            let frame = files.and_then(|files| db.thumbnail(&files)).ok();
            handle.update(move |s, _| {
                let Some(cache) = s
                    .menu
                    .as_mut()
                    .and_then(|m| m.wheel.as_mut())
                    .and_then(|w| w.previews.as_mut())
                else {
                    return;
                };
                if generation != cache.generation {
                    return;
                }
                cache.frames.insert(
                    index,
                    frame.map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba)),
                );
                cache.loading = false;
                s.load_preview();
            });
        });
    }
}

pub(super) fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    let Some(menu) = &mut s.menu else {
        return false;
    };
    let Some(wheel) = menu.wheel.as_mut() else {
        return false;
    };
    let Some((due, left)) = wheel.audition else {
        return false;
    };
    if now < due {
        tx.wake_at(due);
        return false;
    }
    let mut sound = inkflow_desktop::sound_config(&s.p["settings"]);
    sound.set("sound_pack", &menu.items[menu.cursor].0);
    s.player.play(sound, inkflow_sound::Event::Typing, true);
    wheel.audition = (left > 1).then_some((now + 0.115, left - 1));
    if let Some((next, _)) = wheel.audition {
        tx.wake_at(next);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_and_accumulate_high_resolution_wheel_input() {
        assert_eq!(offset(0, -1, 4), 3);
        assert_eq!(offset(3, 1, 4), 0);
        let mut wheel = Wheel::default();
        let mut event = WheelEvent::default();
        event.ticks = Some(-1.);
        assert_eq!(wheel.scroll(event, 0.), 1);
        event.ticks = Some(0.5);
        assert_eq!(wheel.scroll(event, 0.1), 0);
        assert_eq!(wheel.scroll(event, 0.2), -1);
        event.ticks = None;
        event.dy = -24.;
        assert_eq!(wheel.scroll(event, 0.3), 0);
        assert_eq!(wheel.scroll(event, 1.), 0);
        assert_eq!(wheel.scroll(event, 1.1), 1);
    }
}
