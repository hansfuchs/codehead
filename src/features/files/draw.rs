use super::{Duration, Frame, Line, Paragraph, Rect, Row, Sec, Source, Span, Style, SystemTime, View, theme};
use crate::ui::filter_row;
use std::path::Path;

/// Columns a preview right of the list needs; fewer: the preview below the list.
const MIN_PREVIEW_WIDTH: u16 = 40;
/// Rows the list and the preview below it need; fewer: the list only (a sliver of preview).
const MIN_STACKED_HEIGHT: u16 = 20;

impl View {
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect) {
        self.text_preview.select.drawn = false;
        draw_view(self, frame, area);

        if !self.text_preview.select.drawn {
            self.text_preview.select.forget();
        }

        // the list column on the section bg, as the sidebars
        if !self.files.is_empty() {
            let (list_width, _, list, _) = file_layout(area, frame.area().width);

            theme::fill(
                frame.buffer_mut(),
                Rect {
                    width: list_width,
                    height: list.bottom() - area.y,
                    ..area
                },
                theme::section(),
            );
        }
    }

    fn draw_text_preview(&mut self, frame: &mut Frame<'_>, preview: Rect, path: &Path) {
        let Some(lines) = self.preview_lines(path, preview.width.saturating_sub(1)) else {
            frame.render_widget(
                Paragraph::new(Line::styled(
                    format!(" {} · reading…", self.shown(path)),
                    theme::muted(),
                )),
                Rect { height: 1, ..preview },
            );
            return;
        };

        self.text_preview.scroll = self.text_preview.scroll.min(lines.len().saturating_sub(1));
        let head = Line::from(vec![
            Span::styled(format!(" {} ", self.shown(path)), theme::bold()),
            Span::styled(crate::domain::naming::counted(lines.len(), "line"), theme::muted()),
        ]);

        frame.render_widget(Paragraph::new(head), Rect { height: 1, ..preview });
        let shown = &lines[self.text_preview.scroll..];
        let shown = &shown[..shown.len().min(usize::from(preview.height.saturating_sub(2)))];
        let body: Vec<Line> = shown.iter().map(|row| row.line.clone()).collect();
        let area = Rect {
            x: preview.x + 1,
            y: preview.y + 2,
            height: preview.height.saturating_sub(2),
            width: preview.width.saturating_sub(1),
        };

        frame.render_widget(Paragraph::new(body), area);
        self.draw_text_select(frame.buffer_mut(), area, path, shown);
        self.text_preview
            .preview_fx
            .apply(frame, preview, self.text_preview.preview_version);
    }
}

fn draw_section_heading(frame: &mut Frame<'_>, area: Rect, section: Sec) {
    frame.render_widget(
        Paragraph::new(Span::styled(
            format!(" {}", section.label()),
            theme::muted().add_modifier(ratatui::style::Modifier::BOLD),
        )),
        area,
    );
}

/// AT (unix s) as an age: `4m`.
pub(super) fn age(at: u64) -> String {
    crate::domain::notes::ago(SystemTime::UNIX_EPOCH + Duration::from_secs(at))
}

/// NAME in ROOM columns, its MARKS moved along: a long path shows its end, a page title (TITLE) its start.
fn fit_name(name: String, marks: &[usize], room: usize, title: bool) -> (String, Vec<usize>) {
    let length = name.chars().count();
    if length <= room || room < 2 {
        return (name, marks.to_vec());
    }

    if title {
        let head: String = name.chars().take(room - 1).collect();

        return (
            format!("{head}…"),
            marks.iter().copied().filter(|&mark| mark < room - 1).collect(),
        );
    }

    let cut = length - (room - 1);

    (
        format!("…{}", name.chars().skip(cut).collect::<String>()),
        marks
            .iter()
            .filter(|&&mark| mark >= cut)
            .map(|mark| mark - cut + 1)
            .collect(),
    )
}

fn draw_file_row(frame: &mut Frame<'_>, lw: u16, now: u64, hit: Style, area: Rect, position: usize, view: &mut View) {
    let (i, marks) = &view.visible[position];
    let entry = &view.files[*i];

    let tag = match entry.source {
        Source::Agent => Span::styled("✎ ", theme::fg(theme::pal().info())),
        Source::Note => Span::styled("◆ ", theme::muted()),
        Source::Attached(_) => Span::styled("⧉ ", theme::muted()),
        Source::Tree => Span::styled("  ", theme::muted()),
        Source::Web(ref page) if page.made => Span::styled("◈ ", theme::fg(theme::pal().info())),
        Source::Named | Source::Web(_) => Span::styled("↗ ", theme::muted()),
    };

    // 0: a repo file, its time never read
    let age = if entry.at == 0 {
        String::new()
    } else {
        age(entry.at.min(now))
    };

    let name = view.label(entry);
    let room = usize::from(lw).saturating_sub(age.chars().count() + 5);
    let sel = position == view.at;
    let state = if sel { theme::pill() } else { Style::default() };

    let (fitted, marks) = fit_name(name, marks, room, entry.page().is_some());
    let marks = &marks[..];
    let mut spans = vec![Span::raw(" "), tag];

    spans.extend(crate::ui::fuzzy::spans(
        &fitted,
        marks,
        if sel { state } else { theme::text() },
        if sel {
            state.add_modifier(ratatui::style::Modifier::UNDERLINED)
        } else {
            hit
        },
    ));
    spans.push(Span::styled(format!(" {age}"), theme::muted()));
    frame.render_widget(Paragraph::new(Line::from(spans)).style(state), area);
}

fn draw_list_row(
    frame: &mut Frame<'_>,
    context: FileListLayout,
    now: u64,
    hit: Style,
    index: usize,
    row: &Row,
    view: &mut View,
) {
    let FileListLayout { lw, list, top } = context;

    let y = list.y + (index - top) as u16;
    let area = Rect { y, height: 1, ..list };

    view.drawn.push((y, *row));

    match *row {
        Row::Gap => {}
        Row::Head(section) => {
            draw_section_heading(frame, area, section);
        }
        Row::File(position) => {
            draw_file_row(frame, lw, now, hit, area, position, view);
        }
    }
}

fn note_list_topic(hit: &mut bool, topic: &crate::infra::bus::Topic, view: &View) {
    *hit |= match &topic {
        crate::infra::bus::Topic::Thread(id, crate::infra::bus::Part::Log | crate::infra::bus::Part::Other) => {
            *id == view.id
        }
        crate::infra::bus::Topic::Work(dir) | crate::infra::bus::Topic::Rescan(dir) => view
            .source_reads
            .roots
            .iter()
            .any(|root| root.starts_with(dir) || dir.starts_with(root)),
        _ => false,
    };
}

#[derive(Clone, Copy)]
struct FileListLayout {
    lw: u16,
    list: Rect,
    top: usize,
}

fn draw_view(view: &mut View, frame: &mut Frame, area: Rect) {
    view.poll();
    let mut hit = false;

    for topic in view.source_reads.topics.try_iter() {
        note_list_topic(&mut hit, &topic, view);
    }

    view.refresh(hit);

    if view.files.is_empty() {
        let empty = if view.attached.is_some() {
            " 0 attachments yet: ctrl+v in the prompt pastes an image, a dropped file attaches it · esc: back"
        } else {
            " 0 files yet: the files the agents write, the web pages they publish or link, and the home repo's notes of this thread · menu: yazi"
        };

        frame.render_widget(Paragraph::new(Line::styled(empty, theme::muted())), area);
        return;
    }

    let (lw, fr, list, preview) = file_layout(area, frame.area().width);

    draw_filter_header(view, frame, fr);

    view.list = list;
    view.preview = preview;

    view.drawn.clear();

    if view.visible.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(" 0 matches", theme::muted())),
            Rect { height: 1, ..list },
        );
        return;
    }

    view.at = view.at.min(view.visible.len() - 1);
    let rows = view.rows();
    let height = usize::from(list.height);

    let top = first_visible_row(&rows, view.at, height);

    let now = crate::engine::now_secs();

    draw_rows_and_preview(
        view,
        frame,
        FileRowsLayout {
            lw,
            list,
            preview,
            rows: &rows,
            top,
            now,
        },
        height,
    );
}

fn draw_rows_and_preview(view: &mut View, frame: &mut Frame<'_>, file_rows_layout: FileRowsLayout<'_>, height: usize) {
    let FileRowsLayout {
        lw,
        list,
        preview,
        rows,
        top,
        now,
    } = file_rows_layout;

    let hit = Style::default()
        .fg(theme::pal().accent)
        .add_modifier(ratatui::style::Modifier::BOLD | ratatui::style::Modifier::UNDERLINED);

    for (index, row) in rows.iter().enumerate().skip(top).take(height) {
        draw_list_row(frame, FileListLayout { lw, list, top }, now, hit, index, row, view);
    }

    view.source_reads
        .list_fx
        .apply(frame, list, view.source_reads.list_version);

    let Some((path, page)) = view.cur().map(|entry| (entry.path.clone(), entry.page().cloned())) else {
        return;
    };

    if let Some(page) = page {
        view.draw_page(frame, preview, &page);
        return;
    }

    let body = Rect {
        x: preview.x + 1,
        y: preview.y + 2,
        height: preview.height.saturating_sub(2),
        width: preview.width.saturating_sub(1),
    };

    // images + pdfs: drawn by the terminal (0 dissolve over graphics)
    if view.draw_image(frame, &path, Rect { height: 1, ..preview }, body) {
        return;
    }

    view.draw_text_preview(frame, preview, &path);
}

fn file_layout(area: Rect, screen: u16) -> (u16, Rect, Rect, Rect) {
    // the width of the merge tab's PR list
    let lw = crate::ui::sidebar::width(screen).min(area.width);

    // too narrow for a preview right of the list (a side pane): the preview below the list
    if area.width < lw + 1 + MIN_PREVIEW_WIDTH && area.height >= MIN_STACKED_HEIGHT {
        let half = area.height / 2;
        let fr = Rect {
            height: filter_row::HEIGHT,
            ..area
        };
        let list = Rect {
            y: area.y + 2,
            height: half - 2,
            ..area
        };
        let preview = Rect {
            y: area.y + half + 1,
            height: area.height - half - 1,
            ..area
        };

        return (area.width, fr, list, preview);
    }

    let fr = Rect {
        width: lw,
        height: filter_row::HEIGHT,
        ..area
    };
    let list = Rect {
        y: area.y + 2,
        height: area.height.saturating_sub(2),
        width: lw,
        ..area
    };
    let preview = Rect {
        x: area.x + lw + 1,
        width: area.width.saturating_sub(lw + 1),
        ..area
    };

    (lw, fr, list, preview)
}

fn draw_filter_header(view: &mut View, frame: &mut Frame, fr: Rect) {
    let query = view.filter_input.filter.text();

    let look = filter_row::Look {
        place: "files",
        focused: view.filter_input.filtering,
        matches: "name or content",
        count: &filter_row::count(&query, view.visible.len(), view.files.len()),
        ..Default::default()
    };

    filter_row::draw_input(frame, fr, &mut view.filter_input.filter, &look);
}

#[derive(Clone, Copy)]
struct FileRowsLayout<'rows> {
    lw: u16,
    list: Rect,
    preview: Rect,
    rows: &'rows [Row],
    top: usize,
    now: u64,
}

fn first_visible_row(rows: &[Row], cursor: usize, height: usize) -> usize {
    // the cursor row in view; the heading above the 1st file in view where it fits
    let cur_row = rows.iter().position(|row| *row == Row::File(cursor)).unwrap_or(0);
    let top = cur_row.saturating_sub(height.saturating_sub(1));

    if top > 0 && matches!(rows.get(top.saturating_sub(1)), Some(Row::Head(_))) && cur_row - (top - 1) < height {
        top - 1
    } else {
        top
    }
}
