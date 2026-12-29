// Non-blocking handoff. Process discovery, JSON and pipe writes stay off
// the input thread. No editor text, physical key or candidate is copied.
use inkflow_services::project;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
#[derive(Clone, Copy)]
pub enum Event {
    Typing,
    Delete,
    Select,
    Commit,
    Enter,
    EnterCommit,
    Chinese,
    English,
    Focus,
    Committed(u32),
    Composition(u64),
    Candidates(u64, u32, u32),
}
impl Event {
    fn data(self) -> serde_json::Value {
        use Event::*;
        use serde_json::json;
        let label = match self {
            Typing => "typing",
            Delete => "delete",
            Select => "select",
            Commit => "commit",
            Enter => "enter",
            EnterCommit => "enter_commit",
            Chinese | English => {
                return json!({"type":"mode.changed","category":if matches!(self,Chinese){"chinese"}else{"english"}});
            }
            Focus => return json!({"type":"focus.changed"}),
            Committed(n) => return json!({"type":"input.committed","count":n}),
            Composition(v) => return json!({"type":"composition.changed","version":v.to_string()}),
            Candidates(v, i, n) => {
                return json!({"type":"candidates.changed","page":v.to_string(),"selected":i,"count":n});
            }
        };
        json!({"type":"key.handled","category":label})
    }
}
// The current target outlives a full feedback queue. Only the input thread
// changes it. The worker never holds this lock while writing to the observer.
pub(crate) struct Events {
    dropped: Arc<AtomicU64>,
    target: Arc<Mutex<(u64, String)>>,
    tx: mpsc::SyncSender<(u64, Event)>,
}
impl Events {
    pub fn start(root: PathBuf, work: PathBuf) -> Option<Self> {
        let (tx, rx) = mpsc::sync_channel(256);
        let target = Arc::new(Mutex::new((0u64, String::new())));
        let current = target.clone();
        let dropped = Arc::new(AtomicU64::new(0));
        let lost = dropped.clone();
        thread::Builder::new()
            .name("input-events".into())
            .spawn(move || {
                let exe = root.with_file_name(if cfg!(windows) {
                    "InkFlow-Plugins.exe"
                } else {
                    "lib/inkflow-plugins"
                });
                let home = work.with_file_name(if cfg!(windows) {
                    "studio"
                } else {
                    "inkflow-studio"
                });
                let catalog = home.join(project::CATALOG);
                let mut source = 0u64;
                let mut focused = String::new();
                let mut child = None::<std::process::Child>;
                let mut stamp = None;
                let mut reported = 0;
                let mut last_catalog_unread = true;
                let mut last = None::<Instant>;
                let mut enabled = false;
                let mut sequence = 0u64;
                loop {
                    let msg = match rx.recv_timeout(Duration::from_millis(500)) {
                        Ok(msg) => Some(msg),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(_) => break,
                    };
                    let changed = {
                        let state = current.lock().unwrap_or_else(|e| e.into_inner());
                        let changed = state.0 != source;
                        if changed {
                            source = state.0;
                            focused.clone_from(&state.1);
                        }
                        changed
                    };
                    if last.is_none_or(|t| t.elapsed() >= Duration::from_millis(200)) {
                        last = Some(Instant::now());
                        let next = std::fs::metadata(&catalog).and_then(|m| m.modified()).ok();
                        if last_catalog_unread || next != stamp {
                            last_catalog_unread = false;
                            stamp = next;
                            enabled = project::read(&home)
                                .is_some_and(|book| project::has_subscribers(&book));
                        }
                        if let Some(c) = child.as_mut()
                            && c.try_wait().ok().flatten().is_some()
                        {
                            child = None;
                        }
                        if !enabled && let Some(mut c) = child.take() {
                            c.stdin.take();
                            let _ = c.wait();
                        }
                        if enabled && child.is_none() {
                            let mut cmd = Command::new(&exe);
                            #[cfg(windows)]
                            {
                                use std::os::windows::process::CommandExt;
                                cmd.creation_flags(0x08000000);
                            }
                            reported = 0;
                            child = cmd
                                .arg("--observe")
                                .env("INKFLOW_INITIAL_APP", &focused)
                                .stdin(Stdio::piped())
                                .stdout(Stdio::null())
                                .stderr(Stdio::null())
                                .spawn()
                                .ok();
                        }
                    }
                    let Some(c) = &mut child else { continue };
                    let Some(out) = &mut c.stdin else { continue };
                    let total = lost.load(Ordering::Relaxed);
                    if total != reported {
                        if writeln!(
                            out,
                            "{}",
                            serde_json::json!({"type":"observer.dropped","count":total})
                        )
                        .is_err()
                        {
                            c.stdin.take();
                            continue;
                        }
                        reported = total;
                    }
                    let feedback = msg.and_then(|(id, e)| {
                        (id == source && !matches!(e, Event::Focus)).then_some(e)
                    });
                    for event in changed.then_some(Event::Focus).into_iter().chain(feedback) {
                        sequence += 1;
                        let mut v = event.data();
                        v["application"] = focused.as_str().into();
                        v["sequence"] = sequence.into();
                        if writeln!(out, "{v}").is_err() {
                            c.stdin.take();
                            break;
                        }
                    }
                }
                if let Some(mut c) = child {
                    c.stdin.take();
                    let _ = c.wait();
                }
            })
            .ok()?;
        Some(Self {
            target,
            tx,
            dropped,
        })
    }
    pub fn focus(&self, source: u64, app: &str) {
        let mut target = self.target.lock().unwrap_or_else(|e| e.into_inner());
        if source == 0 || target.0 == source {
            return;
        }
        *target = (source, app.to_owned());
        let _ = self.tx.try_send((source, Event::Focus));
    }
    pub fn blur(&self, source: u64) {
        let mut target = self.target.lock().unwrap_or_else(|e| e.into_inner());
        if source == 0 || target.0 != source {
            return;
        }
        *target = (0, String::new());
        let _ = self.tx.try_send((0, Event::Focus));
    }
    pub fn publish(&self, source: u64, event: Event) {
        if source != 0 {
            if let Err(mpsc::TrySendError::Full(_)) = self.tx.try_send((source, event)) {
                self.dropped.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}
