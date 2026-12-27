//! Local package maintenance and the existing theme.sh CLI. Not exposed as MCP tools.
use anyhow::{Result, bail, ensure};
use inkflow_desktop::{
    Store,
    locale::{select, tr},
    read, themes,
};
use serde_json::json;

fn main() -> Result<()> {
    let store = Store::open()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    select(
        store.prefs()["settings"]["ui_language"]
            .as_str()
            .unwrap_or("auto"),
    );
    ensure!(store.installed(), "{}", tr("请先安装 InkFlow"));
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
                let n = if themes::STOCK.contains(&k.as_str()) {
                    tr(&n)
                } else {
                    &n
                };
                println!("{} {k} {n}", if k == store.current() { "*" } else { " " });
            }
            println!("{} {}", tr("主题目录"), store.base.join("themes").display());
            if let Ok(status) = read(&store.base.join("state/ui.json"), 16384) {
                println!("{status}");
            }
        }
        ["new", name] => {
            store.create_theme(name)?;
            println!(
                "{} {}",
                tr("编辑"),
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
            println!("{} {key}", tr("已选择"));
        }
        _ => bail!(
            "{}",
            tr("用法  bash theme.sh [list | 主题目录名 | new 新名称 | check [主题目录名]]")
        ),
    }
    Ok(())
}
