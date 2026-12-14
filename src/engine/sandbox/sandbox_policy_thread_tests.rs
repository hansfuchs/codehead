use super::*;

/// The thread's record with AGENT out of the sandbox (`>sandbox`), saved for `of` to load.
fn thread_with_agent_outside(agent: &str, dir: &Path) -> crate::engine::store::Thread {
    let mut thread = crate::engine::store::Thread::new("t", "task", dir, vec![agent.into()]);

    thread.set_outside_sandbox(agent, true);
    std::fs::create_dir_all(crate::engine::store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    thread
}

#[test]
fn an_agent_the_owner_let_out_of_the_thread_sandbox_spawns_without_it() {
    let dir = std::env::temp_dir().join(format!("codehead-sandbox-thread-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();

    let thread = thread_with_agent_outside("ada", &dir);
    let ada = crate::engine::roster::Agent {
        name: "ada".into(),
        ..Default::default()
    };
    let spec = crate::engine::harness::Spec {
        agent: &ada,
        thread: &thread.id,
        dir: &dir,
        resume: None,
        fork: false,
        system: "",
        exe: Path::new("/0"),
        extra: &[],
        space: None,
    };
    let harness = crate::engine::harnesses::get("opencode").unwrap();

    let (command, policy) = crate::engine::harness::harness_command(harness.bin, &spec, harness).unwrap();

    assert!(policy.is_none());
    assert_eq!(command.get_program(), harness.bin);

    // another agent of the same thread keeps its sandbox
    let bob = crate::engine::roster::Agent {
        name: "bob".into(),
        ..Default::default()
    };

    assert!(!bob.sandbox_off(Some(&thread)));
    assert!(ada.sandbox_off(Some(&thread)));

    let _ = std::fs::remove_dir_all(&dir);
    let _ = crate::engine::store::delete(&thread.id);
}
