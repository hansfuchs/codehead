use super::{
    Block, CodeBlockKind, MarkdownState, Modifier, Piece, Style, code_fg, code_rows, file_link, flush, gap, is_prose,
    margin, prose_rows, theme, wrap,
};

pub(super) fn start_code(state: &mut MarkdownState<'_>, kind: CodeBlockKind<'_>, at: usize) {
    flush(state);
    gap(state, at);

    let lang = match kind {
        CodeBlockKind::Fenced(info) => info
            .split(|character: char| character.is_whitespace() || character == ',')
            .next()
            .unwrap_or_default()
            .to_string(),
        CodeBlockKind::Indented => String::new(),
    };

    state.code = Some((lang, String::new()));
}

pub(super) fn end_code(state: &mut MarkdownState<'_>) {
    let Some((lang, text)) = state.code.take() else {
        return;
    };

    let margin = margin(&state.prefix, state.quote, state.lists.len());

    let rows = if state.folds.active() && is_prose(&lang) {
        prose_rows(&text, &lang, state.width, &margin)
    } else if state.folds.active() && lang == "suggestion" {
        // a reviewer's suggestion: the lines to put in, as added lines of a diff
        code_rows(&text, &lang, state.width, &margin, true, Some(theme::pal().success()))
    } else {
        code_rows(&text, &lang, state.width, &margin, true, None)
    };

    state.out.extend(rows);
}

pub(super) fn start_image(state: &mut MarkdownState<'_>, dest_url: &str) {
    let block = state.block.get_or_insert_with(|| {
        let margin = margin(&state.prefix, state.quote, state.lists.len());

        Block {
            pieces: Vec::new(),
            first: margin.clone(),
            rest: margin,
        }
    });

    // an image in a link: the link, as GitHub does
    let link = state.link.clone().or_else(|| Some(dest_url.to_string()));

    block.pieces.push(Piece {
        text: "[image: ".into(),
        style: theme::muted(),
        link: link.clone(),
        ..Default::default()
    });
    state.around_image = std::mem::replace(&mut state.link, link);
    state.styles.push(theme::muted());
}

pub(super) fn end_image(state: &mut MarkdownState<'_>) {
    state.styles.pop();

    if let Some(block) = state.block.as_mut() {
        block.pieces.push(Piece {
            text: "]".into(),
            style: theme::muted(),
            link: state.link.clone(),
            ..Default::default()
        });
    }

    state.link = state.around_image.take();
}

pub(super) fn start_link(state: &mut MarkdownState<'_>, dest_url: &str, style: Style) {
    state.link = Some(dest_url.to_string());
    state
        .styles
        .push(style.fg(theme::pal().info()).add_modifier(Modifier::UNDERLINED));
}

pub(super) fn text_event(state: &mut MarkdownState<'_>, text: &str, style: Style) {
    if let Some((_, code)) = state.code.as_mut() {
        code.push_str(text);
        return;
    }

    let block = state.block.get_or_insert_with(|| {
        let margin = margin(&state.prefix, state.quote, state.lists.len());

        Block {
            pieces: Vec::new(),
            first: margin.clone(),
            rest: margin,
        }
    });

    let status = if state.heading { theme::accent_bold() } else { style };

    // a bare URL in text: clickable too
    for (i, part) in text.split(' ').enumerate() {
        if i > 0 {
            block.pieces.push(Piece {
                text: " ".into(),
                style: status,
                ..Default::default()
            });
        }

        // `(https://…)`, `<https://…>`, `"https://…"`: the URL without the marks around it
        let bare = part
            .find("https://")
            .or_else(|| part.find("http://"))
            .map(|i| crate::ui::urls::trimmed(&part[i..]).to_string());

        let url = state.link.clone().or(bare);

        let status = if url.is_some() && state.link.is_none() {
            status.fg(theme::pal().info()).add_modifier(Modifier::UNDERLINED)
        } else {
            status
        };

        block.pieces.push(Piece {
            text: part.to_string(),
            style: status,
            link: url,
            ..Default::default()
        });
    }
}

pub(super) fn inline_code(state: &mut MarkdownState<'_>, code: &str) {
    let block = state.block.get_or_insert_with(|| {
        let margin = margin(&state.prefix, state.quote, state.lists.len());

        Block {
            pieces: Vec::new(),
            first: margin.clone(),
            rest: margin,
        }
    });

    // a panel background: inline code never reads as a link; a path of an existing file is a file link
    let file = state.link.is_none().then(|| file_link(code)).flatten();
    let style = Style::default().fg(code_fg()).bg(theme::pal().surface0);

    let style = if file.is_some() {
        style.add_modifier(Modifier::UNDERLINED)
    } else {
        style
    };

    let copy = file.is_none().then(|| code.to_string());

    block.pieces.push(Piece {
        text: code.to_string(),
        style,
        link: file.or_else(|| state.link.clone()),
        copy,
    });
}

pub(super) fn line_break(state: &mut MarkdownState<'_>) {
    if let Some(block) = state.block.as_mut() {
        let (first, rest) = (block.first.clone(), block.rest.clone());
        let pieces = std::mem::take(&mut block.pieces);

        state.out.extend(wrap(&pieces, state.width, &first, &rest));
        block.first = rest;
    }
}
