use rune_psychoscript::Script;
use serde_json::{Value, json};

pub fn script(script: &Script) -> Value {
    json!({
        "scriptLiveBytes": script.memory(),
        "scriptAllocatedBytes": script.allocated_bytes().total(),
        "scriptHostBytes": script.host_retained_bytes()
    })
}

pub fn publish(name: &str, value: Value) {
    let name = name.to_owned();
    let _ = rune::task::spawn_background("inkflow-memory", move || {
        if let Some(base) = crate::theme::preferences::data_dir() {
            let home = base.join(crate::theme::preferences::STUDIO);
            inkflow_services::save_memory_sample(&home, &name, value);
        }
    });
}
