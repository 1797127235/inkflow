//! Compare native order and InkFlow's visible page using the same resources and user settings.
use inkflow_core::{config::Runtime, session::Session};
use std::{collections::BTreeMap, rc::Rc, time::Instant};

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(args.len(), 4, "run bash tests/quality.sh [corpus.tsv]");
    let rt = Rc::new(Runtime::new(args[1].clone().into(), args[2].clone().into(), None).unwrap());
    let opts = rt.options().native(rt.paths(false).unwrap());
    let mut native = msime_engine::Session::new(opts).unwrap();
    let mut ink = Session::new(rt);
    let mut totals = BTreeMap::new();
    let mut times = vec![];
    let mut wrong = 0;
    let mut eligible = 0;
    // Separate, unpersonalized control. Compare only known clean spellings.
    let control_root = std::path::Path::new(&args[2]).join("no-correction");
    std::fs::create_dir(&control_root).unwrap();
    std::fs::write(control_root.join("input.conf"), "correct=0\n").unwrap();
    let mut control = Session::new(Rc::new(
        Runtime::new(args[1].clone().into(), control_root, None).unwrap(),
    ));
    for line in std::fs::read_to_string(&args[3])
        .unwrap()
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let fields: Vec<_> = line.split('\t').collect();
        let [category, keys, want] = fields[..] else {
            panic!("expected category, keys and target separated by tabs")
        };
        assert!(!keys.is_empty() && keys.bytes().all(|b| b.is_ascii_alphabetic() || b == 39));
        ink.clear();
        native.command(msime_engine::Command::Cancel);
        native.reset_context();
        for key in keys.bytes() {
            assert!(native.character(key, false).handled, "{keys}");
            let start = Instant::now();
            let (result, code) = ink.key(key.into(), false, 0, 0).unwrap();
            times.push(start.elapsed().as_micros());
            assert!(
                result.handled && code == 0 && result.commit.is_none(),
                "{keys}"
            );
        }
        let snap = native.display_snapshot();
        let raw: Vec<_> = snap
            .candidates
            .iter()
            .take(5)
            .map(|c| c.word.as_str())
            .collect();
        let shown = &ink.page.words;
        let first = shown.first().map(String::as_str).unwrap_or("");
        let rank = [
            raw.first() == Some(&want),
            raw.contains(&want),
            first == want,
            shown.iter().take(5).any(|s| s == want),
        ];
        for group in [category, "ALL"] {
            let row = totals.entry(group.to_string()).or_insert([0usize; 5]);
            row[0] += 1;
            for (slot, hit) in row[1..].iter_mut().zip(rank) {
                *slot += usize::from(hit);
            }
        }
        if category == "normal" {
            control.clear();
            for key in keys.bytes() {
                control.key(key.into(), false, 0, 0).unwrap();
            }
            if control.page.words.first().is_some_and(|word| word == want) {
                eligible += 1;
                wrong += usize::from(first != want);
            }
        }
        println!(
            "{category}\t{keys}\t{want}\t{}\t{}",
            raw.join("|"),
            shown.join("|")
        );
    }
    println!("group n native@1 native@5 ink@1 ink@5");
    for (name, [n, a, b, c, d]) in totals {
        println!("{name} {n} {a} {b} {c} {d}");
    }
    assert!(!times.is_empty(), "empty corpus");
    times.sort_unstable();
    println!(
        "false_corrections={wrong}/{eligible} keys={} p95_us={}",
        times.len(),
        times[(times.len() * 95).div_ceil(100) - 1]
    );
    // Includes the native session, both InkFlow sessions and the harness.
    if let Ok(stats) = std::fs::read_to_string("/proc/self/smaps_rollup")
        && let Some(pss) = stats.lines().find(|l| l.starts_with("Pss:"))
    {
        println!("benchmark_process_{pss}");
    }
}
