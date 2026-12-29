//! Local package maintenance and the existing theme.sh CLI. Not exposed as MCP tools.
use anyhow::{Result, bail, ensure};
use inkflow_desktop::{
    Store,
    locale::{select, tr},
    read, themes,
};
use std::path::Path;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    if args.as_slice() == ["--language"] {
        println!("{}", inkflow_desktop::locale::resolve("auto"));
        return Ok(());
    }
    let store = Store::open()?;
    select(
        store.prefs()?["settings"]["ui_language"]
            .as_str()
            .unwrap_or("auto"),
    );
    ensure!(store.installed(), "{}", tr("请先安装 InkFlow"));
    match args.as_slice() {
        ["--restore"] => {
            store.initialize()?;
            if let Some(key) = store.selection()?.as_deref()
                && themes::id(key) && store.files(key).is_ok()
            {
                store.switch_theme(Some(key), None, false, false)?;
            }
        }
        [] | ["list"] => {
            let current = store.current()?;
            for (k, n) in store.theme_list() {
                let n = if themes::STOCK.contains(&k.as_str()) {
                    tr(&n)
                } else {
                    &n
                };
                println!("{} {k} {n}", if k == current { "*" } else { " " });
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
        ["import", key, path] => {
            store.switch_theme(Some(key), Some(themes::read_package(Path::new(path))?), false, false)?;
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
