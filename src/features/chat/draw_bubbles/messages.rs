use super::{
    Bubbles, Colors, Item, Line, Open, Row, Run, Span, Style, agent_name, box_style, clock, color_of, head_row, memo,
    owner_bubble, sections, theme,
};
use crate::features::chat::{markdown, metadata, minute_divider, thought_rows};

impl Bubbles<'_> {
    /// An answered ask: the question as the agent's message, the answer as the owner's.
    pub(super) fn settled(&mut self, item: &Item) {
        let Item::Settled {
            agent,
            question,
            answer,
            allow,
            permission,
            asked,
            ts,
        } = item
        else {
            return;
        };

        let color = color_of(self.colors, agent);
        let border = box_style(color);
        let bar = [Span::styled("  ", border)];

        let (what, refusal) = if *permission {
            (" asked to run", "denied")
        } else {
            (" asked", "declined")
        };

        // a permission has 0 words of its own
        let answer = if *permission && answer.is_empty() {
            "allow"
        } else {
            answer
        };

        let name = vec![agent_name(agent, color), Span::styled(what, theme::muted())];

        self.open(border, head_row(self.width, border, Vec::new(), &clock(*asked)), name);
        self.drawn
            .rows
            .extend(markdown::plain(question, self.inner, theme::bold(), &bar));

        if !allow {
            let style = theme::fg(theme::pal().caution());

            self.drawn.rows.push(Row::plain(Line::from(bar.to_vec())));
            self.drawn
                .rows
                .extend(markdown::plain(refusal, self.inner, style, &bar));
        }

        self.close();

        if *allow {
            self.gap();
            owner_bubble(&mut self.drawn, self.width, answer, "", *ts);
        }
    }

    /// ITEM (text, a run, a subagent's end) in AGENT's box.
    pub(super) fn agent_item(&mut self, idx: usize, item: &Item, agent: &str, ts: u64) {
        let bar = Span::styled("  ", agent_border(self.colors, agent));

        self.start_agent_item(idx, agent, matches!(item, Item::Run(_)), ts);
        let site = self.site(idx, bar.clone());

        match item {
            Item::Text {
                text, thoughts, key, ..
            } => self.text(agent, text, thoughts, *key, &[bar]),
            Item::Run(run) => sections::draw(&site, &mut self.drawn, run),
            Item::Sub { sub, key, .. } => sections::draw_sub(&site, &mut self.drawn, *sub, *key),
            _ => {}
        }
    }

    fn text(&mut self, agent: &str, text: &str, thoughts: &[String], key: usize, bar: &[Span<'static>; 1]) {
        // the thoughts before the message: a folded line on its top
        thought_rows(&mut self.drawn, thoughts, key, self.fold, self.inner, bar);

        if !text.trim().is_empty() {
            self.drawn.rows.extend(memo::markdown(text, self.inner, bar));
        }

        let asks = metadata::needs_harness_rows(text, agent, self.roster, self.inner, bar);

        if !asks.is_empty() {
            self.drawn.rows.push(Row::plain(Line::from(bar.to_vec())));
            self.drawn.rows.extend(asks);
        }
    }

    /// What stands between AGENT's last item and item IDX: a new box, a divider with the minute, a blank row.
    fn start_agent_item(&mut self, idx: usize, agent: &str, run: bool, ts: u64) {
        let Some(open) = &mut self.cur else {
            self.open_agent(idx, agent, ts);
            return;
        };

        let blank = Row::plain(Line::from(Span::styled("  ", open.border)));
        let minute = clock(ts);

        if run && sections::follows_run(self.thread, self.fold, idx) {
            // the rows of 1 stretch of work: 0 between
            return;
        }

        self.drawn.rows.push(blank.clone());

        // a new minute in the same box: blank, `──── 13:42`, blank (the item's own)
        if !run && open.minute != minute {
            self.drawn.rows.push(minute_divider(self.width, open.border, &minute));
            self.drawn.rows.push(blank);
            open.minute = minute;
        }
    }

    fn open_agent(&mut self, idx: usize, agent: &str, ts: u64) {
        let color = color_of(self.colors, agent);
        let border = agent_border(self.colors, agent);
        let mut name = vec![agent_name(agent, color)];

        // its harness and model: `claude/opus`
        if let Some((_, harness)) = self.roster.iter().find(|(name, _)| name == agent) {
            name.push(Span::raw("  "));
            name.push(Span::styled(harness.clone(), theme::muted()));
        }

        // the box's time: its 1st item's (a later minute: a divider with its time)
        self.open(border, head_row(self.width, border, Vec::new(), &clock(ts)), name);
        let wave = self.at_work_to_the_end(idx, agent).then_some(color);

        self.cur = self.cur.take().map(|open| Open {
            agent: Some(agent.to_owned()),
            minute: clock(ts),
            wave,
            ..open
        });
    }

    /// AGENT works and every item from IDX on is its own: its box gets the wave.
    fn at_work_to_the_end(&self, idx: usize, agent: &str) -> bool {
        let own = |(i, item): (usize, &Item)| match item {
            Item::Run(run) if sections::is_silent(self.thread, self.fold, idx + i, run) => true,
            Item::Text { agent: owner, .. } | Item::Run(Run { agent: owner, .. }) | Item::Sub { agent: owner, .. } => {
                owner == agent
            }
            _ => false,
        };

        self.thread.working(agent)
            && self
                .last_of
                .get(agent)
                .is_some_and(|&last| last >= idx && self.thread.items[idx..=last].iter().enumerate().all(own))
    }
}

/// The style of AGENT's box: its bg and rules in the agent's color.
pub(super) fn agent_border(colors: &Colors, agent: &str) -> Style {
    box_style(color_of(colors, agent))
}
