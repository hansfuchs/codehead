use std::path::Path;

use super::super::sources::threads;

fn saved_in(space: Option<&str>, title: &str) -> String {
    let mut thread = crate::engine::store::Thread::new(title, "task", Path::new("/tmp"), Vec::new());

    thread.space = space.map(String::from);
    thread.save().unwrap();
    thread.id
}

#[test]
fn threads_of_a_work_prompt_leave_personal_threads_out() {
    let personal = saved_in(Some("personal"), "picker personal");
    let work = saved_in(Some("work"), "picker work");
    let unspaced = saved_in(None, "picker unspaced");

    let ids = |space: Option<&str>| threads(space).into_iter().map(|item| item.id).collect::<Vec<_>>();
    let in_work = ids(Some("work"));
    let in_none = ids(None);

    assert!(in_work.contains(&work) && in_work.contains(&unspaced), "{in_work:?}");
    assert!(!in_work.contains(&personal), "{in_work:?}");
    assert!(
        [personal, work, unspaced].iter().all(|id| in_none.contains(id)),
        "0 space: every thread"
    );
}
