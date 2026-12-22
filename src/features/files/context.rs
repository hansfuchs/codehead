use super::{Act, Entry, Rect, Row, View};

impl View {
    /// The context menu (ctrl+.): the actions of the file under the cursor.
    pub(crate) fn ctx_items(&mut self) -> (String, Vec<crate::ui::context_menu::Item<crate::ui::context_menu::Act>>) {
        ctx_items_view(self)
    }
    /// Opens the context menu above / below the cursor's row of the list: the preview stays in view.
    pub(crate) fn ctx_place(&self) -> crate::ui::context_menu::Place {
        let i = self.visible.get(self.at).map(|(i, _)| *i);
        let y = self
            .drawn
            .iter()
            .find(|(_, row)| matches!(row, Row::File(file) if Some(*file) == i))
            .map_or(self.list.y, |(y, _)| *y);

        crate::ui::context_menu::Place::At(Rect {
            y,
            height: 1,
            ..self.list
        })
    }
    /// A context menu command with 0 key of its own.
    pub(crate) fn ctx_cmd(&mut self, cmd: &str) -> Act {
        match cmd {
            "yazi" => Act::Yazi(
                self.cur()
                    .filter(|entry| entry.page().is_none())
                    .map_or_else(|| self.dir.clone(), |entry| entry.path.clone()),
            ),
            "copy path" => match self.cur() {
                Some(entry) => self.copy_path(entry),
                None => Act::None,
            },
            "prompt path" => self.cur().map_or(Act::None, |entry| Act::Prompt(entry.path.clone())),
            _ => Act::None,
        }
    }
}

impl View {
    /// ENTRY's path on the clipboard: relative to the work dir when inside it.
    pub(crate) fn copy_path(&self, entry: &Entry) -> Act {
        copy_path(&self.relative(&entry.path))
    }

    /// PATH relative to the work dir when inside it, else as is.
    pub(crate) fn relative(&self, path: &std::path::Path) -> String {
        path.strip_prefix(&self.dir).map_or_else(
            |_| path.display().to_string(),
            |relative| relative.display().to_string(),
        )
    }
}

fn copy_path(path: &str) -> Act {
    let ok = crate::infra::clip::copy(path);

    Act::Toast(if ok {
        format!("copied {path}")
    } else {
        "0 clipboard tool".into()
    })
}

fn ctx_items_view(view: &mut View) -> (String, Vec<crate::ui::context_menu::Item<crate::ui::context_menu::Act>>) {
    use crate::ui::context_menu::{Act as ContextAction, Item, key};

    let title = view.cur().map_or_else(
        || "files".to_string(),
        |entry| match entry.page() {
            Some(page) => super::web::label(page),
            None => entry
                .path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
        },
    );
    let web = view.cur().is_some_and(|entry| entry.page().is_some());

    let mut items = Vec::new();

    if view.cur().is_some() {
        let (open, prompt, copy) = if web {
            ("open in the browser", "the link into the prompt", "copy the link")
        } else {
            ("open in the IDE", "the path into the prompt", "copy the path")
        };

        items.push(Item::new(open, "e", key('e')));
        items.push(Item::new(prompt, "enter", ContextAction::Cmd("prompt path")));
        items.push(Item::new(copy, "y", ContextAction::Cmd("copy path")));
    }

    if !web {
        items.push(Item::new(
            "yazi on the file (its pick: into the prompt)",
            "",
            ContextAction::Cmd("yazi"),
        ));
    }

    items.push(Item::new("share: commit + push the home repo files", "S S", key('S')));
    items.push(Item::new("read the list again", "r", key('r')));

    (title, items)
}
