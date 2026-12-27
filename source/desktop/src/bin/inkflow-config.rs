//! Local package maintenance and the existing theme.sh CLI. Not exposed as MCP tools.
use anyhow::{Result, bail, ensure};
use inkflow_desktop::{Store, read, themes};
use serde_json::json;

fn main() -> Result<()> {
    let store = Store::open()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    ensure!(store.installed(), "请先安装 InkFlow");
    match args.as_slice() {
        ["--publish"] | ["--restore"] => {
            let _guard = store.lock()?;
            let p = store.prefs();
            store.publish(&p, &json!({"settings":{},"shortcuts":{}}))?;
            if args[0] == "--restore"
                && let Some(key) = store.load("selection.json").as_str()
            {
                if themes::id(key) && store.files(key).is_ok() {
                    store.select(key)?;
                }
            }
        }
        [] | ["list"] => {
            for (k, n) in store.theme_list() {
                println!("{} {k} {n}", if k == store.current() { "*" } else { " " });
            }
            println!("主题目录 {}", store.base.join("themes").display());
            if let Ok(status) = read(&store.base.join("state/ui.json"), 16384) {
                println!("{status}");
            }
        }
        ["new", name] => {
            store.create_theme(name)?;
            println!(
                "编辑 {}",
                store
                    .base
                    .join("themes")
                    .join(name)
                    .join("index.tsx")
                    .display()
            );
        }
        ["check", rest @ ..] => {
            let keys = if rest.is_empty() {
                store.theme_list().into_iter().map(|(k, _)| k).collect()
            } else {
                rest.iter().map(|s| s.to_string()).collect::<Vec<_>>()
            };
            for k in keys {
                store.check_theme(&store.files(&k)?)?;
                println!("{k} OK");
            }
        }
        [key] => {
            store.switch_theme(Some(key), None, false, false)?;
            println!("已选择 {key}");
        }
        _ => bail!("用法  bash theme.sh [list | 主题目录名 | new 新名称 | check [主题目录名]]"),
    }
    Ok(())
}
