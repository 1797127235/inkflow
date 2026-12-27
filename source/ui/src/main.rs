mod studio;
use inkflow_panel::{surface, theme};
mod watch;
use inkflow_panel::join::{Activity, COMMIT_BYTES, Map, Page, SLOT};
use std::{
    fs::File,
    io::ErrorKind,
    os::{fd::FromRawFd, unix::net::UnixDatagram},
    time::{Duration, Instant},
};
use surface::Painter;
use theme::{Bundle, Live};

fn main() {
    let exe = std::env::current_exe().unwrap();
    let root = exe.parent().unwrap().parent().unwrap();
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--studio") {
        studio::run();
        return;
    }
    if args.get(1).map(String::as_str) == Some("--thumbnail") && args.len() == 3 {
        if let Err(e) = Bundle::load(root, &args[2]).and_then(|b| surface::thumbnail(&b)) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("--check") {
        for name in &args[2..] {
            let bundle = Bundle::load(root, name).and_then(|b| b.compile(None));
            match bundle {
                Ok(mut panel) => {
                    if let Err(e) = theme::verify(&mut panel) {
                        eprintln!("{name} {e}");
                        std::process::exit(1)
                    }
                    println!("{name} OK");
                }
                Err(e) => {
                    eprintln!("{name} {e}");
                    std::process::exit(1);
                }
            }
        }
        return;
    }
    if args.get(1).map(String::as_str) != Some("--fcitx-child") {
        return;
    }
    let sock = unsafe { UnixDatagram::from_raw_fd(3) };
    let f = unsafe { File::from_raw_fd(4) };
    assert_eq!(f.metadata().unwrap().len() as usize, SLOT * 3);
    let mut pool = unsafe { memmap2::MmapMut::map_mut(&f).unwrap() };
    drop(f);
    let mode = args.get(2).map(String::as_str).unwrap_or("");
    let staged = matches!(mode, "--prepare-cpu" | "--prepare-gpu");
    let auto = staged || mode == "--auto";
    let cpu = matches!(mode, "--static" | "--auto" | "--prepare-cpu");
    let mut live = Live::new(cpu, staged);
    let mut scene = args.get(3).cloned().unwrap_or_default();
    let mut watch = watch::Watch::new(root, &scene);
    if !live.check(root, None, &scene) && staged {
        // A failed hot edit cannot replace the working renderer.
        return;
    }
    let mut painter = Painter::new(cpu, live.panel.cfg.height);
    let warm = live.panel.present(&Page::sample(), 0.).unwrap();
    let painted = painter.draw(
        &mut live.panel,
        warm.width,
        &mut pool[..warm.width * warm.height * 4],
    );
    live.panel.clear();
    let mut want_gpu = live.prefers_gpu() || !painted;
    if staged && (!painted || (cpu && want_gpu)) {
        return;
    }
    if sock.send(b"READY").is_err() {
        return;
    }
    // The static worker answers immediately while a GPU worker warms up.
    // An explicit manual mode never requests a switch.
    if auto && !staged && want_gpu {
        let _ = sock.send(b"PREFER gpu");
    }
    let mut activity = Activity::default();
    let mut last: Option<(Page, Map)> = None;
    let mut packet = [0u8; 16384];

    let mut tick = Instant::now();
    let mut anim_waiting = false;
    loop {
        let now = Instant::now();
        if watch.due.is_some_and(|deadline| now >= deadline) {
            watch = watch::Watch::new(root, &scene);
            if live.check(root, last.as_ref().map(|x| &x.0), &scene) {
                painter.reset();
                activity = Activity::default();
                if auto {
                    want_gpu = live.prefers_gpu();
                    let _ = sock.send(if want_gpu {
                        b"PREFER gpu"
                    } else {
                        b"PREFER cpu"
                    });
                }
                let visible = last.take().is_some();
                anim_waiting = false;
                if visible && sock.send(b"D").is_err() {
                    break;
                }
            }
        }
        let fps = live.panel.cfg.fps;
        let mut due = watch.due;
        if fps > 0
            && !anim_waiting
            && let Some((page, _)) = &last
        {
            if now >= tick {
                if sock.send(format!("T {}", page.seq).as_bytes()).is_err() {
                    break;
                }
                anim_waiting = true;
            } else {
                due = Some(due.map_or(tick, |d| d.min(tick)))
            }
        }
        match watch.wait(&sock, due) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(_) => break,
        }
        let size = match sock.recv(&mut packet) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(_) => break,
        };
        let Ok(s) = std::str::from_utf8(&packet[..size]) else {
            break;
        };
        if s == "LIVE" {
            live.activate(root);
            continue;
        }
        if s == "N" {
            live.cycle(root);
            watch.due = Some(Instant::now());
            continue;
        }
        if s == "I" {
            if last.is_none() {
                painter.trim();
                packet.fill(0);
            }
            continue;
        }
        if s == "H" {
            activity = Activity::default();
            last = None;
            anim_waiting = false;
            live.panel.clear();
            continue;
        }
        let v: Vec<_> = s.split('\t').collect();
        if v.len() < 4 {
            break;
        }
        let seq: u32 = v[1].parse().unwrap();
        if v[0] == "C" {
            if let Some((page, map)) = &last
                && page.seq == seq
                && let (Ok(x), Ok(y)) = (v[2].parse(), v[3].parse())
                && let Some(i) = map.selected(x, y)
                && v.get(4).and_then(|n| n.parse::<usize>().ok()) == Some(i)
            {
                let _ = sock.send(format!("K {seq} {i}").as_bytes());
            }
            continue;
        }
        if v[0] != "P" || v.len() < 8 || v.len() > 16 {
            break;
        }
        let n: usize = v[2].parse().unwrap();
        if n >= 3 {
            break;
        }
        let mut page = Page {
            activity: "idle",
            seq,
            raw: v[6].into(),
            selected: v[3].parse().unwrap(),
            page: v[4].parse().unwrap(),
            words: v[7..].iter().map(|s| s.to_string()).collect(),
        };
        if scene != v[5] {
            activity = Activity::default();
            scene = v[5].into();
            watch = watch::Watch::new(root, &scene);
            if live.check(root, Some(&page), &scene) {
                painter.reset();
                if auto {
                    want_gpu = live.prefers_gpu();
                    let _ = sock.send(if want_gpu {
                        b"PREFER gpu"
                    } else {
                        b"PREFER cpu"
                    });
                }
            }
        }
        let now = Instant::now();
        let seconds = if cpu {
            0.
        } else {
            now.duration_since(live.started).as_secs_f64()
        };
        if !cpu {
            page.activity = activity.observe(&page, seconds);
        }
        let ret = live.panel.present(&page, seconds).or_else(|e| {
            painter.reset();
            live.recover(root, &page, &e);
            live.panel.present(&page, 0.)
        });
        let Ok(map) = ret else {
            let _ = sock.send(format!("E {seq}").as_bytes());
            continue;
        };
        let (width, height) = (map.width, map.height);
        let offset = n * SLOT;
        let tail = offset + height * width * 4;
        if !painter.draw(&mut live.panel, width, &mut pool[offset..tail]) {
            // A theme can request a GPU-only effect on just one page.
            // Promote once for this revision; never retry on every key.
            if auto && cpu && !want_gpu {
                want_gpu = true;
                let _ = sock.send(b"PREFER gpu");
            }
            let _ = sock.send(format!("E {seq}").as_bytes());
            last = None;
            continue;
        }
        pool[tail..tail + 4].copy_from_slice(&seq.to_le_bytes());
        let mut body =
            serde_json::json!({"h":height,"center":live.panel.cfg.center,"bands":map.bands});
        let frames = &live.panel.commit_frames;
        if !cpu && !frames.is_empty() && tail + 4 + frames.len() <= offset + SLOT {
            pool[tail + 4..tail + 4 + frames.len()].copy_from_slice(frames);
            body["finish"] = serde_json::json!([live.generation, frames.len() / COMMIT_BYTES]);
        }
        last = Some((page, map));
        anim_waiting = false;
        tick = now + Duration::from_millis(1000 / u64::from(live.panel.cfg.fps.max(1)));
        if sock
            .send(format!("R {seq} {n} {width} {body}").as_bytes())
            .is_err()
        {
            break;
        }
    }
}
