//! User-initiated dictionary operations. JSON travels over stdin, never argv.
use inkflow_core::{config::Runtime, session::Session};
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    path::PathBuf,
};

fn scope_test(session: &mut Session, scheme: &str, req: &Value) -> Result<Value, String> {
    let keys = inkflow_core::schemes::find(scheme)
        .and_then(|s| s["sample"].as_str()).ok_or("无效拼音方案")?.as_bytes();
    let mut results = Vec::new();
    let apps = req["applications"].as_array().ok_or("缺少应用标识")?;
    let mut check = |app: &str, private: bool| -> Result<(), String> {
        session.focus(app);
        session.set_private(private);
        for &c in keys {
            session
                .key(c.into(), false, 0, 0)
                .map_err(|_| "模拟输入失败")?;
        }
        let has = |word: &str| session.page.words.iter().any(|s| s == word);
        let before = has("范围测试甲");
        let after = has("范围测试乙");
        let control = has("范围测试丙") != private;
        let first = session.page.words.first().cloned().ok_or("缺少试打候选")?;
        let result = session.key(32, false, 0, 0).map_err(|_| "模拟提交失败")?;
        results.push(
            json!({"application":app,"private":private,"before":before,"after":after,
            "global_control_ok":control,"commit_ok":result.commit.as_ref()==Some(&first)}),
        );
        Ok(())
    };
    for app in apps.iter().take(16) {
        check(app.as_str().ok_or("无效的应用标识")?, false)?;
    }
    check("", false)?;
    check(apps.first().and_then(Value::as_str).unwrap_or(""), true)?;
    Ok(Value::Array(results))
}

fn run() -> Result<Value, String> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let resources = args.next().ok_or("缺少词库资源")?;
    let profile = args
        .next()
        .filter(|p| p.is_absolute())
        .ok_or("个人词库路径无效")?;
    let req: Value = serde_json::from_reader(io::stdin().lock().take(8 * 1024 * 1024))
        .map_err(|_| "词库请求格式错误")?;
    let rt = Runtime::new(resources, profile, None).map_err(|_| "无法准备试打词库")?;
    let options = rt.options().map_err(|_| "词库范围配置无效")?;
    if req["action"] != "scope_test" || !options.program.is_empty() {
        return Err("词库范围试打仅支持内置方案".into());
    }
    let mut session = Session::new(std::rc::Rc::new(rt));
    scope_test(&mut session, &options.scheme, &req)
}
fn main() {
    match run() {
        Ok(v) => println!("{v}"),
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(1)
        }
    }
}
