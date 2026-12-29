//! Measure visible Rime candidates through the same Rust API used by the host.
use inkflow_core::{config::Runtime, session::Session};
use std::{collections::BTreeMap, rc::Rc, time::Instant};

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(args.len(), 4, "quality <resources> <work> <corpus.tsv>");
    let rt = Rc::new(Runtime::new(args[1].clone().into(), args[2].clone().into(), None).unwrap());
    rt.prepare(false);
    let mut session = Session::new(rt);
    let mut totals = BTreeMap::new();
    let mut times = vec![];
    let corpus = std::fs::read_to_string(&args[3]).unwrap();
    for line in corpus
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let fields: Vec<_> = line.split('\t').collect();
        let [category, keys, want] = fields[..] else {
            panic!("expected category, keys and target")
        };
        assert!(!keys.is_empty() && keys.bytes().all(|b| b.is_ascii_alphabetic() || b == 39));
        session.clear();
        for key in keys.bytes() {
            let start = Instant::now();
            let result = session.key(key.into(), false, 0, 0).unwrap();
            times.push(start.elapsed().as_micros());
            assert!(result.handled && result.commit.is_none());
        }
        let words = &session.page.words;
        for group in [category, "ALL"] {
            let row = totals.entry(group).or_insert([0usize; 3]);
            row[0] += 1;
            row[1] += usize::from(words.first().is_some_and(|w| w == want));
            row[2] += usize::from(words.iter().take(5).any(|w| w == want));
        }
    }
    for (group, [n, top, first_five]) in totals {
        println!("{group}: top1 {top}/{n} top5 {first_five}/{n}");
    }
    times.sort_unstable();
    println!(
        "{} keys, Rust session + worker p95 {} us",
        times.len(),
        times[times.len() * 95 / 100]
    );
}
