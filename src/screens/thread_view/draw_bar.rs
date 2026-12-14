use super::{Frame, Line, Modifier, Pane, Paragraph, Rect, Span, View, theme};

struct BarRight {
    link: Option<(String, String)>,
    link_w: usize,
    badge: Vec<Span<'static>>,
    badge_w: usize,
    used: usize,
}
impl View {
    pub(super) fn draw_bar(&mut self, frame: &mut Frame, top: Rect) {
        let mut spans: Vec<Span<'static>> = Vec::new();

        self.layout.bar_rects.clear();

        // column 0: the bar's text lines up with the sidebar's titles
        let mut x = top.x;

        self.bar_home(top, &mut x, &mut spans);

        self.bar_panes(top, &mut x, &mut spans);

        let chip = self.bar_space();

        // 0 divider line: the empty column after the last view parts the views from the title
        let used: usize = spans
            .iter()
            .chain(&chip)
            .map(|span| unicode_width::UnicodeWidthStr::width(span.content.as_ref()))
            .sum();

        let link = self.bar_link();

        let link_w = link
            .as_ref()
            .map_or(0, |(label, _)| unicode_width::UnicodeWidthStr::width(label.as_str()));

        let badge = self.bar_badge();

        let badge_w = usize::from(crate::features::notifications::width(&badge));

        let badge_w = if top.width as usize > used + link_w + badge_w + 24 {
            badge_w
        } else {
            0
        };

        let room = usize::from(top.width.saturating_sub(2)).saturating_sub(used + link_w + badge_w + 1);
        let title = crate::ui::thread_card::fit(&self.title, room);

        spans.push(Span::styled(title.clone(), theme::bold()));
        spans.extend(chip);
        spans.push(Span::raw(" "));
        self.bar_chain(top, room.saturating_sub(title.chars().count() + 1), &mut spans);
        frame.render_widget(Paragraph::new(Line::from(spans)), top);

        draw_bar_right(
            self,
            frame,
            top,
            BarRight {
                link,
                link_w,
                badge,
                badge_w,
                used,
            },
        );

        // the bar: a solid band, 0 rule below it
        theme::fill(frame.buffer_mut(), top, theme::section());
    }
    /// The chain label after the title, in ROOM columns (0 room, a lone thread: 0 label).
    fn bar_chain(&mut self, top: Rect, room: usize, spans: &mut Vec<Span<'static>>) {
        self.chain.rect = None;

        let Some(label) = self.chain.label().filter(|_| room > 12) else {
            return;
        };

        let used: usize = spans
            .iter()
            .map(|span| unicode_width::UnicodeWidthStr::width(span.content.as_ref()))
            .sum();
        let label = crate::ui::thread_card::fit(&label, room - 1);

        self.chain.rect = Some(Rect {
            x: top.x + used as u16,
            y: top.y,
            width: unicode_width::UnicodeWidthStr::width(label.as_str()) as u16,
            height: 1,
        });
        spans.push(Span::styled(label, theme::muted()));
    }
    pub(super) fn bar_home(&mut self, top: Rect, x: &mut u16, spans: &mut Vec<Span<'static>>) {
        // home (the start screen): 0 count of waiting threads here, the sidebar's cards show them
        let home = " home ";
        let home_w = home.len() as u16;

        self.layout.home_rect = Rect {
            x: *x,
            y: top.y,
            width: home_w,
            height: 1,
        };
        *x += home_w + 1;
        spans.push(Span::styled(home, theme::muted()));

        // 0 divider line: 1 empty column parts home from the views
        spans.push(Span::raw(" "));
    }
    /// The chip after the title: `  ▪ work`, the `▪` in the space's color, the name muted.
    fn bar_space(&self) -> Vec<Span<'static>> {
        let Some(space) = self.agents.space.as_deref() else {
            return Vec::new();
        };
        let Some(found) = self.agents.spaces.iter().find(|known| known.id == space) else {
            return Vec::new();
        };

        let color = crate::ui::space_filter::color(&found.color);

        vec![
            Span::raw("  "),
            Span::styled("▪ ", theme::fg(color)),
            Span::styled(found.name.clone(), theme::muted()),
        ]
    }
    pub(super) fn bar_panes(&mut self, top: Rect, x: &mut u16, spans: &mut Vec<Span<'static>>) {
        for pane in Pane::ALL {
            bar_panes_label(self, top, x, spans, pane);
        }
    }

    pub(super) fn pane_label(&mut self, pane: Pane) -> String {
        match pane {
            Pane::Chat if !self.thread.asks.is_empty() => format!(" chat ?{} ", self.thread.asks.len()),
            Pane::Chat => " chat ".to_string(),
            Pane::Changes => " changes ".to_string(),
            Pane::Merge => count_label("merge", self.merge_state.merge.detail.count()),
            Pane::Files => count_label("files", self.panes.files.count()),
        }
    }
    pub(super) fn bar_link(&mut self) -> Option<(String, String)> {
        // portless: the worktree's live URL on the right (a click opens it)
        self.poll_urls();
        self.urls_state.url_rect = None;

        let more = if self.urls_state.urls.len() > 1 {
            format!(" +{}", self.urls_state.urls.len() - 1)
        } else {
            String::new()
        };

        self.urls_state.urls.first().map(|url| {
            let host = url
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_end_matches('/');

            (format!("↗ {host}{more} "), url.clone())
        })
    }
    pub(super) fn bar_badge(&mut self) -> Vec<Span<'static>> {
        // notifications of the other threads; this thread's while scrolled back: ↓ N new
        let mut badge = crate::features::notifications::badge(&crate::domain::notifications::unseen(Some(&self.id)));
        let here = crate::domain::notifications::unseen_of(&self.id).len();

        if here > 0 && self.stream.back > 0 {
            badge.insert(
                0,
                Span::styled(format!("↓ {here} new  "), theme::bold().fg(theme::pal().info())),
            );
        }

        badge
    }
}

fn draw_bar_badge(
    frame: &mut Frame<'_>,
    top: Rect,
    link_w: usize,
    badge: Vec<Span<'static>>,
    badge_w: usize,
    used: usize,
) {
    let shown_link_w = if top.width as usize > link_w + used + 4 {
        link_w
    } else {
        0
    };

    let area = Rect {
        x: top.right().saturating_sub((shown_link_w + badge_w + 1) as u16),
        width: badge_w as u16,
        ..top
    };

    frame.render_widget(Paragraph::new(Line::from(badge)), area);
}

fn count_label(label: &str, count: usize) -> String {
    if count == 0 {
        format!(" {label} ")
    } else {
        format!(" {label} {count} ")
    }
}

fn bar_panes_label(view: &mut View, top: Rect, x: &mut u16, spans: &mut Vec<Span<'static>>, pane: Pane) {
    let label = view.pane_label(pane);

    // the view bar never has the keys (F1-F4 switch): the view in it is the current tab
    let style = theme::tab(pane == view.panes.pane, false);

    let width = unicode_width::UnicodeWidthStr::width(label.as_str()) as u16;

    view.layout.bar_rects.push((
        Rect {
            x: *x,
            y: top.y,
            width,
            height: 1,
        },
        pane,
    ));
    *x += width + 1;
    spans.push(Span::styled(label, style));
    spans.push(Span::raw(" "));
}

fn draw_bar_right(view: &mut View, frame: &mut Frame, top: Rect, right: BarRight) {
    let BarRight {
        link,
        link_w,
        badge,
        badge_w,
        used,
    } = right;

    if let Some((text, url)) = link
        && top.width as usize > link_w + used + 4
    {
        let area = Rect {
            x: top.right() - link_w as u16,
            width: link_w as u16,
            ..top
        };

        frame.render_widget(
            Paragraph::new(Span::styled(
                text,
                theme::fg(theme::pal().info()).add_modifier(Modifier::UNDERLINED),
            )),
            area,
        );
        view.urls_state.url_rect = Some((area, url));
    }

    if badge_w > 0 {
        draw_bar_badge(frame, top, link_w, badge, badge_w, used);
    }
}
