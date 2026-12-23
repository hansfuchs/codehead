//! The tutorial's threads, made again when the owner deletes or archives one a quest still needs.

use super::sandbox::seed;
use super::{Coach, MARKER, Member, Path, TASK, Task, store, style_path};

pub(super) struct Threads {
    /// The thread of the quests up to the merge.
    pub main: String,
    /// The 2nd thread: a finished fix.
    pub seeded: String,
    /// The thread of the sequence quest.
    pub started: Option<String>,
}

pub(super) fn gone(id: &str) -> bool {
    store::load(id).is_none_or(|thread| thread.state == "archived")
}

/// Thread ID out of the archive. false: it is deleted.
fn unarchived(id: &str) -> bool {
    crate::domain::threads::unarchive(id).is_ok() && !gone(id)
}

impl Threads {
    /// A thread the quests still need is deleted or archived.
    pub(super) fn broken(&self, coach: &Coach) -> bool {
        gone(&self.main) || self.seeded_gone(coach) || self.started_gone(coach)
    }

    fn seeded_gone(&self, coach: &Coach) -> bool {
        !coach.is_done(Task::Switch) && gone(&self.seeded)
    }

    fn started_gone(&self, coach: &Coach) -> bool {
        coach.current() == Some(Task::SequenceRun) && self.started.as_deref().is_some_and(gone)
    }

    /// Every missing thread back. The note for the owner.
    pub(super) fn repair(
        &mut self,
        coach: &mut Coach,
        crew: &[Member],
        repo: &Path,
        root: &Path,
    ) -> Result<&'static str, String> {
        if self.started_gone(coach) {
            coach.tick(Task::SequenceRun);
        }

        if self.seeded_gone(coach) && !unarchived(&self.seeded) {
            self.seeded = seed(repo, &coach.builder)?;
        }

        if !gone(&self.main) {
            return Ok("that thread is gone: the tutorial goes on here");
        }

        let note = "the tutorial needs its thread: it is back";

        if unarchived(&self.main) {
            return Ok(note);
        }

        self.main = main_thread(crew, repo)?;
        coach.restart_quest();

        if !coach.is_done(Task::Send) {
            draft_task(&self.main, root);
        }

        Ok(note)
    }
}

/// The quests' thread, 0 message in it yet. Its id.
pub(super) fn main_thread(crew: &[Member], repo: &Path) -> Result<String, String> {
    let names = crew.iter().map(|member| member.name.clone()).collect();
    let thread = store::Thread::new("tutorial", "", repo, names);

    thread.save()?;

    Ok(thread.id)
}

/// The 1st task in the prompt of thread ID.
pub(super) fn draft_task(id: &str, root: &Path) {
    crate::domain::drafts::save_prompt_draft_files(id, TASK, &[(MARKER.to_string(), style_path(root))]);
}
