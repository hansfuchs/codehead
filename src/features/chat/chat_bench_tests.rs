use super::*;

#[test]
#[ignore = "manual draw benchmark"]
fn bench_draw() {
    let Ok(id) = std::env::var("CODEHEAD_BENCH") else {
        return;
    };

    let mut thread = Thread::default();

    for error in crate::engine::store::events(&id) {
        thread.push(&error);
    }

    thread.id = id;

    let all: HashSet<usize> = (0..=thread.runs).collect();
    let none = HashSet::new();

    for (name, runs) in [("folded", &none), ("open runs", &all)] {
        for look in [Look::Bubbles, Look::Lines] {
            benchmark_case(&thread, name, runs, &none, look);
        }
    }
}

fn bench_draw_once(thread: &Thread, look: Look, fold: Fold<'_>, ms: &mut Vec<f64>, rows: &mut usize) {
    let at = std::time::Instant::now();
    let drawn = draw(thread, look, 120, &Colors::new(), &[], &fold, &Picker::default());

    ms.push(at.elapsed().as_secs_f64() * 1000.0);
    *rows = drawn.rows.len();
}

fn benchmark_case(thread: &Thread, name: &str, runs: &HashSet<usize>, none: &HashSet<usize>, look: Look) {
    let fold = Fold {
        runs,
        all_runs: false,
        thoughts: Thoughts::Folded,
        open_thoughts: none,
        all_thoughts: false,
        parts: &HashSet::new(),
        steps: &HashSet::new(),
    };
    let mut ms = Vec::new();
    let mut rows = 0;

    for _ in 0..3 {
        bench_draw_once(thread, look, fold, &mut ms, &mut rows);
    }

    eprintln!(
        "{look:?} {name}: {} items, {rows} rows, ms per draw: {:.1} / {:.1} / {:.1}",
        thread.items.len(),
        ms[0],
        ms[1],
        ms[2]
    );
}

#[test]
#[ignore = "prints a real thread: CODEHEAD_LOG=<events.jsonl> [CODEHEAD_OPEN=1]"]
fn print_thread() {
    let Ok(path) = std::env::var("CODEHEAD_LOG") else {
        return;
    };

    let width = std::env::var("CODEHEAD_WIDTH")
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(120);

    let mut thread = Thread::default();

    for line in std::fs::read_to_string(path).unwrap().lines() {
        if let Ok(event) = serde_json::from_str(line) {
            thread.push(&event);
        }
    }

    let fold = Fold {
        runs: &HashSet::new(),
        all_runs: std::env::var("CODEHEAD_OPEN").is_ok(),
        thoughts: Thoughts::Folded,
        open_thoughts: &HashSet::new(),
        all_thoughts: false,
        parts: &HashSet::new(),
        steps: &HashSet::new(),
    };

    let drawn = draw(
        &thread,
        Look::Lines,
        width,
        &Colors::new(),
        &[],
        &fold,
        &Picker::default(),
    );

    for row in &drawn.rows {
        println!("{}", row.line);
    }
}
