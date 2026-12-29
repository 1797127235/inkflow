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
}
impl Window {
    fn open(
        key: &str,
        inbox: &mpsc::SyncSender<V>,
        dropped: Arc<std::sync::atomic::AtomicU64>,
    ) -> Option<Self> {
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
        let tx = inbox.clone();
        let pid = child.id();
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
                if let Ok(mut msg) = serde_json::from_str::<V>(&line)
                    && matches!(
                        msg["type"].as_str(),
                        Some("window.message" | "window.loaded" | "window.failed")
                    )
                {
                    // Match the non-blocking event path, and discard replies
                    // from a replaced window before they reach the new view.
                    msg["$window"] = pid.into();
                    if tx.try_send(msg).is_err() {
                        dropped.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
        });
        Some(Self { child, send })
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
    vm: &mut Instance,
    app: String,
    rx: mpsc::Receiver<V>,
    inbox: mpsc::SyncSender<V>,
    mut port: Option<channels::Port>,
    dropped: Arc<std::sync::atomic::AtomicU64>,
    live: Arc<std::sync::atomic::AtomicBool>,
) -> Option<()> {
    let mut window = None::<Window>;
    let mut snapshot = V::Null;
    let mut closed = false;
    let mut pending = None::<(String, Pending)>;
    let mut player = Player::default();
    let mut next = Some(json!({"type":"activate","application":app}));
    let mut saved = Instant::now();
    let mut idle_since = None::<Instant>;
    while live.load(std::sync::atomic::Ordering::Acquire) {
        if saved.elapsed() >= Duration::from_millis(500) {
            vm.report
                .queue(dropped.load(std::sync::atomic::Ordering::Relaxed));
            vm.report.surfaces(vm.native.frame_status());
            vm.save()?;
            saved = Instant::now();
            if next.is_none()
                && let Some(w) = &mut window
                && let Ok(Some(status)) = w.child.try_wait()
            {
                next =
                    Some(json!({"type":if status.success(){"window.closed"}else{"window.failed"}}));
                window = None;
                closed = true;
            }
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
        let mut e = if let Some(e) = next.take() {
            e
        } else {
            match rx.recv_timeout(Duration::from_millis(
                if pending.is_some() || vm.socket.is_some() || vm.failure.is_some() {
                    10
                } else {
                    100
                },
            )) {
                Ok(e) => e,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if pending.is_none()
                        && vm.socket.is_none()
                        && idle_since.is_some_and(|t| t.elapsed() >= Duration::from_secs(30))
                    {
                        vm.vm.trim_idle();
                        vm.report.memory(vm.vm.allocated_bytes().total());
                        psychoscript::trim_thread_caches();
                        idle_since = None;
                    }
                    continue;
                }
                Err(_) => break,
            }
        };
        if let Some(pid) = e.as_object_mut().and_then(|o| o.remove("$window"))
            && window.as_ref().is_none_or(|w| pid != w.child.id())
        {
            continue;
        }
        idle_since = Some(Instant::now());
        if e.is_null() || !live.load(std::sync::atomic::Ordering::Acquire) {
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
                if !view.is_object() {
                    window.take();
                } else if let Some(w) = &window
                    && ["manifest", "shaders", "assets"]
                        .iter()
                        .all(|k| old[*k] == view[*k])
                {
                    if w.send.try_send(json!({"reload":key}).to_string()).is_err() {
                        vm.report.error("backpressure", "window");
                    }
                } else {
                    window = Window::open(&key, &inbox, dropped.clone());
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
                window = Window::open(&key, &inbox, dropped.clone());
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
    vm.event(json!({"type":"deactivate"}))?;
    vm.save()
}
enum Exit {
    Stopped,
    Busy,
    Failed,
}
struct Subscriber {
    dropped: Arc<std::sync::atomic::AtomicU64>,
    worker: thread::JoinHandle<Exit>,
    tx: mpsc::SyncSender<V>,
    live: Arc<std::sync::atomic::AtomicBool>,
    peer: Option<u64>,
    disconnected: bool,
}
impl Subscriber {
    fn detach(&mut self, bus: &channels::Bus) {
        self.disconnected = true;
        if let Some(key) = self.peer.take() {
            bus.lock().unwrap().leave(key);
        }
    }
    fn stop(&mut self, bus: &channels::Bus) {
        self.detach(bus);
        self.live.store(false, std::sync::atomic::Ordering::Release);
        let _ = self.tx.try_send(V::Null);
    }
    fn running(&self) -> bool {
        self.live.load(std::sync::atomic::Ordering::Acquire)
    }
}

pub(super) fn run(paths: Paths) -> Option<()> {
    let mut coverage = inkflow_plugins::diagnostics::Coverage::open(&paths.home);
    let paths = Arc::new(paths);
    let mut stamp = paths.catalog_stamp();
    let mut b = Arc::new(project::read(&paths.home)?);
    let mut active = HashMap::<String, Subscriber>::new();
    // A retiring handle keeps its slot until it has actually released its lease.
    let mut retry = HashMap::<String, (u8, Instant)>::new();
    let mut failures = json!({});
    let mut upstream = 0;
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
        if let Some(e) = &event
            && e["type"] == "observer.dropped"
        {
            upstream = e["count"].as_u64().unwrap_or_default();
            if let Some(c) = coverage.as_mut() {
                c.publish(&b, &app, upstream, &failures);
            }
        }
        if checked.elapsed() >= Duration::from_millis(200) {
            checked = Instant::now();
            bus.lock().unwrap().expire();
            let next = paths.catalog_stamp();
            if stamp != next
                && let Some(updated) = project::read(&paths.home)
            {
                for (k, sub) in &mut active {
                    if catalog::changed(&b, &updated, k, &app)
                        || (updated["items"][k]["views"] != b["items"][k]["views"]
                            && sub
                                .tx
                                .try_send(json!({"type":"update","source":updated["items"][k]}))
                                .is_err())
                    {
                        sub.stop(&bus);
                    }
                }
                let unchanged = |id: &str| {
                    b["items"][id] == updated["items"][id]
                        && !catalog::changed(&b, &updated, id, &app)
                };
                failures.as_object_mut()?.retain(|k, _| unchanged(k));
                retry.retain(|k, _| unchanged(k));
                stamp = next;
                b = Arc::new(updated);
                dirty = true;
            }
            let ended = active
                .iter()
                .filter(|(_, s)| s.worker.is_finished())
                .map(|(k, _)| k.clone())
                .collect::<Vec<_>>();
            for id in ended {
                let sub = active.remove(&id)?;
                let expected = !sub.running();
                if expected {
                    retry.remove(&id);
                }
                let reason = sub.worker.join();
                if !expected {
                    let code = match reason {
                        Ok(Exit::Busy) => {
                            let attempt = retry.entry(id.clone()).or_insert((0, checked));
                            attempt.0 += 1;
                            if attempt.0 <= 3 {
                                attempt.1 = checked + Duration::from_millis(250 << attempt.0);
                                continue;
                            }
                            "instance_unavailable"
                        }
                        Err(_) => "worker_panic",
                        _ => "worker_failed",
                    };
                    failures[&id] =
                        json!({"reason":code,"version":catalog::version(&b["items"][&id])});
                }
                dirty = true;
            }
            dirty |= retry.iter().any(|(id, (_, due))| {
                !active.contains_key(id) && failures.get(id).is_none() && checked >= *due
            });
        }
        if let Some(id) = event
            .as_ref()
            .filter(|e| e["type"] == "focus.changed")
            .and_then(|e| e["application"].as_str())
            && id != app
        {
            for (key, sub) in &mut active {
                let same = b["items"][key]["imports"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .all(|(_, link)| {
                        let target = link["plugin"].as_str().unwrap_or_default();
                        project::enabled(&b, target, &app) == project::enabled(&b, target, id)
                    });
                if !same || !project::enabled(&b, key, id) {
                    sub.stop(&bus);
                    continue;
                }
                if sub.disconnected {
                    continue;
                }
                if sub
                    .tx
                    .try_send(json!({"type":"scope","application":id}))
                    .is_err()
                {
                    sub.stop(&bus);
                }
            }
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
                c.publish(&b, &app, upstream, &failures)
            }
            retry.retain(|id, _| project::enabled(&b, id, &app));
            // Register all receivers before the first activate callback can publish.
            let mut launching = Vec::new();
            for (id, p) in b["items"].as_object()? {
                if !project::enabled(&b, id, &app)
                    || failures.get(id).is_some()
                    || retry.get(id).is_some_and(|(_, due)| Instant::now() < *due)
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
                let inbox = tx.clone();
                let peer = port.as_ref().map(channels::Port::key);
                let worker = thread::Builder::new()
                    .name(format!("observer-{key}"))
                    .spawn(move || {
                        let Some(report) =
                            Report::begin(&paths.home, &book["items"][&id], "events")
                        else {
                            return Exit::Busy;
                        };
                        let Some(mut vm) =
                            Instance::load(&paths, &book, &id, "events", &scope, report)
                        else {
                            return Exit::Failed;
                        };
                        drop(book);
                        if serve(paths, &mut vm, scope, rx, inbox, port, counter, live).is_none() {
                            if !vm.report.failed() {
                                vm.report.fail("event_failed", "entry");
                            }
                            return Exit::Failed;
                        }
                        Exit::Stopped
                    });
                let Ok(worker) = worker else {
                    failures[&key] = json!({"reason":"instance_unavailable","version":catalog::version(&b["items"][&key])});
                    if let Some(c) = coverage.as_mut() {
                        c.publish(&b, &app, upstream, &failures);
                    }
                    continue;
                };
                active.insert(
                    key,
                    Subscriber {
                        dropped,
                        tx,
                        live: flag,
                        worker,
                        peer,
                        disconnected: false,
                    },
                );
            }
        }
        if let Some(e) = event
            && e["application"] == app
        {
            for (name, sub) in &mut active {
                if !sub.disconnected
                    && sub.running()
                    && b["items"][name]["events"]
                        .as_array()
                        .is_some_and(|l| l.contains(&e["type"]))
                {
                    match sub.tx.try_send(e.clone()) {
                        Err(mpsc::TrySendError::Full(_)) => {
                            sub.dropped
                                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                        Err(mpsc::TrySendError::Disconnected(_)) => {
                            sub.detach(&bus);
                        }
                        Ok(()) => {}
                    }
                }
            }
        }
    }
    for sub in active.values_mut() {
        sub.stop(&bus);
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    while active.values().any(|s| !s.worker.is_finished()) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    Some(())
}
