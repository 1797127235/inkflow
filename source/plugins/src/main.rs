//! The process owns script state. Only explicit actions can edit an input context.
use inkflow_plugins::{catalog, diagnostics::Report, project, socket::Socket};
mod channels;
mod edit;
mod local;
mod observe;
#[allow(dead_code)]
#[path = "../../desktop/src/preferences.rs"]
mod preferences;
use inkflow_services::{Audio, Pending};
use psychoscript::{LiveSession, Root, Val};
use serde_json::{Value as V, json};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Arc,
};
fn command(name: &str) -> Option<Command> {
    let mut cmd = Command::new(std::env::current_exe().ok()?.with_file_name(name));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.env_remove("INKFLOW_INITIAL_APP")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    Some(cmd)
}
struct Paths {
    home: PathBuf,
    work: PathBuf,
}
impl Paths {
    fn catalog_stamp(&self) -> Option<std::time::SystemTime> {
        std::fs::metadata(self.home.join(project::CATALOG))
            .and_then(|m| m.modified())
            .ok()
    }
}
struct Instance {
    native: inkflow_services::native::Workers,
    notices: std::sync::mpsc::Receiver<V>,
    report: Report,
    socket: Option<Socket>,
    failure: Option<V>,
    app: String,
    home: PathBuf,
    vm: LiveSession,
    root: Root,
    source: V,
    settings: V,
    jobs: Arc<V>,
    state: V,
    path: PathBuf,
    dirty: bool,
}
impl Instance {
    fn new(paths: &Paths, b: &V, id: &str, scope: &str, app: &str) -> Option<Self> {
        let source = &b["items"][id];
        let report = Report::begin(&paths.home, source, scope)?;
        Self::load(paths, b, id, scope, app, report)
    }
    fn load(
        paths: &Paths,
        b: &V,
        id: &str,
        scope: &str,
        app: &str,
        mut report: Report,
    ) -> Option<Self> {
        let source = &b["items"][id];
        let program = project::source(&paths.home, source).ok()?;
        let (vm, root) = inkflow_plugins::prepare(&program).ok()?;
        let path = paths
            .home
            .join("state")
            .join(id)
            .join(format!("{scope}.json"));
        let state = match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice::<V>(&bytes) {
                Ok(v) if v.is_object() => v,
                _ => {
                    report.fail("state_invalid", "state");
                    return None;
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound && !path.is_symlink() => json!({}),
            Err(_) => {
                report.fail("state_read", "state");
                return None;
            }
        };
        let jobs = Arc::new(project::jobs(&program)?);
        report.phase("running");
        let (native, notices) = inkflow_services::native::Workers::new(
            id,
            source["workers"].is_object() && source["views"].is_object(),
        );
        Some(Self {
            native,
            notices,
            report,
            socket: None,
            failure: None,
            home: paths.home.clone(),
            app: app.into(),
            vm,
            root,
            source: source.clone(),
            settings: project::settings(b, id),
            jobs,
            state,
            path,
            dirty: false,
        })
    }
    fn event(&mut self, mut e: V) -> Option<V> {
        self.report.event(&e);
        if let Some(id) = e["name"].as_str()
            && e["type"] == "job.failed"
        {
            if let Some(provider) = self.source["imports"][id]["plugin"].as_str() {
                self.report
                    .error(e["reason"].as_str().unwrap_or("job_failed"), provider)
            }
        }
        e["settings"] = self.settings.clone();
        e["state"] = self.state.clone();
        let r = self
            .vm
            .enter(|ctx| {
                let f = ctx.get_root(self.root)?;
                let input = ctx.string(&e.to_string());
                let result = ctx.call(f, Val::undefined(), &[input]).ok()?;
                let text = ctx.text(result)?;
                if text.len() > 65536 {
                    return None;
                }
                serde_json::from_str::<V>(&text).ok().filter(V::is_object)
            })
            .ok()
            .flatten()
            .or_else(|| {
                self.report.fail("script_failed", "entry");
                None
            })?;
        if let Some(v) = r.get("state") {
            if !v.is_object() {
                self.report.fail("script_failed", "state");
                return None;
            }
            self.state = v.clone();
            self.dirty = true;
        }
        Some(r)
    }
    fn save(&mut self) -> Option<()> {
        if !std::mem::take(&mut self.dirty) {
            return Some(());
        }
        let result = (|| {
            let parent = self.path.parent()?;
            std::fs::create_dir_all(parent).ok()?;
            let mut file = tempfile::NamedTempFile::new_in(parent).ok()?;
            serde_json::to_writer(&mut file, &self.state).ok()?;
            file.persist(&self.path).ok()?;
            Some(())
        })();
        if result.is_none() {
            self.report.fail("state_write", "state");
        }
        result
    }
    fn socket_command(
        &mut self,
        work: &Path,
        cmd: &V,
        audio: &mut Option<Audio>,
    ) -> Result<(), &'static str> {
        if let Some(name) = cmd["open"].as_str() {
            if self.socket.is_some() {
                return Err("socket_busy");
            }
            self.socket = Some(Socket::open(work, &self.source, name)?);
            return Ok(());
        }
        let data = if cmd["audio"] == true {
            audio.take().map(|a| a.bytes)
        } else {
            None
        };
        self.socket
            .as_ref()
            .ok_or("socket_missing")?
            .send(cmd, data)
    }
    fn dispatch_socket(&mut self, work: &Path, r: &V, audio: &mut Option<Audio>) {
        if let Some(cmd) = r.get("socket")
            && let Err(reason) = self.socket_command(work, cmd, audio)
        {
            self.socket = None;
            self.failure = Some(json!({"type":"socket.failed","reason":reason,"name":cmd["open"]}));
        }
    }
    fn incoming(&mut self) -> Option<V> {
        if let Some(error) = self.failure.take() {
            return Some(error);
        }
        if let Ok(e) = self.notices.try_recv() {
            return Some(e);
        }
        let e = self.socket.as_mut()?.poll()?;
        if e["type"] == "socket.closed" || e["type"] == "socket.failed" {
            self.socket = None
        }
        Some(e)
    }
    fn start(&self, work: &Path, job: &V, audio: Option<Audio>) -> Option<Pending> {
        let id = job["name"].as_str()?;
        let input = job["input"].as_str().unwrap_or_default();
        if let Some(link) = self.source["imports"].get(id) {
            let b = project::read(&self.home)?;
            let (source, name) = match catalog::provider(&b, link, &self.app) {
                Ok(v) => v,
                Err(reason) => return Some(Pending::failed(reason)),
            };
            // Only the declared text argument crosses the boundary. The provider
            // owns the script, its resources and its connection namespace.
            let jobs = Arc::new(project::jobs(&project::source(&self.home, source).ok()?)?);
            return Some(Pending::plugin(
                jobs,
                work.to_owned(),
                format!("{name}\n{input}"),
                None,
                Some(self.native.clone()),
            ));
        }
        if !self.jobs["scripts"][id].is_string() {
            return Some(Pending::failed("job_missing"));
        }
        Some(Pending::plugin(
            self.jobs.clone(),
            work.to_owned(),
            format!("{id}\n{input}"),
            audio,
            Some(self.native.clone()),
        ))
    }
}
impl Drop for Instance {
    fn drop(&mut self) {
        let _ = self.save();
        self.native.clear();
    }
}
fn run() -> Option<()> {
    let base = preferences::data_dir()?;
    let paths = Paths {
        home: base.join(preferences::STUDIO),
        work: base.join(if cfg!(windows) { "work" } else { "inkflow" }),
    };
    if std::env::args().nth(1).as_deref() == Some("--observe") {
        observe::run(paths)
    } else {
        edit::run(paths)
    }
}
fn main() {
    if run().is_none() {
        let _ = writeln!(io::stdout(), "Etask");
    }
}
