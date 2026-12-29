// The host owns the Rime worker handles and input contexts on one thread.
// A pipe is a single input context. Closing it also discards its preedit.
use inkflow_core::{config::Runtime, session::Session};
use std::{path::PathBuf, rc::Rc};

#[cfg(windows)]
#[path = "../ipc/listener.rs"]
mod listener;
#[cfg(windows)]
mod server;

#[cfg(windows)]
fn supervise_panel(path: PathBuf) {
    use std::os::windows::process::CommandExt;
    use std::{
        process::{Command, Stdio},
        thread,
        time::Duration,
    };
    // Closing the parent end of stdin also stops the worker on abrupt host exit.
    thread::spawn(move || {
        let mut delay = 1;
        loop {
            let mut command = Command::new(&path);
            // A failed driver must not put input into a GPU crash loop.
            if delay > 1 {
                command.env("INKFLOW_RENDERER", "cpu");
            }
            let Ok(mut child) = command
                .arg("--serve")
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn()
            else {
                return;
            };
            let _lifetime = child.stdin.take();
            let _ = child.wait();
            thread::sleep(Duration::from_secs(delay));
            delay = (delay * 2).min(15);
        }
    });
}
#[cfg(windows)]
#[path = "../ipc/wire.rs"]
mod wire;

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    #[cfg(windows)]
    if args.is_empty() {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let work = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("missing LOCALAPPDATA")?)
            .join("InkFlow")
            .join("work");
        let user = work.with_file_name("user");
        let rt = Rc::new(Runtime::new(exe.with_file_name("resources"), work, Some(user))
            .map_err(|e| format!("dictionary initialization failed ({e})"))?);
        rt.prepare(true);
        supervise_panel(exe.with_file_name("InkFlow-Panel.exe"));
        return server::run(rt).map_err(|e| e.to_string());
    }
    Err("usage: InkFlow-Host".into())
}
