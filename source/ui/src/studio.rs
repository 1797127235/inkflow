// The editor uses a different process from the live compositor. Each request is one
// JSON line. The reply is a JSON line followed by tightly packed premultiplied RGBA.
use crate::theme::Bundle;
use inkflow_panel::join::{Activity, MAX_CANDIDATES, Page, Panel, W};
use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};

struct Studio {
    activity: Activity,
    panel: Option<(Bundle, Panel)>,
    target: Option<(usize, Offscreen)>,
    renderer: Renderer,
    gpu: Gpu,
}
impl Studio {
    fn render(&mut self, v: &Value) -> Result<(Value, Vec<u8>), String> {
        let words = v["words"]
            .as_array()
            .filter(|ws| (1..=MAX_CANDIDATES).contains(&ws.len()))
            .ok_or("E_WORDS")?
            .iter()
            .map(|w| {
                w.as_str()
                    .filter(|s| s.len() <= 2000)
                    .map(String::from)
                    .ok_or("E_LABEL")
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut page = Page {
            activity: "idle",
            words,
            selected: v["selected"].as_u64().unwrap_or(0) as usize,
            seq: 0,
            page: v["page"].as_u64().unwrap_or(1) as usize,
            raw: v["raw"].as_str().unwrap_or("").to_string(),
        };
        if let Some(f) = v.get("files") {
            let new = Bundle::draft(f)?;
            if self.panel.as_ref().is_none_or(|(last, _)| *last != new) {
                let mut p = new.compile(Some(&page))?;
                crate::theme::verify(&mut p)?;
                self.panel = Some((new, p));
                self.activity = Activity::default();
            }
        }
        let (_, panel) = self.panel.as_mut().ok_or("E_NO_THEME")?;
        let now = v["time"].as_f64().unwrap_or(0.);
        page.activity = self.activity.observe(&page, now);
        let map = panel.present(&page, now)?;
        let (w, h) = (map.width, map.height);
        if self.target.as_ref().is_none_or(|(prev, _)| *prev != h) {
            self.target = Some((h, Offscreen::new(&self.gpu.device, W as u32, h as u32)));
        }
        let target = &self.target.as_ref().unwrap().1;
        panel.draw(&self.gpu, &mut self.renderer, target);
        let mut pixels = target.read(&self.gpu.device);
        for y in 0..h {
            pixels.copy_within(y * W * 4..(y * W + w) * 4, y * w * 4);
        }
        pixels.truncate(w * h * 4);
        Ok((
            json!({"width":w,"height":h,"bands":map.bands,"fps":panel.cfg.fps}),
            pixels,
        ))
    }
}
pub fn run() {
    let gpu = Gpu::headless();
    let renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let mut studio = Studio {
        activity: Activity::default(),
        gpu,
        renderer,
        panel: None,
        target: None,
    };
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        let result = serde_json::from_str::<Value>(&line)
            .map_err(|_| "E_JSON".to_owned())
            .and_then(|v| studio.render(&v));
        let (info, data) = result.unwrap_or_else(|error| {
            studio.panel = None;
            (
                json!({"error":error.chars().take(600).collect::<String>()}),
                vec![],
            )
        });
        if writeln!(out, "{info}")
            .and_then(|_| out.write_all(&data))
            .and_then(|_| out.flush())
            .is_err()
        {
            break;
        }
    }
}
