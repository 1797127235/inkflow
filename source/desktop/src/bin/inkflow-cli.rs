//! Non-interactive local transport for the same typed requests as MCP.
use anyhow::{Context, Result, ensure};
use inkflow_desktop::operations::{NAMES, Operations};
use serde_json::{Value, json};
use std::{
    env,
    fs::File,
    io::{self, Read},
};

fn run() -> Result<Value> {
    let mut args = env::args().skip(1).peekable();
    if args.peek().is_none_or(|s| s == "--help" || s == "help") {
        return Ok(
            json!({"commands": NAMES.iter().map(|s|s.replacen('_'," ",1).replace('_',"-")).collect::<Vec<_>>(),
            "usage":"inkflow <group> <command> [--input request.json|-] [--field value] [--json] [--help]"}),
        );
    }
    let command = format!(
        "{}_{}",
        args.next().unwrap(),
        args.next().context("missing command")?.replace('-', "_")
    );
    let schema = Operations::schema(&command)?;
    let mut params = json!({});
    let mut input = None;
    let mut file = None;
    if command == "project_package" && args.peek().is_some_and(|a| !a.starts_with('-')) {
        params["operation"] = json!(args.next());
    }
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--help" | "--schema" => return Ok(schema),
            "--json" => continue,
            "--input" => {
                ensure!(input.is_none(), "duplicate input");
                input = Some(args.next().context("missing input")?);
                continue;
            }
            "--file" if command == "project_package" => {
                ensure!(file.is_none(), "duplicate file");
                file = Some(args.next().context("missing file")?);
                continue;
            }
            _ => {}
        }
        let field = flag
            .strip_prefix("--")
            .context("expected --field")?
            .replace('-', "_");
        let spec = &schema["properties"][&field];
        ensure!(
            !spec.is_null() && params.get(&field).is_none(),
            "unknown or duplicate field {field}"
        );
        let value = args.next().context("missing value")?;
        let ty = &spec["type"];
        params[field] = if ty == "string"
            || ty
                .as_array()
                .is_some_and(|k| k.iter().any(|v| v == "string"))
            || spec.get("$ref").is_some()
        {
            json!(value)
        } else {
            serde_json::from_str(&value).unwrap_or_else(|_| json!(value))
        };
    }
    if let Some(path) = input {
        let read: Box<dyn Read> = if path == "-" {
            ensure!(file.as_deref() != Some("-"), "stdin already in use");
            Box::new(io::stdin())
        } else {
            Box::new(File::open(path)?)
        };
        let Value::Object(request) = serde_json::from_reader(read)? else {
            anyhow::bail!("expected request object");
        };
        for (k, v) in request {
            ensure!(params.get(&k).is_none(), "duplicate field {k}");
            params[k] = v;
        }
    }
    let ops = Operations::open()?;
    if let Some(path) = file {
        return ops.local_package(serde_json::from_value(params)?, &path);
    }
    ops.dispatch(&command, params)
}
fn main() {
    match run() {
        Ok(v) => println!("{v}"),
        Err(e) => {
            eprintln!("{}", inkflow_desktop::operations::error(&e));
            std::process::exit(1)
        }
    }
}
