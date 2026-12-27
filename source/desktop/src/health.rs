use super::*;
use zbus::blocking::{Connection, Proxy};

fn bus() -> Result<Connection> {
    let path = format!("/run/user/{}/bus", unsafe { libc::getuid() });
    if env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none()
        && env::var_os("XDG_RUNTIME_DIR").is_none()
        && Path::new(&path).exists()
    {
        return Ok(zbus::blocking::connection::Builder::address(
            format!("unix:path={path}").as_str(),
        )?
        .method_timeout(std::time::Duration::from_millis(950))
        .build()?);
    }
    Ok(zbus::blocking::connection::Builder::session()?
        .method_timeout(std::time::Duration::from_millis(950))
        .build()?)
}
fn pss(pid: &V) -> String {
    let Some(pid) = pid.as_u64() else {
        return "—".into();
    };
    let data = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).unwrap_or_default();
    data.lines()
        .find_map(|l| {
            l.strip_prefix("Pss:")?
                .split_whitespace()
                .next()?
                .parse::<f64>()
                .ok()
        })
        .map(|n| format!("{:.1} MiB", n / 1024.))
        .unwrap_or_else(|| "—".into())
}
pub fn command(cmd: &str) -> Result<V> {
    let conn = bus()?;
    let proxy = Proxy::new(
        &conn,
        "org.fcitx.Fcitx5",
        "/org/fcitx/Fcitx5/InkFlow",
        "org.inkflow.Diagnostics",
    )?;
    match cmd {
        "ReloadDisplay" => {
            let _: () = proxy.call(cmd, &())?;
            Ok(V::Null)
        }
        "RestartPanel" => {
            let ok: bool = proxy.call(cmd, &())?;
            ensure!(ok, "候选窗还未连接");
            Ok(json!(true))
        }
        "Status" => {
            let raw: String = proxy.call(cmd, &()).context("请先切换到 InkFlow")?;
            let mut data: V = serde_json::from_str(&raw)?;
            data["panel_memory"] = json!(pss(&data["panel"]));
            data["fcitx_memory"] = json!(pss(&data["host"]));
            Ok(data)
        }
        _ => bail!("未知命令"),
    }
}
pub fn summary() -> Result<V> {
    let v = command("Status")?;
    Ok([
        "renderer",
        "backend",
        "ready",
        "bound",
        "recovering",
        "fallback",
        "failures",
        "errors",
        "panel_memory",
        "fcitx_memory",
        "keys",
        "frames",
    ]
    .into_iter()
    .map(|k| (k.to_string(), v[k].clone()))
    .collect())
}
