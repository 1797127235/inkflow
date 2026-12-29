//! Only check the current Windows session's endpoints. Never request input data.
#[allow(dead_code)]
#[path = "../../bindings/generated/pipe.rs"]
mod pipe;
use super::*;
#[link(name = "kernel32")]
unsafe extern "system" {
    fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
    fn WaitNamedPipeW(name: *const u16, timeout: u32) -> i32;
}
pub fn command(cmd: &str) -> Result<V> {
    if cmd == "ReloadDisplay" {
        return Ok(V::Null);
    }
    ensure!(cmd == "Status", "未知命令");
    let mut session = 0;
    ensure!(
        unsafe { ProcessIdToSessionId(std::process::id(), &mut session) } != 0,
        "无法读取会话"
    );
    let online = |kind: &str| {
        let name: Vec<u16> = format!(r"\\.\pipe\InkFlow-{kind}-{session}")
            .encode_utf16()
            .chain([0])
            .collect();
        unsafe { WaitNamedPipeW(name.as_ptr(), 50) != 0 }
    };
    let store = Store::open()?;
    let p = store.prefs()?;
    Ok(json!({"host":online(pipe::PIPE_VERSION),"ready":online(pipe::PANEL_VERSION),"renderer":p["settings"]["renderer"]}))
}
pub fn summary() -> Result<V> {
    command("Status")
}
