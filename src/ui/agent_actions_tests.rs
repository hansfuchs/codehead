use super::*;

#[test]
fn delete_takes_the_agent_off_its_threads_and_keeps_a_thread_left_with_0_agents() {
    let dir = std::env::temp_dir();
    let shared = store::Thread::new("shared", "task", &dir, vec!["leaver".into(), "ada".into()]);
    let alone = store::Thread::new("alone", "task", &dir, vec!["leaver".into()]);

    shared.save().unwrap();
    alone.save().unwrap();

    // 0 roster file: the roster lives in the owner's config dir, the archive step only reports
    let agent = Agent {
        name: "leaver".into(),
        ..Default::default()
    };
    let uses: Vec<Use> = [&shared, &alone]
        .iter()
        .map(|thread| Use {
            thread_id: thread.id.clone(),
            title: thread.title.clone(),
            ..Default::default()
        })
        .collect();

    delete(&agent, &uses, &dir);

    assert_eq!(store::load(&shared.id).unwrap().agents, ["ada"]);
    assert!(
        store::load(&alone.id).unwrap().agents.is_empty(),
        "0 agents: 0 lead added"
    );
    assert_eq!(store::load(&alone.id).unwrap().title, "alone", "the thread stays");
}
