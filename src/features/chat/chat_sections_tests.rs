//! A thread of 1 agent for the tests of its rows: calls in, the drawn rows out.

use super::*;
use crate::engine::store::effect::{Effect, Head, Ran, Touched, What};

pub(in crate::features::chat) struct Scene {
    pub thread: Thread,
    pub width: u16,
    pub look: Look,
    pub(in crate::features::chat) now: u64,
    calls: usize,
    open: HashSet<usize>,
    parts: HashSet<(usize, usize)>,
    steps: HashSet<usize>,
}

impl Scene {
    pub(in crate::features::chat) fn new() -> Self {
        Self {
            thread: Thread::default(),
            width: 100,
            look: Look::Lines,
            now: 1_000_000,
            calls: 0,
            open: HashSet::new(),
            parts: HashSet::new(),
            steps: HashSet::new(),
        }
    }

    pub(in crate::features::chat) fn push(&mut self, kind: Kind) {
        self.thread.push(&Event {
            ts: self.now,
            agent: Some("ada".into()),
            kind,
        });
    }

    /// An event of codehead itself, SECONDS after the last one.
    pub(in crate::features::chat) fn codehead(&mut self, seconds: u64, kind: Kind) {
        self.now += seconds * 1_000;
        self.thread.push(&Event {
            ts: self.now,
            agent: None,
            kind,
        });
    }

    pub(in crate::features::chat) fn say(&mut self, text: &str) {
        self.push(Kind::Text { text: text.into() });
    }

    pub(in crate::features::chat) fn start(&mut self, name: &str, input: serde_json::Value) -> String {
        self.calls += 1;

        let id = format!("c{}", self.calls);

        self.push(Kind::Tool {
            id: id.clone(),
            name: name.into(),
            input,
        });

        id
    }

    /// Call ID ends after 2 seconds.
    pub(in crate::features::chat) fn end(&mut self, id: &str, ok: bool, output: &str) {
        self.now += 2_000;
        self.push(Kind::ToolResult {
            id: id.into(),
            ok,
            output: output.into(),
        });
    }

    pub(in crate::features::chat) fn tool(&mut self, name: &str, input: serde_json::Value, output: &str) {
        let id = self.start(name, input);

        self.end(&id, true, output);
    }

    pub(in crate::features::chat) fn bash(&mut self, command: &str, output: &str) {
        self.tool("Bash", json!({ "command": command }), output);
    }

    /// COMMAND ends with exit 1, as Claude Code tells it.
    pub(in crate::features::chat) fn red(&mut self, command: &str, output: &str) {
        let id = self.start("Bash", json!({ "command": command }));

        self.end(&id, false, &format!("Exit code 1\n{output}"));
    }

    /// COMMAND, and what codehead saw of it.
    pub(in crate::features::chat) fn saw(&mut self, command: &str, output: &str, effect: Effect) {
        let id = self.start("Bash", json!({ "command": command }));

        self.push(Kind::Effect(Effect {
            id: id.clone(),
            ..effect
        }));
        self.end(&id, true, output);
    }

    /// COMMAND, FILES changed by it.
    pub(in crate::features::chat) fn changes(&mut self, command: &str, files: &[Touched]) {
        let files = files.to_vec();

        self.saw(
            command,
            "",
            Effect {
                files,
                ..Effect::default()
            },
        );
    }

    pub(in crate::features::chat) fn edit(&mut self, path: &str, old: &str, new: &str) {
        self.tool(
            "Edit",
            json!({"file_path": path, "old_string": old, "new_string": new}),
            "ok",
        );
    }

    /// The keys of the runs that draw rows, in order.
    fn keys(&self) -> Vec<usize> {
        let drawn = self.drawn();

        let shown = |key: usize| {
            drawn
                .hits
                .values()
                .any(|hit| matches!(hit, Hit::Run(shown) if *shown == key))
        };

        self.thread
            .items
            .iter()
            .flat_map(|item| match item {
                Item::Run(run) if shown(run.key) => vec![run.key],
                Item::Message(message) => vec![message.key],
                Item::House(house) => (house.key..=house.key + house.runs.len())
                    .filter(|key| shown(*key))
                    .collect(),
                _ => Vec::new(),
            })
            .collect()
    }

    pub(in crate::features::chat) fn toggle(&mut self, nth: usize) -> usize {
        let key = self.keys()[nth];

        if !self.open.remove(&key) {
            self.open.insert(key);
        }

        key
    }

    /// The last hairline with something under it opens.
    pub(in crate::features::chat) fn toggle_note(&mut self) {
        let key = self.thread.items.iter().rev().find_map(|item| match item {
            Item::Note(note) if note.key > 0 => Some(note.key),
            _ => None,
        });

        self.open.extend(key);
    }

    pub(in crate::features::chat) fn part(&mut self, nth: usize, part: usize) {
        let key = self.keys()[nth];

        self.parts.insert((key, part));
    }

    pub(in crate::features::chat) fn steps(&mut self, nth: usize) {
        let key = self.keys()[nth];

        self.steps.insert(key);
    }

    pub(in crate::features::chat) fn drawn(&self) -> Drawn {
        let none = HashSet::new();
        let fold = Fold {
            runs: &self.open,
            all_runs: false,
            thoughts: Thoughts::Hidden,
            open_thoughts: &none,
            all_thoughts: false,
            parts: &self.parts,
            steps: &self.steps,
        };

        draw(
            &self.thread,
            self.look,
            self.width,
            &Colors::new(),
            &[],
            &fold,
            &Picker::default(),
        )
    }

    pub(in crate::features::chat) fn text(&self) -> String {
        text(&self.drawn())
    }

    /// The closed and open rows alone, 0 bar, runs of spaces as 2: `▸ edited  a.rs  +1 −1  2s`.
    pub(in crate::features::chat) fn rows(&self) -> Vec<String> {
        self.text()
            .lines()
            .map(|row| row.trim_start_matches(['│', '┆', ' ']))
            .filter(|row| row.starts_with(['▸', '▾']))
            .map(|row| {
                row.split("  ")
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join("  ")
            })
            .collect()
    }
}

pub(in crate::features::chat) fn touched(path: &str, add: usize, del: usize) -> Touched {
    Touched {
        path: path.into(),
        add,
        del,
        ..Touched::default()
    }
}

pub(in crate::features::chat) fn by_kind(path: &str, what: What, note: &str) -> Touched {
    Touched {
        path: path.into(),
        what,
        note: note.into(),
        ..Touched::default()
    }
}

pub(in crate::features::chat) fn head(head: Head) -> Effect {
    Effect {
        head: Some(head),
        ..Effect::default()
    }
}

pub(in crate::features::chat) fn ran(words: &str, code: i32) -> Effect {
    Effect {
        ran: vec![Ran {
            words: words.split(' ').map(String::from).collect(),
            code: Some(code),
            ..Ran::default()
        }],
        ..Effect::default()
    }
}

#[test]
fn the_rows_of_1_stretch_stand_as_1_list() {
    let mut scene = Scene::new();

    scene.say("First.");
    scene.edit("src/a.rs", "one", "two");
    scene.bash("cargo test", "test result: ok. 12 passed; 0 failed");
    scene.bash("pnpm install", "done");
    scene.say("Second.");
    scene.bash("pnpm install", "done");

    let text = scene.text();
    let rows: Vec<&str> = text.lines().collect();
    let at = |needle: &str| rows.iter().position(|row| row.contains(needle)).expect(&text);

    assert_eq!(at("checked"), at("edited") + 1, "0 blank rows between: {text}");
    assert_eq!(rows[at("edited") - 1], "│", "a blank row after the message: {text}");
    assert_eq!(
        scene.rows().iter().filter(|row| row.contains("pnpm install")).count(),
        2,
        "a message ends the stretch: {text}"
    );
}

#[test]
fn a_section_opens_under_its_own_row_in_both_looks() {
    let mut scene = Scene::new();

    scene.edit("src/a.rs", "one", "two");

    for look in [Look::Lines, Look::Bubbles] {
        scene.look = look;
        let closed = scene.drawn();
        let key = scene.toggle(0);
        let open = scene.drawn();
        let row = open
            .rows
            .iter()
            .position(|row| row.line.to_string().contains("▾ edited"));

        assert!(open.rows.len() > closed.rows.len());
        assert_eq!(
            open.hits.get(&row.unwrap()),
            Some(&Hit::Run(key)),
            "only its row closes it"
        );
        assert_eq!(
            open.hits.values().filter(|hit| **hit == Hit::Run(key)).count(),
            1,
            "a click inside closes nothing"
        );

        scene.toggle(0);
    }
}

/// On a small screen the facts go first; the verb, the verdict and the time stay.
#[test]
fn a_narrow_row_keeps_the_verb_the_verdict_and_the_time() {
    let mut scene = Scene::new();

    scene.width = 48;
    scene.red(
        "cargo clippy",
        "error: this block is too nested and more words than fit here\n --> src/a.rs:3:1\n",
    );

    let rows = scene.rows();

    assert!(
        rows[0].starts_with("▸ checked") && rows[0].ends_with("✗  2s"),
        "{rows:?}"
    );
    assert!(!rows[0].contains("1 error"), "{rows:?}");

    for width in [40, 60, 99, 100, 160] {
        scene.width = width;

        let fits = |row: &Row| row.line.width() <= usize::from(width);

        assert!(scene.drawn().rows.iter().all(fits), "{width}: {}", scene.text());
    }
}

/// A 6-column time keeps 1 space to the verdict: `✗ 1m 16s`, never `✗1m 16s`.
#[test]
fn a_long_time_stands_apart_from_the_verdict() {
    let mut scene = Scene::new();
    let id = scene.start("Bash", json!({ "command": "cargo clippy" }));

    scene.now += 74_000;
    scene.end(&id, false, "Exit code 1\nerror: nested\n --> src/a.rs:3:1\n");

    let text = scene.text();

    assert!(text.lines().any(|row| row.trim_end().ends_with("✗ 1m 16s")), "{text}");
}

/// A cut output: the mark in the log tells its lines, 0 read of the kept file.
#[test]
fn a_cut_output_counts_its_whole_lines() {
    let mut scene = Scene::new();

    scene.bash("./deploy.sh", &crate::engine::store::cap_output("step\n".repeat(3_000)));

    let rows = scene.rows();

    assert!(
        rows[0].starts_with("▸ ran") && rows[0].contains("3,000 lines"),
        "{rows:?}"
    );
}
