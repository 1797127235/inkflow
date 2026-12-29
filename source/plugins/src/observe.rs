// Read-only observers own no editor. One thread per live project pins its
// LiveSession and bounds its inbox independently of other subscribers.
use super::*;
use inkflow_sound::{Event, Player};
use std::{
    collections::HashMap,
    io::BufRead,
    process::Child,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
struct Window {
    child: Child,
    send: mpsc::SyncSender<String>,
    reply: mpsc::Receiver<V>,
}
impl Window {
    fn open(key: &str) -> Option<Self> {
        let mut child = command(if cfg!(windows) {
            "InkFlow-Panel.exe"
        } else {
            "inkflow-panel"
        })?
        .args(["--app", key])
        .spawn()
        .ok()?;
        let mut input = child.stdin.take()?;
        let output = child.stdout.take()?;
        let (send, rx) = mpsc::sync_channel::<String>(32);
        let (tx, reply) = mpsc::sync_channel(32);
        thread::spawn(move || {
            while let Ok(line) = rx.recv() {
                if writeln!(input, "{line}").is_err() {
                    break;
                }
            }
        });
        thread::spawn(move || {
            for line in std::io::BufReader::new(output)
                .lines()
                .map_while(Result::ok)
            {
                if let Ok(msg) = serde_json::from_str::<V>(&line)
                    && matches!(
                        msg["type"].as_str(),
                        Some("window.message" | "window.loaded" | "window.failed")
                    )
                {
                    let _ = tx.try_send(msg);
                }
            }
        });
        Some(Self { child, send, reply })
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn play(player: &mut Player, cue: &V) -> Option<()> {
    let sample = match cue["sample"].as_str()? {
        "typing" => Event::Typing,
        "delete" => Event::Delete,
        "select" => Event::Select,
        "commit" => Event::Commit,
        "english" => Event::English,
        "chinese" => Event::Chinese,
        "enter" => Event::Enter,
        "enter_commit" => Event::EnterCommit,
        _ => return None,
    };
    player.sample(
        cue["pack"].as_str()?,
        sample,
        u8::try_from(cue["volume"].as_u64()?).ok()?,
    );
    Some(())
}
fn serve(
    paths: Arc<Paths>,
    book: Arc<V>,
    id: String,
    app: String,
    rx: mpsc::Receiver<V>,
    mut port: Option<channels::Port>,
    dropped: Arc<std::sync::atomic::AtomicU64>,
    live: Arc<std::sync::atomic::AtomicBool>,
) -> Option<()> {
    let mut vm = Instance::new(&paths, &book, &id, "events", &app)?;
    let mut window = None::<Window>;
    let mut snapshot = V::Null;
    let mut closed = false;
    let mut pending = None::<(String, Pending)>;
    let mut player = Player::default();
    let mut next = Some(json!({"type":"activate","application":app}));
    let mut saved = Instant::now();
    while live.load(std::sync::atomic::Ordering::Acquire) {
        if saved.elapsed() >= Duration::from_millis(500) {
            vm.report
                .queue(dropped.load(std::sync::atomic::Ordering::Relaxed));
            vm.report.surfaces(vm.native.frame_status());
            vm.save()?;
            saved = Instant::now();
        }
        if let Some((name, task)) = &pending
            && let Some(r) = task.take()
        {
            next = Some(match r {
                Ok(body) => json!({"type":"job.done","name":name,"body":body}),
                Err(reason) => json!({"type":"job.failed","name":name,"reason":reason}),
            });
            pending = None;
        }
        if next.is_none() && vm.socket.is_some() {
            next = rx.try_recv().ok()
        }
        if next.is_none() {
            next = vm.incoming()
        }
        if next.is_none()
            && let Some(w) = &mut window
        {
            next = w.reply.try_recv().ok();
            if next.is_none()
                && let Ok(Some(status)) = w.child.try_wait()
            {
                next =
                    Some(json!({"type":if status.success(){"window.closed"}else{"window.failed"}}));
                window = None;
                closed = true;
            }
        }
        let e = if let Some(e) = next.take() {
            e
        } else {
            match rx.recv_timeout(Duration::from_millis(
                if pending.is_some() || vm.socket.is_some() || vm.failure.is_some() {
                    10
                } else if window.is_some() {
                    32
                } else {
                    100
                },
            )) {
                Ok(e) => e,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => break,
            }
        };
        if e.is_null() {
            break;
        }
        if e["type"] == "scope" {
            vm.app = e["application"].as_str()?.to_owned();
            if let Some(port) = &mut port {
                port.advance_scope();
            }
            continue;
        }
        if e["type"] == "action.call"
            && !port
                .as_ref()
                .is_some_and(|p| p.active_request(e["request"].as_u64().unwrap_or_default()))
        {
            continue;
        }
        if e["type"] == "update" {
            let new = &e["source"];
            let old = &vm.source["views"]["window"];
            let view = &new["views"]["window"];
            if old != view && !snapshot.is_null() {
                let key = vm.native.view(project::view_id(new, "window"));
                // Rune can swap a script VM. Native window specifications,
                // decoded textures and shader bindings belong to the host.
                let native = |v: &V| {
                    let mut v = v.clone();
                    if let Some(files) = v["files"].as_object_mut() {
                        files.retain(|name, _| name.ends_with(".wgsl"));
                    }
                    v
                };
                if !view.is_object() {
                    window.take();
                } else if let Some(w) = &window
                    && native(old) == native(view)
                {
                    if w.send.try_send(json!({"reload":key}).to_string()).is_err() {
                        vm.report.error("backpressure", "window");
                    }
                } else {
                    window = Window::open(&key);
                    closed = false;
                    if let Some(w) = &window {
                        let _ = w.send.try_send(json!({"frame":snapshot}).to_string());
                    } else {
                        vm.report.error("view_failed", "window");
                    }
                }
            }
            vm.source = new.clone();
            vm.report.update(new);
            continue;
        }
        if matches!(
            e["type"].as_str(),
            Some("window.loaded" | "window.failed" | "window.closed")
        ) {
            vm.report.event(&e);
            continue;
        }
        let result = vm.event(e)?;
        if !live.load(std::sync::atomic::Ordering::Acquire) {
            break;
        }
        if let Some(msg) = channels::output(&result) {
            if let Some(port) = &port {
                port.send(&msg)
            } else {
                vm.report.error("undeclared_channel", "channels")
            }
        }
        vm.dispatch_socket(&paths.work, &result, &mut None);
        if let Some(sound) = result.get("play") {
            play(&mut player, sound)?;
        }
        if let Some(job) = result.get("job") {
            pending = Some((
                job["name"].as_str()?.to_owned(),
                vm.start(&paths.work, job, None)?,
            ));
        }
        if let Some(msg) = result.get("window") {
            snapshot = msg.clone();
            if msg.is_null() {
                closed = false;
                window.take();
                continue;
            }
            if closed || !vm.source["views"]["window"].is_object() {
                continue;
            }
            if window.is_none() {
                let key = vm.native.view(project::view_id(&vm.source, "window"));
                window = Window::open(&key);
            }
            if let Some(w) = &window {
                if w.send.try_send(json!({"frame":msg}).to_string()).is_err() {
                    vm.report.error("backpressure", "window");
                }
            } else {
                vm.report.error("view_failed", "window");
                closed = true;
            }
        }
    }
    let _ = vm.event(json!({"type":"deactivate"}));
    vm.save()
}
struct Subscriber {
    dropped: Arc<std::sync::atomic::AtomicU64>,
    worker: Option<thread::JoinHandle<()>>,
    tx: mpsc::SyncSender<V>,
    live: Arc<std::sync::atomic::AtomicBool>,
}
impl Drop for Subscriber {
    fn drop(&mut self) {
        self.live.store(false, std::sync::atomic::Ordering::Release);
        let _ = self.tx.try_send(V::Null);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
pub(super) fn run(paths: Paths) -> Option<()> {
    let mut coverage = inkflow_plugins::diagnostics::Coverage::open(&paths.home);
    let paths = Arc::new(paths);
    let mut stamp = paths.catalog_stamp();
    let mut b = Arc::new(project::read(&paths.home)?);
    let mut active = HashMap::<String, Subscriber>::new();
    let (tx, rx) = mpsc::sync_channel(128);
    thread::spawn(move || {
        for s in io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(s).is_err() {
                break;
            }
        }
    });
    let mut checked = Instant::now();
    let mut app = std::env::var("INKFLOW_INITIAL_APP").unwrap_or_default();
    let bus = channels::Hub::new(paths.clone(), b.clone(), app.clone());
    let mut listening = false;
    let mut dirty = true;
    loop {
        let event = match rx.recv_timeout(if dirty {
            Duration::ZERO
        } else {
            Duration::from_millis(200)
        }) {
            Ok(line) => Some(serde_json::from_str::<V>(&line).ok()?),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) => break,
        };
        if checked.elapsed() >= Duration::from_millis(200) {
            checked = Instant::now();
            bus.lock().unwrap().expire();
            let next = paths.catalog_stamp();
            if stamp != next {
                let updated = project::read(&paths.home)?;
                active.retain(|k, sub| {
                    if catalog::changed(&b, &updated, k, &app) {
                        return false;
                    }
                    if updated["items"][k]["views"] != b["items"][k]["views"] {
                        return sub
                            .tx
                            .try_send(json!({"type":"update","source":updated["items"][k]}))
                            .is_ok();
                    }
                    true
                });
                stamp = next;
                b = Arc::new(updated);
                dirty = true;
            }
        }
        if let Some(id) = event.as_ref().and_then(|e| e["application"].as_str())
            && id != app
        {
            active.retain(|key, sub| {
                let p = &b["items"][key];
                let same = p["imports"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .all(|(_, link)| {
                        let target = link["plugin"].as_str().unwrap_or_default();
                        project::enabled(&b, target, &app) == project::enabled(&b, target, id)
                    });
                same && sub
                    .tx
                    .try_send(json!({"type":"scope","application":id}))
                    .is_ok()
            });
            app = id.to_owned();
            dirty = true;
        }
        if dirty {
            dirty = false;
            bus.lock().unwrap().refresh(b.clone(), &app);
            if !listening
                && coverage.is_some()
                && b["items"]
                    .as_object()?
                    .values()
                    .any(|p| p["channels"].is_object())
            {
                listening = local::listen(paths.clone(), bus.clone()).is_ok();
            }
            if let Some(c) = coverage.as_mut() {
                c.publish(&b, &app)
            }
            active.retain(|id, _| project::enabled(&b, id, &app));
            // Register all receivers before the first activate callback can publish.
            let mut launching = Vec::new();
            for (id, p) in b["items"].as_object()? {
                if !project::enabled(&b, id, &app)
                    || active.contains_key(id)
                    || !project::observes(p)
                {
                    continue;
                }
                let (tx, rx) = mpsc::sync_channel(128);
                let port = if p["channels"].is_object() {
                    channels::Hub::join(&bus, id, "events", &app, p, tx.clone())
                } else {
                    None
                };
                launching.push((id.clone(), tx, rx, port));
            }
            for (id, tx, rx, port) in launching {
                let live = Arc::new(std::sync::atomic::AtomicBool::new(true));
                let flag = live.clone();
                let (paths, book) = (paths.clone(), b.clone());
                let key = id.clone();
                let scope = app.clone();
                let dropped = Arc::new(std::sync::atomic::AtomicU64::new(0));
                let counter = dropped.clone();
                let worker = thread::spawn(move || {
                    let _ = serve(paths, book, id, scope, rx, port, counter, live);
                });
                active.insert(
                    key,
                    Subscriber {
                        dropped,
                        tx,
                        live: flag,
                        worker: Some(worker),
                    },
                );
            }
        }
        if let Some(e) = event {
            for (name, sub) in &active {
                if b["items"][name]["events"]
                    .as_array()
                    .is_some_and(|l| l.contains(&e["type"]))
                {
                    if let Err(mpsc::TrySendError::Full(_)) = sub.tx.try_send(e.clone()) {
                        sub.dropped
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
        }
    }
    Some(())
}
