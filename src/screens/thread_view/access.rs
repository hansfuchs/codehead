use super::View;

impl View {
    /// The thread's sandbox access panel (the quick menu's `w`).
    pub(super) fn open_access(&mut self) {
        let thread = crate::engine::store::load(&self.id);
        let hidden = crate::engine::remote::tier_of(thread.as_ref()) != crate::infra::sandbox::Tier::Off;
        let own = thread.map_or_default(|thread| thread.access);
        let title = self.title.lines().next().unwrap_or_default().to_string();
        let mut fixed = self.checkout_state.checkouts.clone();

        if fixed.is_empty() {
            fixed.push(self.cwd.clone());
        }

        self.access_panel = Some(
            crate::ui::access_panel::Panel::open(&title, Some(&self.id), &own, &fixed).with_spaces(
                self.agents.space.as_deref(),
                &self.agents.spaces,
                hidden,
            ),
        );
        self.stream.dirty = true;
    }

    /// A key / click of the access panel: a save goes to the thread's record; each agent's
    /// session restarts in the new sandbox at its next turn (`Host::ensure`).
    pub(super) fn access_pick(&mut self, pick: crate::ui::access_panel::Pick) {
        use crate::ui::access_panel::Pick;

        self.stream.dirty = true;

        match pick {
            Pick::Stay => {}
            Pick::Close => self.access_panel = None,
            Pick::Save(access) => {
                self.access_panel = None;
                self.save_access(access);
            }
        }
    }

    fn save_access(&mut self, access: crate::domain::sandbox_access::Access) {
        match crate::engine::store::update(&self.id, |thread| thread.access = access) {
            Ok(thread) => {
                let applied = crate::domain::sandbox_access::of_record(&thread);

                self.toast(format!(
                    "sandbox access: {} · at the agents' next turn",
                    applied.summary()
                ));
            }
            Err(error) => self.toast(format!("sandbox access: {error}")),
        }
    }
}
