use super::{PickRow, SequencesTab, canvas::kind_look, sequences, sequences::Kind};

impl SequencesTab {
    pub(super) fn pick_rows(&self, query: &str) -> Vec<PickRow> {
        pick_rows_sequences_tab(self, query)
    }
}

fn step_score(query_lower: &str, step: &sequences::Step) -> Option<(i64, String)> {
    if query_lower.is_empty() {
        return Some((0, step.name.clone()));
    }

    let score = if step.name == query_lower {
        exact_score()
    } else if step.name.starts_with(query_lower) {
        500
    } else if step.name.contains(query_lower) {
        300
    } else if step.description.to_lowercase().contains(query_lower) {
        100
    } else {
        return None;
    };

    Some((score, step.name.clone()))
}

fn exact_score() -> i64 {
    1000
}

fn push_query_rows(state: &SequencesTab, query: &str, rows: &mut Vec<PickRow>, hits: Vec<(i64, String)>) {
    rows.extend(hits.into_iter().map(|hit| PickRow::Step(hit.1)));

    if query.is_empty() {
        return;
    }

    rows.insert(0, PickRow::OneOff(query.to_string()));

    // `my review` names the step `my-review` too: a new one would replace its file
    let name = sequences::slug(query);

    let row = if state.lib.step(&name).is_some() {
        PickRow::Step(name)
    } else {
        PickRow::NewStep(name)
    };

    rows.retain(|other| *other != row);
    rows.insert(1, row);
}

fn pick_rows_sequences_tab(state: &SequencesTab, query: &str) -> Vec<PickRow> {
    let trimmed = query.trim();
    let mut rows = Vec::new();
    let query_lower = trimmed.to_lowercase();

    let mut hits: Vec<(i64, String)> = state
        .lib
        .steps
        .iter()
        .filter_map(|step| step_score(&query_lower, step))
        .collect();

    hits.sort_by(|first, second| second.0.cmp(&first.0).then(first.1.cmp(&second.1)));
    let exact = hits.first().is_some_and(|hit| hit.0 == 1000);

    if exact {
        rows.extend(hits.into_iter().map(|hit| PickRow::Step(hit.1)));
        rows.push(PickRow::OneOff(trimmed.to_string()));
    } else {
        push_query_rows(state, trimmed, &mut rows, hits);
    }

    // a kind its name matches (all on 0 query) on top: `gate` means the gate, not a one-off
    let mut kinds: Vec<PickRow> = [Kind::Check, Kind::If, Kind::Gate, Kind::Action]
        .into_iter()
        .filter(|kind| kind_look(*kind).1.starts_with(&query_lower))
        .map(PickRow::Kind)
        .collect();

    kinds.extend(rows);

    kinds
}
