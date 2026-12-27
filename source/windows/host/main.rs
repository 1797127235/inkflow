// One engine thread owns the shared model and all non-Send MSIME sessions.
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
#[cfg(any(windows, test))]
#[path = "../ipc/wire.rs"]
mod wire;

fn open(resources: PathBuf, work: PathBuf, check: bool) -> Result<Rc<Runtime>, String> {
    // --check never opens a user dictionary. Personal data is opt-in for live sessions.
    let personal = (!check).then(|| work.with_file_name("user"));
    let runtime = Rc::new(
        Runtime::new(resources, work, personal)
            .map_err(|e| format!("dictionary initialization failed ({e})"))?,
    );
    let mut preview = Session::new(runtime.clone());
    if !check {
        // Prepare the configured profile before accepting the first timed TSF
        // request. Never commit synthetic text to the user's dictionary.
        runtime.prepare(true);
        preview
            .key(b'n'.into(), false, 0, 0)
            .map_err(|e| format!("engine startup failed ({e})"))?;
        preview.clear();
        return Ok(runtime);
    }
    for key in b"nihao " {
        let (result, _) = preview
            .key(u32::from(*key), false, 0, 0)
            .map_err(|e| format!("engine startup failed ({e})"))?;
        if *key == b' ' && result.commit.as_deref() != Some("你好") {
            return Err("failed to commit nihao".into());
        }
    }
    Ok(runtime)
}

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 3 && args[0] == "--check" {
        let rt = open(args[1].clone().into(), args[2].clone().into(), true)?;
        let mut session = Session::new(rt);
        for key in b"nihao1" {
            let (result, _) = session
                .key(u32::from(*key), false, 0, 0)
                .map_err(|_| "key failed")?;
            if *key == b'1' && result.commit.as_deref() != Some("你好") {
                return Err("numeric selection failed".into());
            }
        }
        println!("InkFlow core OK");
        return Ok(());
    }
    #[cfg(windows)]
    if args.is_empty() {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let work = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("missing LOCALAPPDATA")?)
            .join("InkFlow")
            .join("work");
        let rt = open(exe.with_file_name("resources"), work, false)?;
        supervise_panel(exe.with_file_name("InkFlow-Panel.exe"));
        return server::run(rt).map_err(|e| e.to_string());
    }
    Err("usage: InkFlow-Host [--check RESOURCES DISPOSABLE_WORK]".into())
}
