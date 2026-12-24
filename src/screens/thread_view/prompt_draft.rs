use super::{PathBuf, Value, View, json, prompt_path};

/// At most 1 draft write per this while typing.
const DRAFT_EVERY: std::time::Duration = std::time::Duration::from_millis(500);

impl View {
    /// The unsent prompt: the draft under a history step, else the prompt's text; with its pasted files.
    pub(super) fn prompt_draft(&self) -> String {
        let text = if self.prompt.hist_at.is_some() {
            self.prompt.draft.clone()
        } else {
            self.prompt.input.text()
        };

        // sent, not in the log yet: a crash before the host has it loses 0 messages
        let queued = self.queued_text().map(|text| json!({"text": text}));
        let unsent: Vec<Value> = self
            .prompt
            .pending
            .iter()
            .map(super::pending::Pending::draft)
            .chain(queued)
            .collect();
        if text.trim().is_empty() && unsent.is_empty() {
            return String::new();
        }

        let files: Vec<Value> = self
            .prompt
            .attachments
            .iter()
            .filter(|(marker, _)| text.contains(marker.as_str()))
            .map(|(marker, path)| json!([marker, path]))
            .collect();

        json!({"text": text, "attachments": files, "unsent": unsent}).to_string()
    }

    /// The unsent prompt to disk now, if it changed (0 text: 0 file): it survives a crash or a closed terminal.
    pub(super) fn save_prompt(&mut self) {
        let draft = self.prompt_draft();

        if draft != self.prompt.prompt_saved {
            self.write_prompt(draft);
        }
    }

    /// `save_prompt`, max. 1 write per `DRAFT_EVERY` (each wakes the thread dir's watchers). A send, 0 text: at once.
    pub(super) fn save_prompt_soon(&mut self) {
        let draft = self.prompt_draft();
        if draft == self.prompt.prompt_saved {
            return;
        }

        let sends = self.unlogged();
        let due = self
            .prompt
            .prompt_saved_at
            .is_none_or(|(at, saved_sends)| at.elapsed() >= DRAFT_EVERY || saved_sends != sends);

        if due || draft.is_empty() {
            self.write_prompt(draft);
        }
    }

    fn unlogged(&self) -> usize {
        self.prompt.pending.len() + usize::from(self.prompt.queued.is_some())
    }

    fn write_prompt(&mut self, draft: String) {
        let path = prompt_path(&self.id);

        let saved = if draft.is_empty() {
            remove_draft(&path)
        } else {
            crate::engine::write_quick(&path, draft.as_bytes())
        };

        match saved {
            Ok(()) => {
                self.prompt.prompt_saved = draft;
                self.prompt.prompt_saved_at = Some((std::time::Instant::now(), self.unlogged()));
            }
            Err(error) => self.toast(format!("prompt draft not saved: {error}")),
        }
    }

    /// The view opens: the unsent prompt of its last view back in the prompt.
    pub(super) fn load_prompt(&mut self) {
        let Ok(raw) = std::fs::read_to_string(prompt_path(&self.id)) else {
            return;
        };
        let Ok(value) = serde_json::from_str::<Value>(&raw) else {
            return;
        };

        // messages the log never got (a crash right after the send): back in the prompt
        let sent: Vec<(u64, &str)> = self
            .thread
            .items
            .iter()
            .filter_map(|item| match item {
                super::chat::Item::Prompt { from, text, ts, .. } if from == "owner" => Some((*ts, text.as_str())),
                _ => None,
            })
            .collect();

        let mut parts: Vec<String> = value["unsent"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|unsent| super::pending::never_logged(unsent, &sent))
            .collect();

        let text = value["text"].as_str().unwrap_or_default();

        if !text.trim().is_empty() {
            parts.push(text.to_string());
        }

        if parts.is_empty() {
            return;
        }

        let text = parts.join("\n\n");

        self.prompt.input.set_text(&text);
        self.prompt.input.move_end();
        self.prompt.attachments = value["attachments"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|pair| Some((pair[0].as_str()?.to_string(), PathBuf::from(pair[1].as_str()?))))
            .collect();

        // new pastes: numbers after the draft's markers (a dropped image: 0 file in the paste dir)
        for (marker, _) in &self.prompt.attachments {
            self.prompt.paster.seen(marker);
        }

        self.prompt.prompt_saved = raw;
    }
}

fn remove_draft(path: &PathBuf) -> Result<(), std::io::Error> {
    std::fs::remove_file(path).or_else(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            Ok(())
        } else {
            Err(error)
        }
    })
}
