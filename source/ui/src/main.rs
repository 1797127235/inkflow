mod studio;
mod surface;
mod theme;
mod watch;
use inkflow_panel::join::{Map, Page, SLOT};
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
    let cpu = args.get(2).is_some_and(|arg| arg == "--static");
    let mut live = Live::new(cpu);
    let mut watch = watch::Watch::new(root);
    live.check(root, None);
    let mut painter = Painter::new(cpu, live.panel.cfg.height);
    let warm = live.panel.present(&Page::sample(), 0.).unwrap();
    let _ = painter.draw(
        &mut live.panel,
        warm.width,
        &mut pool[..warm.width * warm.height * 4],
    );
    live.panel.clear();
    if sock.send(b"READY").is_err() {
        return;
    }
    let mut last: Option<(Page, Map)> = None;
    let mut packet = [0u8; 16384];

    let mut tick = Instant::now();
    let mut anim_waiting = false;
    loop {
        let now = Instant::now();
        if watch.due.is_some_and(|deadline| now >= deadline) {
            watch = watch::Watch::new(root);
            if live.check(root, last.as_ref().map(|x| &x.0)) {
                painter.reset();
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
        if v[0] != "P" || v.len() < 7 || v.len() > 15 {
            break;
        }
        let n: usize = v[2].parse().unwrap();
        if n >= 3 {
            break;
        }
        let page = Page {
            seq,
            raw: v[5].into(),
            selected: v[3].parse().unwrap(),
            page: v[4].parse().unwrap(),
            words: v[6..].iter().map(|s| s.to_string()).collect(),
        };
        let now = Instant::now();
        let seconds = if cpu {
            0.
        } else {
            now.duration_since(live.started).as_secs_f64()
        };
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
            // A GPU-only effect must not leave the previous page clickable.
            let _ = sock.send(format!("E {seq}").as_bytes());
            last = None;
            continue;
        }
        pool[tail..tail + 4].copy_from_slice(&seq.to_le_bytes());
        let body = serde_json::json!({"h":height,"center":live.panel.cfg.center,"bands":map.bands});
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
