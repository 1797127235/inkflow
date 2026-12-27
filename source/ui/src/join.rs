// InkFlow UI SDK v2. A theme gets logical metrics, preedit and page-local tokens.
// The native host retains candidate labels, selection IDs and the original words.
use rune::{Cx, Env, Runtime, TextStyle};
use rune_psychoscript::{Data, HostNode, Script, Sources};
use rune_shape::{Area, FillRule, Shape};
use std::{cell::RefCell, rc::Rc, time::Duration};
pub const W: usize = 1152;
pub const H: usize = 384;
pub const SLOT: usize = W * H * 4 + 4096;
const MARKERS: [&str; 9] = [
    "ime.a", "ime.b", "ime.c", "ime.d", "ime.e", "ime.f", "ime.g", "ime.h", "ime.i",
];

pub const COMMIT_BYTES: usize = 64 * 64 * 4;

// Track input changes per composition, never in the shared Windows renderer.
// Repainting a page must not restart its activity timeout.
#[derive(Default)]
pub struct Activity {
    previous: Option<(String, usize, usize, usize)>,
    until: f64,
    selecting: bool,
}

impl Activity {
    pub fn observe(&mut self, page: &Page, now: f64) -> &'static str {
        let kind = match &self.previous {
            Some((raw, number, selected, count)) if raw == &page.raw => {
                (*number != page.page || *selected != page.selected || *count != page.words.len())
                    .then_some(true)
            }
            _ => Some(false),
        };
        if let Some(selecting) = kind {
            self.previous = Some((page.raw.clone(), page.page, page.selected, page.words.len()));
            self.selecting = selecting;
            self.until = now + if selecting { 0.82 } else { 0.65 };
        }
        if now >= self.until {
            "idle"
        } else if self.selecting {
            "selecting"
        } else {
            "typing"
        }
    }
}

#[derive(Clone)]
pub struct Page {
    pub seq: u32,
    pub activity: &'static str,
    pub raw: String,
    pub selected: usize,
    pub page: usize,
    pub words: Vec<String>,
}
impl Page {
    pub fn sample() -> Self {
        Self {
            seq: 0,
            activity: "idle",
            raw: "shurufa".into(),
            selected: 0,
            page: 1,
            words: ["输入法", "输入法软件", "输入法论坛", "输入法匠", "输入"]
                .map(String::from)
                .to_vec(),
        }
    }
}
#[derive(Clone)]
pub struct Config {
    pub height: usize,
    pub size: f32,
    pub weight: f32,
    pub limit: usize,
    pub max_text_width: f32,
    pub long_lead: Option<bool>,
    pub center: bool,
    pub fps: u32,
    pub font: rune::Family,
    pub tracking: f32,
}
#[derive(Clone)]
struct Label {
    text: String,
    w: f32,
    h: f32,
    baseline: f32,
    num_w: f32,
}
impl Config {
    fn style(&self) -> TextStyle {
        TextStyle::new(self.size, self.weight)
            .family(self.font)
            .tracking(self.tracking)
    }
    fn label(&self, word: &str, i: usize) -> Label {
        // Only shorten the measured label. The engine's candidate and its revision
        // remain untouched, even if a wide font takes the row over its budget.
        let count = word.chars().count();
        // Measure the full candidate once. In expanded pages a tight width
        // can hide most of a long sentence. Bound the number of Rune shaping
        // passes by searching the prefix that fits, keeping the commit intact.
        let measure = |limit: usize| {
            let text = if count > limit {
                word.chars()
                    .take(limit.saturating_sub(1))
                    .collect::<String>()
                    + "…"
            } else {
                word.to_owned()
            };
            let (w, h) = rune_text::measure(&text, &[], self.style(), None);
            (text, w, h)
        };
        let cap = count.min(self.limit);
        let mut best = measure(cap);
        if best.1 > self.max_text_width && cap > 2 {
            let (mut lo, mut hi) = (2, cap);
            best = measure(lo);
            while hi - lo > 1 {
                let middle = (lo + hi) / 2;
                let attempt = measure(middle);
                if attempt.1 <= self.max_text_width {
                    lo = middle;
                    best = attempt;
                } else {
                    hi = middle;
                }
            }
        }
        let (text, w, h) = best;
        let num_w =
            rune_text::measure(&(i + 1).to_string(), &[], TextStyle::new(12., 600.), None).0;
        let lines = rune_text::measure_line_metrics(&text, self.style(), None);
        Label {
            text,
            w: w.ceil(),
            h: h.ceil(),
            num_w: num_w.ceil(),
            baseline: lines.first().map_or(0., |x| x.baseline),
        }
    }
}
fn obj<const N: usize>(pairs: [(&str, Data); N]) -> Data {
    Data::Map(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}
fn num(v: f32) -> Data {
    Data::Number(v as f64)
}
fn payload(p: &Page, labels: &[Label], cfg: &Config, seconds: f64) -> Data {
    let items = labels
        .iter()
        .enumerate()
        .map(|(i, m)| {
            obj([
                ("id", Data::String(i.to_string())),
                ("ordinal", Data::Integer((i + 1) as i64)),
                ("width", num(m.w + m.num_w + 7.)),
                ("textWidth", num(m.w)),
                ("height", num(m.h)),
                ("baseline", num(m.baseline)),
                ("selected", Data::Bool(p.selected == i)),
            ])
        })
        .collect();
    obj([
        ("items", Data::List(items)),
        ("preedit", Data::String(p.raw.clone())),
        ("page", Data::Integer(p.page as i64)),
        ("seconds", Data::Number(seconds)),
        ("activity", Data::String(p.activity.into())),
        ("height", Data::Integer(cfg.height as i64)),
        ("maxWidth", Data::Integer(W as i64)),
    ])
}
struct Painted {
    i: usize,
    area: Area,
    w: f32,
    h: f32,
}
#[derive(Default)]
struct Stage {
    labels: Vec<Label>,
    built: Vec<Painted>,
    stickers: usize,
    width: Option<usize>,
}
struct Hit {
    i: usize,
    origin: [f32; 2],
    area: Area,
}
pub struct Map {
    hits: Vec<Hit>,
    pub width: usize,
    pub height: usize,
    pub bands: Vec<[usize; 5]>,
}
impl Map {
    pub fn selected(&self, x: f32, y: f32) -> Option<usize> {
        self.hits
            .iter()
            .rev()
            .find(|h| h.area.contains([x - h.origin[0], y - h.origin[1]]))
            .map(|h| h.i)
    }
    // Intersect each pixel-center scan line with Rune's flattened contours.
    // Apply the same even-odd fill rule, including holes. Coalesce equal spans vertically.
    fn append(&mut self, hit: Hit) -> Result<(), String> {
        let [ox, oy] = hit.origin;
        let [_, lo, _, hi] = hit.area.bounds().ok_or("E_EMPTY")?;
        let mut cuts = Vec::<f32>::new();
        let mut prev = Vec::<usize>::new();
        let mut next = vec![];
        let start = self.bands.len();
        for y in (oy + lo).floor() as usize..((oy + hi).ceil() as usize).min(self.height) {
            cuts.clear();
            next.clear();
            let line = y as f32 + 0.5 - oy;
            for contour in hit.area.contours() {
                let Some(&start_point) = contour.last() else {
                    continue;
                };
                let mut a = start_point;
                for &b in contour {
                    if (a[1] > line) != (b[1] > line) {
                        cuts.push(ox + a[0] + (line - a[1]) * (b[0] - a[0]) / (b[1] - a[1]));
                    }
                    a = b;
                }
            }
            cuts.sort_unstable_by(f32::total_cmp);
            for pair in cuts.chunks_exact(2) {
                let left = ((pair[0] - 0.5).ceil() as usize).min(self.width);
                let right = ((pair[1] - 0.5).ceil() as usize).min(self.width);
                if right <= left {
                    continue;
                }
                let idx = if let Some(&j) = prev
                    .iter()
                    .find(|&&j| self.bands[j][0] == left && self.bands[j][2] == right)
                {
                    self.bands[j][3] = y + 1;
                    j
                } else {
                    if self.bands.len() >= 1200 {
                        return Err("E_PICK_BUDGET".into());
                    }
                    self.bands.push([left, y, right, y + 1, hit.i]);
                    self.bands.len() - 1
                };
                next.push(idx);
            }
            std::mem::swap(&mut prev, &mut next);
        }
        if self.bands.len() == start {
            return Err("E_NO_HIT".into());
        }
        self.hits.push(hit);
        Ok(())
    }
}
pub struct Panel {
    rt: Runtime<Script>,
    stage: Rc<RefCell<Stage>>,
    pub cfg: Config,
    pub commit_frames: Vec<u8>,
    cached: Vec<String>,
}
impl Panel {
    pub fn new(cfg: Config, files: Sources) -> Result<Self, String> {
        Self::with_images(cfg, files, Default::default())
    }
    pub(crate) fn with_images(
        cfg: Config,
        files: Sources,
        images: std::collections::BTreeMap<String, rune::Pixels>,
    ) -> Result<Self, String> {
        let shared = Rc::new(RefCell::new(Stage::default()));
        let counter = shared.clone();
        let sticker = HostNode::new("imeSticker", move |a| {
            super::leaf(a)?;
            let mut stage = counter.borrow_mut();
            stage.stickers += 1;
            if stage.stickers > 16 {
                return Err("E_STICKERS".into());
            }
            let name = a.string("assetName").ok_or("E_ASSET_NAME")?;
            let image = images.get(name).ok_or("E_ASSET_MISSING")?;
            let w = a.number("imageWidth").ok_or("E_WIDTH")?;
            let h = a.number("imageHeight").ok_or("E_HEIGHT")?;
            if !(1.0..=W as f64).contains(&w) || !(1.0..=H as f64).contains(&h) {
                return Err("E_IMAGE_SIZE".into());
            }
            // Native pixels participate in Rune paint order but never in candidate hit maps.
            Ok(rune::el().size(w as f32, h as f32).pixels(image))
        })
        .props(|k| matches!(k, "assetName" | "imageWidth" | "imageHeight"));
        let handle = shared.clone();
        let frameref = shared.clone();
        let frame = HostNode::new("imeFrame", move |a| {
            super::leaf(a)?;
            let width = a
                .number("frameWidth")
                .filter(|x| x.is_finite() && *x >= 1. && *x <= W as f64)
                .ok_or("E_FRAME_WIDTH")?;
            if frameref
                .borrow_mut()
                .width
                .replace(width.ceil() as usize)
                .is_some()
            {
                return Err("E_MULTIPLE_FRAMES".into());
            }
            Ok(rune::el().size(0., 0.))
        })
        .props(|k| k == "frameWidth");
        let style = cfg.style();
        let geometry = RefCell::new(Vec::<(rune_shape::Path, Area)>::new());
        let candidate = HostNode::new("imeCandidate", move |a| {
            super::leaf(a)?;
            let id = a.string("candidateId").ok_or("E_ID")?;
            let i = id.parse::<usize>().map_err(|_| "E_ID")?;
            let mut stage = handle.borrow_mut();
            let m = stage.labels.get(i).ok_or("E_UNKNOWN_ID")?;
            if stage.built.iter().any(|v| v.i == i) {
                return Err("E_REPEAT".into());
            }
            let w = a.number("tileWidth").ok_or("E_WIDTH")? as f32;
            let h = a.number("tileHeight").ok_or("E_HEIGHT")? as f32;
            let cx = a.number("labelX").map(|x| x as f32).unwrap_or(w / 2.);
            let cy = a.number("labelY").map(|x| x as f32).unwrap_or(h / 2.);
            let tw = m.w + m.num_w + 7.;
            let th = m.h.max(17.);
            if !(tw..=W as f32).contains(&w)
                || !(th..=H as f32).contains(&h)
                || !(tw / 2. - 0.01..=w - tw / 2. + 0.01).contains(&cx)
                || !(th / 2. - 0.01..=h - th / 2. + 0.01).contains(&cy)
            {
                return Err("E_LABEL_BOUNDS".into());
            }
            let path = super::read_curve(a, "outlinePath")?;
            let mut cache = geometry.borrow_mut();
            let area = if let Some((_, a)) = cache.iter().find(|(p, _)| *p == path) {
                a.clone()
            } else {
                let a = Area::new(&path, FillRule::EvenOdd);
                if cache.len() >= 16 {
                    cache.remove(0);
                }
                cache.push((path, a.clone()));
                a
            };
            let [x0, y0, x1, y1] = area.bounds().ok_or("E_EMPTY")?;
            if x0 < -0.01
                || y0 < -0.01
                || x1 > w + 0.01
                || y1 > h + 0.01
                || !area.contains([cx, cy])
            {
                return Err("E_SHAPE".into());
            }
            let fill = super::read_paint(a, "paint")?;
            let ink = super::read_paint(a, "ink")?;
            let number = if a.get("numberInk").is_some() {
                super::read_paint(a, "numberInk")?
            } else {
                ink
            };
            let label = rune::row()
                .center()
                .gap(7.)
                .size(tw + 2., th)
                .pin(
                    Some((cx - tw / 2. - 1.).round()),
                    Some((cy - th / 2.).round()),
                    None,
                    None,
                )
                .child(
                    rune::text((i + 1).to_string())
                        .font(TextStyle::new(12., 600.))
                        .color(number),
                )
                .child(rune::text(m.text.clone()).font(style).color(ink));
            let surface = Shape::new().fill_area(&area, fill);
            stage.built.push(Painted { i, area, w, h });
            let native = rune::canvas(surface)
                .size(w, h)
                .trace_name(MARKERS[i])
                .child(label);
            Ok(rune::el().size(w, h).child(native))
        })
        .props(|k| {
            matches!(
                k,
                "candidateId"
                    | "tileWidth"
                    | "tileHeight"
                    | "outlinePath"
                    | "paint"
                    | "ink"
                    | "numberInk"
                    | "labelX"
                    | "labelY"
            )
        });
        let script = Script::with_options(
            "inkflow",
            files,
            super::options()
                .node(frame)
                .node(sticker)
                .node(candidate)
                .time_limit(Duration::from_millis(35))
                .memory_limit(24 << 20),
        );
        if let Some(e) = script.error() {
            return Err(format!("E_COMPILE {e:?}"));
        }
        let height = cfg.height as f32;
        Ok(Self {
            rt: Runtime::new(
                script,
                |s: &Script, cx: &mut Cx<Script>| s.view(cx),
                (W as f32, height),
                Env::new(true, 1.0),
            ),
            stage: shared,
            cfg,
            cached: vec![],
            commit_frames: vec![],
        })
    }
    pub fn present(&mut self, p: &Page, seconds: f64) -> Result<Map, String> {
        if p.words.is_empty() || p.words.len() > MARKERS.len() || p.selected >= p.words.len() {
            return Err("E_PAGE".into());
        }
        self.rt.set_transparent(true);
        let input = {
            let mut stage = self.stage.borrow_mut();
            if p.words != self.cached {
                // Keep the longest available prefix for the lead. Shorten only
                // rendered labels when several long phrases share a single row.
                let mut lead = self.cfg.clone();
                if lead.long_lead == Some(true) {
                    lead.limit = lead.limit.max(28);
                    lead.max_text_width = lead.max_text_width.max(360.);
                }
                let mut labels: Vec<_> = p
                    .words
                    .iter()
                    .enumerate()
                    .map(|(i, w)| {
                        if i == 0 {
                            lead.label(w, i)
                        } else {
                            self.cfg.label(w, i)
                        }
                    })
                    .collect();
                let mut remaining = W as f32 - 100. - 52. * labels.len() as f32;
                let mut reserved = labels.iter().map(|l| l.w.min(58.)).sum::<f32>();
                for (i, label) in labels.iter_mut().enumerate() {
                    reserved -= label.w.min(58.);
                    let available = (remaining - reserved).max(58.);
                    if label.w > available {
                        let mut measure = if i == 0 {
                            lead.clone()
                        } else {
                            self.cfg.clone()
                        };
                        measure.max_text_width = available;
                        *label = measure.label(&p.words[i], i);
                    }
                    remaining -= label.w;
                }
                stage.labels = labels;
                self.cached = p.words.clone();
            }
            stage.width = None;
            stage.built.clear();
            stage.stickers = 0;
            payload(p, &stage.labels, &self.cfg, seconds)
        };
        let mut changed = Ok(());
        self.rt.update(|script, tx| {
            tx.instant();
            changed = script.call("update", [input]);
        });
        changed.map_err(|e| format!("E_UPDATE {e:?}"))?;
        self.rt.frame(1. / 60.);
        if let Some(e) = self.rt.state.error() {
            return Err(format!("E_RENDER {e:?}"));
        }
        let mut stage = self.stage.borrow_mut();
        let width = stage.width.ok_or("E_FRAME")?;
        let mut built = std::mem::take(&mut stage.built);
        if built.len() != p.words.len() {
            return Err("E_COUNT".into());
        }
        let mut visible = Vec::new();
        self.rt.visit_layout(|n| {
            if let Some(i) = MARKERS.iter().position(|&m| Some(m) == n.trace_name) {
                visible.push((i, n.rect, n.visible, n.opacity, n.disabled));
            }
        });
        let mut map = Map {
            hits: vec![],
            width,
            height: self.cfg.height,
            bands: vec![],
        };
        for (i, rect, clip, opacity, disabled) in visible {
            let j = built.iter().position(|x| x.i == i).ok_or("E_NODE")?;
            let shape = built.swap_remove(j);
            let [x, y, w, h] = rect;
            if disabled
                || opacity < 0.9
                || !rect.iter().all(|v| v.is_finite())
                || rect.iter().zip(clip).any(|(a, b)| (a - b).abs() > 0.05)
                || (shape.w - w).abs() > 0.05
                || (shape.h - h).abs() > 0.05
                || x < 0.
                || y < 0.
                || x + w > width as f32 + 0.05
                || y + h > map.height as f32 + 0.05
            {
                return Err(format!("E_LAYOUT {rect:?} {clip:?} {width}"));
            }
            map.append(Hit {
                i,
                origin: [x, y],
                area: shape.area,
            })?;
        }
        if !built.is_empty() {
            return Err("E_INCOMPLETE".into());
        }
        Ok(map)
    }
    pub fn clear(&mut self) {
        self.cached.clear();
        self.stage.borrow_mut().labels.clear();
    }
    pub fn static_mode(&mut self) {
        self.cfg.fps = 0;
        self.rt.set_srgb_blend(true);
        rune::render::cpu_boot::attach_text(&mut self.rt.text.atlas);
    }

    // CpuPainter retains tile information across calls. Keep one stable BGRA
    // canvas, never use a rotating shared slot as a retained rendering target.
    pub fn draw_static(
        &mut self,
        painter: &mut rune::render::cpu_boot::CpuPainter,
        canvas: &mut [u8],
    ) -> Result<(), rune::render::cpu_boot::NeedsGpu> {
        use rune::render::cpu_boot::{Scene, Target};
        let rt = &mut self.rt;
        let _ = painter.fill_masks(&mut rt.text.atlas);
        let size = (W as u32, self.cfg.height as u32);
        let scene = Scene::new(
            &rt.instances,
            &rt.text.atlas,
            &rt.images,
            size,
            rt.clear_color(),
        )
        .srgb_blend(true)
        .fade_stops(rt.fade_stops());
        painter.paint(&scene, &mut Target::new(canvas, size.0, size.1))?;
        Ok(())
    }
    pub fn draw_band(
        &mut self,
        gpu: &rune::render::Gpu,
        renderer: &mut rune::render::Renderer,
        target: &rune::render::Offscreen,
        bank: &rune_staging::Readback,
    ) {
        renderer.render_runtime_to_offscreen_with(
            &gpu.device,
            &gpu.queue,
            target,
            &mut self.rt,
            |encoder| bank.copy_from(encoder, target.texture()),
        );
    }
    pub fn draw(
        &mut self,
        gpu: &rune::render::Gpu,
        renderer: &mut rune::render::Renderer,
        target: &rune::render::Offscreen,
    ) {
        renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, target, &mut self.rt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn activity_expires_without_restarting_on_repaint() {
        let mut activity = Activity::default();
        let mut p = Page::sample();
        assert_eq!(activity.observe(&p, 0.), "typing");
        p.seq += 1;
        assert_eq!(activity.observe(&p, 0.55), "typing");
        assert_eq!(activity.observe(&p, 0.7), "idle");
        p.selected = 2;
        assert_eq!(activity.observe(&p, 0.8), "selecting");
        p.page += 1;
        assert_eq!(activity.observe(&p, 1.5), "selecting");
        assert_eq!(activity.observe(&p, 2.1), "selecting");
        assert_eq!(activity.observe(&p, 2.4), "idle");
        p.words.pop();
        assert_eq!(activity.observe(&p, 2.5), "selecting");
        p.raw.pop();
        p.selected = 0;
        assert_eq!(activity.observe(&p, 2.6), "typing");
    }

    #[test]
    fn even_odd_bands_preserve_holes() {
        let outer = [[0., 0.], [31., 0.], [31., 24.], [0., 24.]];
        let hole = [[7., 5.], [24., 5.], [24., 19.], [7., 19.]];
        let path = rune_shape::Path::new().polygon(&outer).polygon(&hole);
        let area = Area::new(&path, FillRule::EvenOdd);
        let mut m = Map {
            hits: vec![],
            width: 90,
            height: 80,
            bands: vec![],
        };
        m.append(Hit {
            i: 3,
            origin: [8., 6.],
            area,
        })
        .unwrap();
        assert_eq!(m.selected(20., 14.), None);
        assert_eq!(m.selected(10., 7.), Some(3));
        for y in 0..80 {
            for x in 0..90 {
                let g = m
                    .bands
                    .iter()
                    .find(|b| b[0] <= x && x < b[2] && b[1] <= y && y < b[3])
                    .map(|b| b[4]);
                assert_eq!(g, m.selected(x as f32 + 0.5, y as f32 + 0.5));
            }
        }
    }
}
