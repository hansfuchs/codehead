use super::{Frame, KeyCode, KeyEvent, Path, PathBuf, Rect, View, store, tilde};

impl View {
    /// The repo roots the thread works in (its work dir 1st), with their labels
    /// (`repo ⎇ branch`); 0 repo: the work dir.
    pub(super) fn ide_dirs(&self) -> Vec<(PathBuf, String)> {
        let mut dirs: Vec<PathBuf> = Vec::new();
        let all = store::load(&self.id).map_or_default(|thread| thread.all_checkouts());

        for dir in all
            .iter()
            .map(|checkout| PathBuf::from(&checkout.dir))
            .filter(|dir| dir.is_dir())
            .chain([self.cwd.clone()])
        {
            push_top(&mut dirs, &dir);
        }

        dirs.into_iter()
            .map(|dir| {
                let spot = crate::screens::thread_view::workspot::spot(&dir, None);

                let label = match &spot.branch {
                    Some(branch) => format!("{} ⎇ {branch}", spot.repo),
                    None => spot.repo,
                };

                (dir, label)
            })
            .collect()
    }

    /// The quick modal's IDE row: the IDE on the repo root; several repos: the picker above the repos line.
    pub(super) fn ide_key(&mut self) {
        let dirs = self.ide_dirs();

        match dirs.len() {
            0 => self.open_ide(&self.cwd.clone()),
            1 => self.open_ide(&dirs[0].0.clone()),
            _ => self.ide.ide_pick = Some((0, 0)),
        }
    }

    /// Keys of the IDE's repo picker: ↑↓ move, enter opens, esc closes.
    pub(super) fn ide_pick_key(&mut self, key: KeyEvent) {
        let Some((cur, off)) = self.ide.ide_pick else { return };
        let count = self.ide_dirs().len().max(1);

        if let Some(next) = crate::ui::list_nav::key(
            &key,
            cur,
            count,
            crate::ui::dropdown::MAX_ROWS,
            crate::ui::list_nav::Keys::All,
        ) {
            self.ide.ide_pick = Some((next, off));
            return;
        }

        match key.code {
            KeyCode::Esc => self.ide.ide_pick = None,
            KeyCode::Char('k') => self.ide.ide_pick = Some(((cur + count - 1) % count, off)),
            KeyCode::Char('j') => self.ide.ide_pick = Some(((cur + 1) % count, off)),
            KeyCode::Enter | KeyCode::Char(' ') => self.ide_pick_open(cur),
            _ => {}
        }
    }

    /// Repo I of the picker: the IDE on it, the picker closed.
    pub(super) fn ide_pick_open(&mut self, i: usize) {
        self.ide.ide_pick = None;

        if let Some((dir, _)) = self.ide_dirs().into_iter().nth(i) {
            self.open_ide(&dir);
        }
    }

    /// The IDE on DIR (a window with DIR open: that one).
    pub(super) fn open_ide(&mut self, dir: &Path) {
        #[cfg(test)]
        {
            self.ide.ide_opened.push(dir.to_path_buf());
        }

        #[cfg(not(test))]
        self.open_editor_in(dir, |key| crate::infra::editor::args_dir(key, dir), None, &tilde(dir));
    }

    /// The IDE's repo picker above the repos line (the row below the prompt), at its left.
    pub(super) fn draw_ide_pick(&mut self, frame: &mut Frame, bounds: Rect) {
        let Some((cur, off)) = self.ide.ide_pick else {
            self.ide.ide_rows.clear();
            return;
        };

        let dirs = self.ide_dirs();
        let rows: Vec<crate::ui::dropdown::Row> = dirs
            .iter()
            .map(|(dir, label)| crate::ui::dropdown::Row {
                text: label.clone(),
                detail: tilde(dir),
                now: *dir == crate::screens::thread_view::workspot::top(&self.cwd),
                marks: Vec::new(),
            })
            .collect();
        let width = rows
            .iter()
            .map(|row| row.text.chars().count() + row.detail.chars().count() + 8)
            .max()
            .unwrap_or(0)
            .clamp(30, 90) as u16;
        let anchor = Rect {
            x: self.layout.hint_rect.x + 1,
            width,
            ..self.layout.hint_rect
        };
        let Some(row) = crate::ui::dropdown::place(anchor, width, rows.len(), bounds, true) else {
            return;
        };

        let (off, drawn) = crate::ui::dropdown::list(
            frame,
            row,
            crate::ui::dropdown::List {
                label: "open in IDE",
                note: "enter: open · esc: close",
                rows: &rows,
                cursor: cur.min(rows.len().saturating_sub(1)),
                offset: off,
                empty: "0 repos",
            },
        );

        self.ide.ide_pick = Some((cur, off));
        self.ide.ide_rows = drawn;
    }

    /// Start the IDE with ARGS (by its kind); the toast names WHAT, else why not; once: the trust hint.
    /// TARGET (file, line; None: the worktree): a window that has the worktree open gets it.
    pub(super) fn open_editor(
        &mut self,
        args: impl Fn(crate::infra::editor::Kind) -> Vec<std::ffi::OsString>,
        target: Option<(&str, u32)>,
        what: &str,
    ) {
        let worktree = self.cwd.clone();

        self.open_editor_in(&worktree, args, target, what);
    }

    /// [`Self::open_editor`] for the checkout WT.
    pub(super) fn open_editor_in(
        &mut self,
        worktree: &Path,
        build_command: impl Fn(crate::infra::editor::Kind) -> Vec<std::ffi::OsString>,
        target: Option<(&str, u32)>,
        what: &str,
    ) {
        // the setup tutorial: 0 IDE opens, the toast shows what would open
        if crate::infra::tutorial::active().is_some() {
            self.ide.tutor_ide = true;
            self.toast(format!("IDE: {what} · tutorial: your IDE opens here"));
            return;
        }

        // the code tab's checkout: the file opens in its editor, at its line
        let path = target.map(|(file, line)| (worktree.join(file), line));
        if super::workspot::top(worktree) == self.panes.code.dir
            && self.open_in_code_tab(path.as_ref().map(|(file, line)| (file.as_path(), *line)))
        {
            return;
        }

        let Some(editor) = crate::infra::editor::find() else {
            self.toast("IDE: 0 found · setting editor (code, cursor, zed, idea …)");
            return;
        };

        // a terminal editor: full screen in this terminal (the view loop suspends codehead)
        if editor.kind.in_terminal() {
            let mut argv: Vec<std::ffi::OsString> = vec![editor.bin.clone().into()];

            argv.extend(build_command(editor.kind));
            self.panes.outside = Some(argv);
            return;
        }

        let argv = build_command(editor.kind);

        match crate::infra::editor::spawn(&editor, &argv) {
            Ok(()) => {
                let hint = crate::infra::editor::trust_hint(worktree);

                self.toast(hint.unwrap_or_else(|| format!("IDE: {what}")));
            }
            Err(err) => self.toast(format!("IDE: {err}")),
        }
    }
}

fn push_top(dirs: &mut Vec<PathBuf>, dir: &Path) {
    let top = crate::screens::thread_view::workspot::top(dir);

    if !dirs.contains(&top) {
        dirs.push(top);
    }
}
