// Non-blocking handoff. Process discovery, JSON and pipe writes stay off
// the input thread. No editor text, physical key or candidate is copied.
#[path = "../../plugins/project.rs"]
mod project;
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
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
pub(crate) struct Events(mpsc::SyncSender<(String, Event)>);
impl Events {
    pub fn start(root: PathBuf, work: PathBuf) -> Option<Self> {
        let (tx, rx) = mpsc::sync_channel::<(String, Event)>(256);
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
                let mut focused = String::new();
                let mut child = None::<std::process::Child>;
                let mut stamp = None;
                let mut last = None::<Instant>;
                let mut enabled = false;
                let mut sequence = 0u64;
                loop {
                    let msg = match rx.recv_timeout(Duration::from_millis(500)) {
                        Ok(msg) => Some(msg),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(_) => break,
                    };
                    if let Some((app, _)) = &msg
                        && focused != *app
                    {
                        focused.clone_from(app);
                    }
                    if last.is_none_or(|t| t.elapsed() >= Duration::from_millis(200)) {
                        last = Some(Instant::now());
                        let next = std::fs::metadata(&catalog).and_then(|m| m.modified()).ok();
                        if next != stamp {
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
                    if let (Some(c), Some((app, event))) = (&mut child, msg)
                        && let Some(out) = &mut c.stdin
                    {
                        sequence += 1;
                        let mut v = event.data();
                        v["application"] = app.into();
                        v["sequence"] = sequence.into();
                        if writeln!(out, "{v}").is_err() {
                            c.stdin.take();
                        }
                    }
                }
                if let Some(mut c) = child {
                    c.stdin.take();
                    let _ = c.wait();
                }
            })
            .ok()?;
        Some(Self(tx))
    }
    pub fn publish(&self, app: &str, event: Event) {
        let _ = self.0.try_send((app.to_owned(), event));
    }
}
