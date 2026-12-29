// The native caller owns focus, the editor and the last write. This worker can
// only reply on that caller's private channel. EOF cancels all child work.
use super::*;
use std::{
    io::{BufRead, BufReader, Read},
    sync::{
        atomic::{AtomicU8, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
enum Packet {
    Control(u8),
    Frame(V),
    Block(Audio),
    Failed,
}
fn write_editor(kind: char, text: &str) -> Option<()> {
    if text.len() > 8192 || text.chars().any(char::is_control) {
        return None;
    }
    let mut w = io::stdout().lock();
    writeln!(w, "{kind}{text}").ok()?;
    w.flush().ok()
}
// The platform may destroy this process as soon as it reads a terminal
// reply. Persist the last status before acknowledging, never from a late Drop.
fn finish(vm: &mut Instance, kind: char, text: &str) -> Option<(char, String)> {
    vm.native.clear();
    vm.save()?;
    vm.report.phase("stopped");
    Some((kind, text.into()))
}
fn read_audio(mut r: impl BufRead, tx: &mpsc::SyncSender<Packet>) -> Option<()> {
    loop {
        let mut header = String::new();
        r.read_line(&mut header).ok()?;
        let (kind, data) = header.split_at_checked(1)?;
        let v: V = serde_json::from_str(data).ok()?;
        match kind {
            "P" | "D" => {
                tx.send(Packet::Frame(v)).ok()?;
                if kind == "D" {
                    return Some(());
                }
            }
            "A" => {
                let size = usize::try_from(v["size"].as_u64()?).ok()?;
                if size > 48 << 20 {
                    return None;
                }
                let mut bytes = vec![0; size];
                r.read_exact(&mut bytes).ok()?;
                let format = match v["format"].as_str()? {
                    "wav" => "wav",
                    "pcm16" => "pcm16",
                    "float32" => "float32",
                    _ => return None,
                };
                tx.send(Packet::Block(Audio {
                    format,
                    bytes,
                    index: v["index"].as_u64()? as u32,
                    sample_rate: v["rate"].as_u64()? as u32,
                    samples: v["samples"].as_u64()? as usize,
                }))
                .ok()?;
            }
            _ => return None,
        }
    }
}
struct Device(std::process::Child, #[allow(dead_code)] std::fs::File);
impl Drop for Device {
    fn drop(&mut self) {
        self.0.stdin.take();
        let _ = self.0.wait();
    }
}
fn open(
    paths: &Paths,
    report: &mut Report,
    plan: &V,
    tx: mpsc::SyncSender<Packet>,
) -> Option<Device> {
    std::fs::create_dir_all(&paths.work).ok()?;
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(paths.work.join("microphone.lock"))
        .ok()?;
    lock.try_lock().ok().or_else(|| {
        report.error("device_busy", "microphone");
        report.phase("failed");
        None
    })?;
    report.phase("opening_device");
    let mut device = Device(
        command(if cfg!(windows) {
            "workers\\InkFlow-Voice.exe"
        } else {
            "workers/inkflow-voice"
        })?
        .spawn()
        .ok()?,
        lock,
    );
    let out = device.0.stdout.take()?;
    writeln!(device.0.stdin.as_mut()?, "{plan}").ok()?;
    thread::spawn(move || {
        if read_audio(BufReader::new(out), &tx).is_none() {
            let _ = tx.send(Packet::Failed);
        }
    });
    report.phase("capturing");
    Some(device)
}
pub(super) fn run(paths: Paths) -> Option<()> {
    let mut route = String::new();
    io::stdin().read_line(&mut route).ok()?;
    let (flags, binding) = route.trim_end().split_once(' ')?;
    let (view, bits) = flags.split_at_checked(flags.len().checked_sub(2)?)?;
    if !matches!(view, "rune" | "auxiliary") || !bits.bytes().all(|b| matches!(b, b'0' | b'1')) {
        return None;
    }
    let target = json!({
        "view":view, "preedit":bits.starts_with('1'),
        "position":if bits.ends_with('1') {"verified"} else {"unknown"}
    });
    let (key, target_scope) = binding.split_once('/')?;
    let (app, revision) = target_scope.split_once('/')?;
    let mut parts = key.split('.');
    let (trigger, id, name) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !project::valid_id(name) {
        return None;
    }
    let (kind, text) = execute(&paths, id, name, trigger, app, target, None, Some(revision))?;
    write_editor(kind, &text)
}

// A programmatic action borrows neither a key nor an editor. It runs the same
// capture, job and socket loop, but its terminal value goes to the caller.
#[derive(Clone, Default)]
pub(super) struct Control(Arc<AtomicU8>);
impl Control {
    pub fn finish(&self) {
        let _ = self
            .0
            .compare_exchange(0, b'S', Ordering::Release, Ordering::Relaxed);
    }
    pub fn cancel(&self) {
        self.0.store(b'X', Ordering::Release);
    }
}
struct Call {
    bus: channels::Bus,
    control: Control,
    input: V,
    book: Arc<V>,
}
pub(super) fn invoke(
    paths: Arc<Paths>,
    book: Arc<V>,
    app: String,
    id: String,
    input: V,
    bus: channels::Bus,
) -> Option<Control> {
    let control = Control::default();
    let call = Call {
        bus: bus.clone(),
        control: control.clone(),
        input: input.clone(),
        book: book.clone(),
    };
    let ticket = input["request"].as_u64()?;
    let name = input["name"].as_str()?.to_owned();
    let trigger = book["items"][&id]["actions"][&name]["trigger"]
        .as_str()?
        .to_owned();
    if trigger == "press" {
        control.finish()
    }
    thread::Builder::new()
        .name("plugin-action".into())
        .spawn(move || {
            let result = match execute(&paths, &id, &name, &trigger, &app, V::Null, Some(call), None) {
                Some(('D' | 'V', value)) => Ok(V::String(value)),
                Some(('X', _)) => Err("cancelled"),
                _ => Err("action_failed"),
            };
            bus.lock().unwrap().complete(ticket, result);
        })
        .ok()?;
    Some(control)
}
fn execute(
    paths: &Paths,
    id: &str,
    name: &str,
    trigger: &str,
    app: &str,
    target: V,
    call: Option<Call>,
    revision: Option<&str>,
) -> Option<(char, String)> {
    let mut seen = paths.catalog_stamp();
    let book = project::load_revision(&paths.home,revision).ok()?;
    let source = &book["items"][id];
    if !project::enabled(&book, id, app)
        || source["actions"][name]["trigger"] != trigger
        || call.as_ref().is_some_and(|c| {
            source["actions"][name]["callable"] != true
                || catalog::changed(&c.book, &book, id, app)
                || c.control.0.load(Ordering::Acquire) == b'X'
        })
    {
        return None;
    }
    let scope = format!("action-{name}");
    let mut instance = Instance::new(paths, &book, id, &scope, app)?;
    let rune = target["view"] == "rune";
    if call.is_none() {
        for required in source["requires"].as_array().into_iter().flatten() {
            let missing = match required.as_str()? {
                "task_view" => !rune,
                "preedit" => target["preedit"] != true,
                _ => false,
            };
            if missing {
                instance.report.error("target_unavailable", required.as_str()?);
                return finish(&mut instance, 'X', "");
            }
        }
    }
    let (tx, rx) = mpsc::sync_channel(32);
    let (send, messages) = mpsc::sync_channel(128);
    let mut local_port = None;
    let mut remote = None;
    if let Some(c) = &call {
        local_port = Some(channels::Hub::join(&c.bus, id, &scope, app, source, send)?);
    } else {
        if source["channels"].is_object() {
            remote = local::Remote::connect(paths, source, name, app, send);
            if remote.is_none() {
                instance.failure =
                    Some(json!({"type":"channel.failed","reason":"peer_unavailable"}));
            }
        }
        let keys = tx.clone();
        thread::spawn(move || {
            for c in io::stdin().lock().bytes() {
                let Ok(c) = c else { break };
                if keys.send(Packet::Control(c)).is_err() {
                    return;
                }
            }
            let _ = keys.send(Packet::Control(0));
        });
    }
    let line = |kind, text: &str| {
        if call.is_some() {
            Some(())
        } else {
            write_editor(kind, text)
        }
    };
    let valid =
        || project::read(&paths.home).is_some_and(|b| !catalog::changed(&book, &b, id, app));
    let mut showing = false;
    let mut checked = Instant::now();
    let mut device = None::<Device>;
    let mut audio = None;
    let mut job = None::<(Pending, String, Option<u32>)>;
    let mut event = Some(
        json!({"type":"action","edge":"press","name":name,"trigger":trigger,"application":app,"target":target}),
    );
    if let Some(c) = &call {
        let e = event.as_mut()?;
        e["from"] = c.input["from"].clone();
        e["input"] = c.input["input"].clone();
    }
    let mut ended = false;
    let mut confirm = false;
    let mut waiting = None::<V>;
    let mut last_was_socket = false;
    let mut delayed = None;
    loop {
        if call
            .as_ref()
            .is_some_and(|c| c.control.0.load(Ordering::Acquire) == b'X')
        {
            return None;
        }
        if checked.elapsed() >= Duration::from_millis(200) {
            instance.report.surfaces(instance.native.frame_status());
            let current = paths.catalog_stamp();
            if current != seen {
                let b = project::read(&paths.home)?;
                if catalog::changed(&book, &b, id, app) {
                    instance.report.error("stale_target", name);
                    return finish(&mut instance, 'X', "");
                }
                let source = &b["items"][id];
                if instance.source["views"] != source["views"] {
                    instance.source = source.clone();
                    instance.report.update(source);
                    if showing {
                        let key = if source["views"]["task"].is_object() {
                            instance.native.view(project::view_id(source, "task"))
                        } else {
                            String::new()
                        };
                        line('A', &key)?;
                    }
                }
            }
            seen = current;
            checked = Instant::now();
        }
        if let Some(e) = event.take() {
            let r = instance.event(e)?;
            if let Some(msg) = channels::output(&r) {
                if let Some(port) = &local_port {
                    port.send(&msg)
                } else if let Some(link) = &mut remote {
                    if link.send(&msg).is_err() {
                        instance.report.error("peer_unavailable", "channels");
                    }
                } else {
                    instance.report.error("peer_unavailable", "channels");
                }
            }
            instance.dispatch_socket(&paths.work, &r, &mut audio);
            if rune && r["view"] == "task" && instance.source["views"]["task"].is_object() {
                showing = true;
                line(
                    'A',
                    &instance
                        .native
                        .view(project::view_id(&instance.source, "task")),
                )?;
            }
            // Intermediate output has two independent destinations. In particular,
            // the terminal edit's text must never briefly become a preedit.
            for (field, tag) in [("overlay", 'O'), ("preedit", 'P')] {
                if let Some(value) = r.get(field) {
                    if tag == 'P' && call.is_none() && target["preedit"] != true && value != "" {
                        instance.report.error("target_unavailable", field);
                        return finish(&mut instance, 'X', "");
                    }
                    line(tag, value.as_str()?)?;
                }
            }
            if let Some(level) = r["level"].as_u64() {
                line('L', &level.min(100).to_string())?;
            }
            if let Some(plan) = r.get("capture") {
                if device.is_some() || ended {
                    return None;
                }
                device = Some(open(paths, &mut instance.report, plan, tx.clone()).or_else(
                    || {
                        instance.report.device_failure();
                        None
                    },
                )?);
            }
            if let Some(request) = r.get("job") {
                if job.is_some() {
                    return None;
                }
                let index = audio.as_ref().map(|a: &Audio| a.index);
                job = Some((
                    instance.start(&paths.work, request, audio.take())?,
                    request["name"].as_str()?.to_owned(),
                    index,
                ));
            }
            if r["edit"] == "cancel" {
                return finish(&mut instance, 'X', "");
            }
            if r.get("edit").is_some() {
                waiting = Some(r);
            }
        }
        if ended && let Some(r) = waiting.take() {
            if !valid() {
                return finish(&mut instance, 'X', "");
            }
            match r["edit"].as_str()? {
                "commit" => return finish(&mut instance, 'D', r["text"].as_str()?),
                "review" if call.is_some() => {
                    return finish(&mut instance, 'V', r["text"].as_str()?);
                }
                "review" => {
                    line('I', r["hint"].as_str().unwrap_or_default())?;
                    line('V', r["text"].as_str()?)?;
                    instance.report.phase("review");
                    confirm = true;
                }
                _ => return None,
            }
        }
        if confirm {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(Packet::Control(b'C')) if valid() => return finish(&mut instance, 'D', ""),
                Ok(Packet::Control(_)) => return None,
                _ => continue,
            }
        }
        if let Some((pending, name, index)) = &job {
            if let Some(res) = pending.take() {
                event = Some(match res {
                    Ok(body) => json!({"type":"job.done","name":name,"index":index,"body":body}),
                    Err(reason) => {
                        json!({"type":"job.failed","name":name,"index":index,"reason":reason})
                    }
                });
                job = None;
                continue;
            }
            if let Ok(body) = pending.progress.try_recv() {
                event = Some(json!({"type":"job.progress","name":name,"index":index,"body":body}));
                continue;
            }
        }
        if !last_was_socket
            && let Some(e) = messages.try_recv().ok().or_else(|| instance.incoming())
        {
            last_was_socket = true;
            event = Some(e);
            continue;
        }
        last_was_socket = false;
        if job.is_some() && delayed.is_some() {
            thread::sleep(Duration::from_millis(8));
            continue;
        }
        let packet = if !ended
            && call
                .as_ref()
                .is_some_and(|c| c.control.0.load(Ordering::Acquire) == b'S')
        {
            Packet::Control(b'S')
        } else if let Some(v) = delayed.take() {
            v
        } else {
            match rx.recv_timeout(Duration::from_millis(12)) {
                Ok(v) => v,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return None,
            }
        };
        match packet {
            Packet::Control(b'S') if !ended => {
                ended = true;
                if let Some(d) = &mut device {
                    d.0.stdin.as_mut()?.write_all(b"S").ok()?;
                }
                if waiting.is_none() {
                    event = Some(
                        json!({"type":"action","edge":"release","name":name,"trigger":trigger,"target":target}),
                    );
                }
            }
            Packet::Failed => {
                instance.report.error("capture_failed", "device");
                instance.report.phase("failed");
                return None;
            }
            Packet::Control(_) => return None,
            Packet::Frame(v) if v["type"] == "audio.end" && job.is_some() => {
                delayed = Some(Packet::Frame(v))
            }
            Packet::Frame(v) => {
                if v["type"] == "audio.end" {
                    device.take();
                    instance.report.phase("running");
                }
                event = Some(v);
            }
            Packet::Block(a) if job.is_some() => delayed = Some(Packet::Block(a)),
            Packet::Block(a) => {
                event = Some(
                    json!({"type":"audio.block","format":a.format,"index":a.index,"samples":a.samples,"sampleRate":a.sample_rate}),
                );
                audio = Some(a);
            }
        }
    }
}
