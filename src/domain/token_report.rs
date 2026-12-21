//! `> tokens` / `codehead --tokens ID`: where a thread's input tokens go. Measured: each turn's
//! input (fresh + cache read + cache write) and output. Estimated (4 bytes = 1 token): each
//! part's size from the log, billed once per model call while it is in the context. The rest of
//! the measured input: the harness (its own system prompt, its tools, thinking). A cut tool
//! output counts whole: its mark names the cut bytes.

use std::collections::HashSet;
use std::fmt::Write as _;

use crate::engine::store::{Event, Kind, Thread};

/// Bytes per token of the estimate: about 3 for the current Claude tokenizer (≈30 % more
/// tokens per byte than the older one's 4).
const BYTES_PER_TOKEN: u64 = 3;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Part {
    /// codehead's part of the system prompt.
    System,
    /// codehead's MCP tool schemas.
    Tools,
    /// Edits notes, sequence steps (messages and `sequence` op step replies).
    Notices,
    /// Messages of the owner and of other agents.
    Prompts,
    ToolOutput,
    /// Agent text and tool call input: the model's output, input again on the next call.
    ModelText,
}

pub(crate) const PARTS: [Part; 6] = [
    Part::System,
    Part::Tools,
    Part::Notices,
    Part::Prompts,
    Part::ToolOutput,
    Part::ModelText,
];

impl Part {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Part::System => "codehead prompt",
            Part::Tools => "codehead tools",
            Part::Notices => "codehead notices",
            Part::Prompts => "messages",
            Part::ToolOutput => "tool output",
            Part::ModelText => "model text",
        }
    }
}

/// Tokens of a part: added to the context (sum), billed (size × model calls in context).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Share {
    pub added: u64,
    pub billed: u64,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub(crate) struct AgentTokens {
    pub agent: String,
    pub turns: u64,
    /// Model calls (estimated: 1 per tool call + 1 per turn).
    pub calls: u64,
    pub sessions: u64,
    /// Measured input: fresh + cache read + cache write.
    pub input: u64,
    pub cache_read: u64,
    pub output: u64,
    pub shares: [Share; 6],
    /// Context per part now (tokens): billed on each model call.
    context: [u64; 6],
    last_ctx: u64,
}

impl AgentTokens {
    pub(crate) fn share(&self, part: Part) -> Share {
        self.shares[index(part)]
    }

    /// Measured input the parts do not explain: the harness.
    pub(crate) fn harness(&self) -> u64 {
        self.input
            .saturating_sub(self.shares.iter().map(|share| share.billed).sum())
    }

    /// codehead's billed input: prompt, tools, notices.
    pub(crate) fn overhead(&self) -> u64 {
        [Part::System, Part::Tools, Part::Notices]
            .iter()
            .map(|part| self.share(*part).billed)
            .sum()
    }

    fn absorb(&mut self, agent: &AgentTokens) {
        self.turns += agent.turns;
        self.calls += agent.calls;
        self.sessions += agent.sessions;
        self.input += agent.input;
        self.cache_read += agent.cache_read;
        self.output += agent.output;

        for (sum, share) in self.shares.iter_mut().zip(agent.shares) {
            sum.added += share.added;
            sum.billed += share.billed;
        }
    }

    fn add(&mut self, part: Part, bytes: usize) {
        let tokens = tokens(bytes as u64);

        self.context[index(part)] += tokens;
        self.shares[index(part)].added += tokens;
    }

    fn call(&mut self) {
        self.calls += 1;

        for (share, size) in self.shares.iter_mut().zip(self.context) {
            share.billed += size;
        }
    }

    /// A new harness session: codehead's prefix again (a resumed session keeps its history).
    fn prefix(&mut self, system: u64, tools: u64) {
        self.sessions += 1;
        self.context[index(Part::System)] = tokens(system);
        self.context[index(Part::Tools)] = tokens(tools);
        self.shares[index(Part::System)].added += tokens(system);
        self.shares[index(Part::Tools)].added += tokens(tools);
    }

    fn turn_end(&mut self, input: u64, cache_read: u64, cache_write: u64, output: u64, ctx: u64) {
        self.call();
        self.turns += 1;
        self.input += input + cache_read + cache_write;
        self.cache_read += cache_read;
        self.output += output;

        // the harness compacted: the history went, the prefix stays
        if ctx > 0 && ctx < self.last_ctx / 2 {
            self.context[Part::Notices as usize..].fill(0);
        }

        if ctx > 0 {
            self.last_ctx = ctx;
        }
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub(crate) struct Report {
    pub title: String,
    pub agents: Vec<AgentTokens>,
}

impl Report {
    pub(crate) fn total(&self) -> AgentTokens {
        let mut total = AgentTokens {
            agent: "thread".into(),
            ..Default::default()
        };

        for agent in &self.agents {
            total.absorb(agent);
        }

        total
    }
}

fn index(part: Part) -> usize {
    part as usize
}

pub(crate) fn tokens(bytes: u64) -> u64 {
    bytes.div_ceil(BYTES_PER_TOKEN)
}

/// The report of THREAD from its EVENTS.
pub(crate) fn report(thread: &Thread, events: &[Event]) -> Report {
    let mut agents: Vec<AgentTokens> = Vec::new();
    let mut sequence_calls: HashSet<String> = HashSet::new();

    for event in events {
        if let Kind::Prompt { to, text, .. } = &event.kind {
            add_prompt(&mut agents, to, text);
            continue;
        }

        let Some(name) = event.agent.as_deref() else {
            continue;
        };

        let agent = agent_mut(&mut agents, name);

        account(agent, &event.kind, &mut sequence_calls);
    }

    Report {
        title: thread.title.clone(),
        agents,
    }
}

fn agent_mut<'a>(agents: &'a mut Vec<AgentTokens>, name: &str) -> &'a mut AgentTokens {
    let i = agents.iter().position(|agent| agent.agent == name).unwrap_or_else(|| {
        agents.push(AgentTokens {
            agent: name.into(),
            ..Default::default()
        });
        agents.len() - 1
    });

    &mut agents[i]
}

fn add_prompt(agents: &mut Vec<AgentTokens>, to: &[String], text: &str) {
    for name in to {
        agent_mut(agents, name).add(prompt_part(text), text.len());
    }
}

fn prompt_part(text: &str) -> Part {
    if text.contains("[codehead sequence:") || text.contains("[codehead flow:") {
        Part::Notices
    } else {
        Part::Prompts
    }
}

fn account(agent: &mut AgentTokens, kind: &Kind, sequence_calls: &mut HashSet<String>) {
    match kind {
        Kind::Prefix { system, tools } => agent.prefix(*system, *tools),
        Kind::Edits { summary, size } => {
            let bytes = if *size > 0 { *size as usize } else { summary.len() };

            agent.add(Part::Notices, bytes);
        }
        Kind::Text { text } => agent.add(Part::ModelText, text.len()),
        Kind::Tool { id, name, input } => {
            agent.call();
            agent.add(Part::ModelText, input.to_string().len());

            if name.ends_with("codehead__sequence") || name.ends_with("codehead__flow") {
                sequence_calls.insert(id.clone());
            }
        }
        Kind::ToolResult { id, output, .. } => {
            let sequence = sequence_calls.contains(id);
            let part = if sequence { Part::Notices } else { Part::ToolOutput };

            agent.add(part, crate::engine::store::output_bytes(output));
        }
        Kind::TurnEnd {
            input,
            output,
            cache_read,
            cache_write,
            ctx,
            ..
        } => agent.turn_end(*input, *cache_read, *cache_write, *output, *ctx),
        _ => {}
    }
}

/// The report of thread ID as text, with the prefix each agent gets today.
pub(crate) fn of_thread(id: &str) -> Result<String, String> {
    let thread = crate::engine::store::load(id).ok_or_else(|| format!("0 thread {id}"))?;
    let prefixes: Vec<(String, Prefix)> = thread
        .agents
        .iter()
        .map(|name| (name.clone(), prefix_today(&thread, name)))
        .collect();
    let events = crate::engine::store::events(&thread.id);
    let mut text = render(&report(&thread, &events));

    text.push('\n');
    text.push_str(&crate::domain::owner_time::line(crate::domain::owner_time::of(&events)));
    text.push_str(&largest_outputs(&events, 5));
    text.push_str("\nprefix today (per model call):\n");

    for (name, prefix) in &prefixes {
        text.push_str(&prefix_sections(name, prefix));
    }

    Ok(text)
}

/// codehead's prefix of an agent's next session: its system prompt part, tool schema bytes.
struct Prefix {
    system: String,
    tools: usize,
}

fn prefix_today(thread: &Thread, name: &str) -> Prefix {
    let system = crate::engine::roster::get(name).map_or_else(String::new, |agent| {
        crate::engine::harness::system_prompt(&agent, thread)
    });

    Prefix {
        tools: crate::engine::mcp::schema_bytes(),
        system,
    }
}

/// AGENT's codehead prefix: tools, prompt per `# ` section.
fn prefix_sections(agent: &str, prefix: &Prefix) -> String {
    let mut text = format!(
        "{agent}: prompt {} + tools {} tokens\n",
        short(tokens(prefix.system.len() as u64)),
        short(tokens(prefix.tools as u64)),
    );

    for section in prefix.system.split("\n# ") {
        let head: String = section.lines().next().unwrap_or_default().chars().take(40).collect();

        let _ = writeln!(text, "  {:>6}  {head}", short(tokens(section.len() as u64)));
    }

    text
}

/// `12`, `3.4k`, `5.6M`.
/// The COUNT largest tool outputs of EVENTS (bytes the model got): what to filter at the
/// source first. 0 tool result: empty.
pub(crate) fn largest_outputs(events: &[Event], count: usize) -> String {
    let mut names = std::collections::HashMap::new();
    let mut sizes: Vec<(usize, String)> = Vec::new();

    for event in events {
        match &event.kind {
            Kind::Tool { id, name, .. } => {
                names.insert(id.as_str(), name.as_str());
            }
            Kind::ToolResult { id, output, .. } => sizes.push((
                crate::engine::store::output_bytes(output),
                names.get(id.as_str()).copied().unwrap_or("?").to_string(),
            )),
            _ => {}
        }
    }

    if sizes.is_empty() {
        return String::new();
    }

    sizes.sort_by_key(|(bytes, _)| std::cmp::Reverse(*bytes));

    let rows: Vec<String> = sizes
        .iter()
        .take(count)
        .map(|(bytes, name)| format!("{name} {}", short(*bytes as u64 / BYTES_PER_TOKEN)))
        .collect();

    format!("largest tool outputs (tokens): {}\n", rows.join(" · "))
}

pub(crate) fn short(tokens: u64) -> String {
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..1_000_000 => format!("{:.1}k", tokens as f64 / 1e3),
        _ => format!("{:.1}M", tokens as f64 / 1e6),
    }
}

/// The report as plain text: per agent (and the thread, 2+ agents) 1 table.
pub(crate) fn render(report: &Report) -> String {
    let mut text = format!(
        "tokens: {}\n~ estimate: 4 bytes = 1 token; billed = size × model calls while in the context\n",
        report.title
    );

    let mut tables: Vec<AgentTokens> = report.agents.iter().filter(|agent| agent.turns > 0).cloned().collect();

    if tables.len() > 1 {
        tables.push(report.total());
    }

    for agent in &tables {
        text.push('\n');
        text.push_str(&table(agent));
    }

    text
}

fn table(agent: &AgentTokens) -> String {
    let turns = agent.turns.max(1);

    let row = |label: &str, added: String, billed: u64| {
        let share = if agent.input == 0 {
            0.0
        } else {
            billed as f64 * 100.0 / agent.input as f64
        };

        format!(
            "{label:<18}{added:>10}{:>12}{:>10}{share:>6.1}%\n",
            short(billed),
            short(billed / turns),
        )
    };

    let mut text = format!(
        "{} · {} turns · ~{} calls · {} sessions\n{:<18}{:>10}{:>12}{:>10}{:>7}\n",
        agent.agent, agent.turns, agent.calls, agent.sessions, "part", "added", "billed", "per turn", "share"
    );

    for part in PARTS {
        let share = agent.share(part);

        text.push_str(&row(part.label(), short(share.added), share.billed));
    }

    text.push_str(&row("harness + rest", "-".into(), agent.harness()));
    text.push_str(&row("codehead total", "-".into(), agent.overhead()));

    // the cache read share: the lever of cost (reads cost 0.05-0.1x); input per turn: the
    // context each turn carries
    let read_share = (agent.cache_read * 100).checked_div(agent.input).unwrap_or_default();
    let per_turn = agent.input.checked_div(agent.turns).unwrap_or_default();

    let _ = writeln!(
        text,
        "measured: input {} (cache read {}, {read_share}%) · output {} · input per turn {}",
        short(agent.input),
        short(agent.cache_read),
        short(agent.output),
        short(per_turn)
    );

    text
}

#[cfg(test)]
#[path = "token_report_tests.rs"]
mod tests;
