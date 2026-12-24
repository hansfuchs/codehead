use super::*;

use crate::domain::sandbox_access::Rule as Grant;
use crate::engine::sandbox::{Inputs, build};
use crate::infra::sandbox::Backend;

/// A home with 2 spaces: `personal` and `work`, whose `p/client` repo lies inside personal's folder.
struct Fixture {
    base: PathBuf,
    personal: PathBuf,
    blog: PathBuf,
    client: PathBuf,
    app: PathBuf,
    data: PathBuf,
    scratch: PathBuf,
    spaces: Vec<Space>,
    threads: Vec<Thread>,
}

impl Fixture {
    fn ground(&self) -> Ground<'_> {
        Ground {
            spaces: &self.spaces,
            threads: &self.threads,
            data: self.data.clone(),
            scratch: self.scratch.clone(),
            drafts: self.base.join("drafts"),
        }
    }

    fn own(&self) -> &Thread {
        &self.threads[0]
    }

    fn inputs(&self, template: Template, rules: Vec<Grant>) -> Inputs {
        Inputs {
            home: self.base.join("home"),
            checkouts: vec![self.app.clone()],
            git_dirs: vec![self.app.join(".git")],
            others: vec![self.blog.clone(), self.client.clone()],
            worktrees: self.data.join("worktrees"),
            codehead: vec![self.data.clone()],
            access: Access {
                template: Some(template),
                rules,
            },
            ..Inputs::default()
        }
    }

    /// The policy of the own thread under TEMPLATE with RULES, walls on.
    fn policy(&self, template: Template, rules: Vec<Grant>) -> Policy {
        let inputs = self.inputs(template, rules);
        let mut policy = build(&inputs);

        apply(&of(self.own(), template, &self.ground()), &keep(&inputs), &mut policy);
        policy
    }
}

fn thread(id: &str, space: Option<&str>, dir: &Path) -> Thread {
    let mut thread = Thread::new(id, "", dir, vec!["ada".into()]);

    thread.id = id.to_string();
    thread.space = space.map(str::to_string);
    thread
}

fn space(id: &str, roots: &[&Path]) -> Space {
    Space {
        id: id.to_string(),
        roots: roots.iter().map(|root| root.display().to_string()).collect(),
        ..Space::default()
    }
}

fn fixture(name: &str) -> Fixture {
    let base = crate::infra::fixture::temp_dir(&format!("walls-{name}"))
        .canonicalize()
        .unwrap();
    let home = base.join("home");
    let personal = home.join("p");
    let data = base.join("data");
    let scratch = base.join("scratch");
    let work = home.join("work");
    let blog = personal.join("blog");
    let client = personal.join("client");
    let app = work.join("app");
    let mate_tree = data.join("worktrees").join("app").join("mate");
    let foreign_tree = data.join("worktrees").join("blog").join("foreign");

    for dir in [&blog, &client, &app, &mate_tree, &foreign_tree] {
        std::fs::create_dir_all(dir.join(".git")).unwrap();
    }

    std::fs::create_dir_all(&scratch).unwrap();

    for dir in [
        "threads/own",
        "threads/mate",
        "threads/foreign",
        "threads/loose",
        "bin",
        "logs",
    ] {
        std::fs::create_dir_all(data.join(dir)).unwrap();
    }

    let threads = vec![
        thread("own", Some("work"), &app),
        thread("mate", Some("work"), &mate_tree),
        thread("foreign", Some("personal"), &foreign_tree),
        thread("loose", None, &home),
    ];

    Fixture {
        spaces: vec![space("personal", &[&personal]), space("work", &[&work, &client])],
        threads,
        base,
        personal,
        blog,
        client,
        app,
        data,
        scratch,
    }
}

fn profile(policy: &Policy) -> String {
    let backend = Backend::Seatbelt(PathBuf::from("/usr/bin/sandbox-exec"));
    let command = crate::infra::sandbox::command(&backend, policy, "true", Path::new("/"), Path::new("/x"));

    command
        .get_args()
        .nth(1)
        .map(|profile| profile.to_string_lossy().to_string())
        .unwrap()
}

fn line(verb: &str, path: &Path) -> String {
    format!("({verb} (subpath \"{}\"))", path.display())
}

/// The rule of the last pattern in PATTERNS that matches PATH (a profile's last match wins).
fn matched(patterns: &[(Rule, String)], path: &Path) -> Option<Rule> {
    patterns
        .iter()
        .filter(|(_, pattern)| {
            regex::Regex::new(pattern)
                .unwrap()
                .is_match(&path.display().to_string())
        })
        .map(|(rule, _)| *rule)
        .next_back()
}

#[test]
fn a_thread_of_a_space_reads_0_folder_of_another_space_in_each_template() {
    let fixture = fixture("hidden");

    for template in [Template::Open, Template::Read, Template::Private] {
        let policy = fixture.policy(template, Vec::new());

        let profile = profile(&policy);
        let reached = policy
            .write
            .iter()
            .chain(&policy.read)
            .chain(&policy.protect)
            .any(|path| path.starts_with(&fixture.personal) && !path.starts_with(&fixture.client));

        assert!(
            profile.contains(&line("deny file-read* file-write*", &fixture.personal)),
            "{template:?}: {profile}"
        );
        assert!(!reached, "{template:?}: {policy:?}");
        assert!(policy.rules().contains(&(Rule::Hide, fixture.personal.clone())));
    }
}

#[test]
fn an_own_folder_inside_another_spaces_folder_stays_visible() {
    let fixture = fixture("nested");

    let open = fixture.policy(Template::Open, Vec::new());
    let read = fixture.policy(Template::Read, Vec::new());

    let rules = read.rules();
    let hidden = rules
        .iter()
        .position(|rule| *rule == (Rule::Hide, fixture.personal.clone()));
    let shown = rules
        .iter()
        .position(|rule| *rule == (Rule::Read, fixture.client.clone()));
    let profile = profile(&read);
    let denied = profile.find(&line("deny file-read* file-write*", &fixture.personal));
    let allowed = profile.find(&line("allow file-read*", &fixture.client));

    assert!(open.write.contains(&fixture.client));
    assert!(hidden.is_some() && shown > hidden, "{rules:?}");
    assert!(denied.is_some() && allowed > denied, "{profile}");
}

#[test]
fn a_thread_of_0_space_gets_the_policy_of_today() {
    let mut fixture = fixture("unspaced");

    fixture.threads[0].space = None;

    let walls = of(fixture.own(), Template::Read, &fixture.ground());
    let inputs = fixture.inputs(Template::Read, Vec::new());
    let mut policy = build(&inputs);
    let before = profile(&policy);

    apply(&walls, &keep(&inputs), &mut policy);

    assert_eq!(walls, Walls::default());
    assert_eq!(profile(&policy), before);
}

#[test]
fn a_grant_into_another_spaces_folder_drops_with_a_note_of_it_only() {
    let fixture = fixture("grants");
    let grant = |path: PathBuf, level: Level| Grant { path, level };
    let access = Access {
        template: None,
        rules: vec![
            grant(fixture.blog.clone(), Level::Write),
            grant(fixture.client.join("docs"), Level::Read),
            grant(fixture.personal.join("secret"), Level::Hidden),
            grant(fixture.base.join("elsewhere"), Level::Read),
        ],
    };

    let walls = of(fixture.own(), Template::Read, &fixture.ground());
    let (kept, dropped) = walled_grants(&access, &walls);

    assert_eq!(dropped, vec![grant(fixture.blog.clone(), Level::Write)]);
    assert_eq!(kept.rules, access.rules[1..].to_vec());
    assert_eq!(
        dropped_note(&dropped),
        format!(
            "access dropped: {} write. A thread of a space never reaches another space's folders",
            fixture.blog.display()
        )
    );
}

#[test]
fn the_data_dir_shows_the_own_and_the_space_records_only() {
    let fixture = fixture("data");
    let records = |id: &str| fixture.data.join("threads").join(id);
    let mate_tree = fixture.data.join("worktrees/app/mate");
    let foreign_tree = fixture.data.join("worktrees/blog/foreign");

    let read = fixture.policy(Template::Read, Vec::new());
    let private = fixture.policy(Template::Private, Vec::new());

    let rules = read.rules();

    assert!(rules.contains(&(Rule::Hide, fixture.data.clone())));
    assert!(rules.contains(&(Rule::Read, records("own"))));
    assert!(rules.contains(&(Rule::Read, records("mate"))));
    assert!(rules.contains(&(Rule::Read, fixture.data.join("bin"))));
    assert!(
        !rules
            .iter()
            .any(|(_, path)| path == &records("foreign") || path == &records("loose"))
    );
    assert!(read.read.contains(&mate_tree) || read.write.contains(&mate_tree));
    assert!(read.hide.contains(&foreign_tree));
    assert!(!private.read.contains(&mate_tree) && !private.write.contains(&mate_tree));
    assert!(!read.protect.contains(&fixture.data));
}

#[test]
fn claude_scratchpads_of_another_spaces_folders_stay_hidden() {
    let fixture = fixture("scratch");
    let name = |path: &Path| crate::infra::claude::project_name(path);
    let pad = |path: &Path| fixture.scratch.join(name(path)).join("session/scratchpad");

    for folder in [&fixture.blog, &fixture.client] {
        std::fs::create_dir_all(fixture.scratch.join(name(folder))).unwrap();
    }

    let walls = of(fixture.own(), Template::Read, &fixture.ground());

    assert_eq!(matched(&walls.patterns, &pad(&fixture.personal)), Some(Rule::Hide));
    assert_eq!(matched(&walls.patterns, &pad(&fixture.blog)), Some(Rule::Hide));
    assert_eq!(matched(&walls.patterns, &pad(&fixture.client)), Some(Rule::Write));
    assert_eq!(matched(&walls.patterns, &pad(&fixture.app)), Some(Rule::Write));
    assert_eq!(matched(&walls.patterns, &pad(&fixture.base)), None);
    assert!(walls.hide.contains(&fixture.scratch.join(name(&fixture.blog))));
    assert!(!walls.hide.contains(&fixture.scratch.join(name(&fixture.client))));
}

#[test]
fn seatbelt_writes_the_scratchpad_patterns_after_the_paths() {
    let fixture = fixture("profile");

    let policy = fixture.policy(Template::Read, Vec::new());

    let profile = profile(&policy);
    let pattern = format!(
        "(deny file-read* file-write* (regex #\"^{}/{}(-|/|$)\"))",
        escape(&fixture.scratch.display().to_string()),
        crate::infra::claude::project_name(&fixture.personal)
    );
    let paths = profile.find(&line("deny file-read* file-write*", &fixture.personal));

    assert!(profile.find(&pattern) > paths, "{profile}");
}

#[test]
fn an_unsandboxed_agent_of_a_spaced_thread_waits_for_the_owner() {
    let fixture = fixture("refusal");
    let agent = crate::engine::roster::Agent {
        name: "ada".into(),
        ..crate::engine::roster::Agent::default()
    };
    let off = crate::engine::roster::Agent {
        sandbox: Some("off".into()),
        ..agent.clone()
    };
    let mut confirmed = fixture.own().clone();

    confirmed.set_outside_sandbox("ada", true);

    assert_eq!(refusal(&agent, fixture.own(), true, 2), Err(REFUSAL.to_string()));
    assert_eq!(refusal(&off, fixture.own(), false, 2), Err(REFUSAL.to_string()));
    assert_eq!(refusal(&agent, fixture.own(), false, 2), Ok(()));
    assert_eq!(refusal(&agent, fixture.own(), true, 1), Ok(()));
    assert_eq!(refusal(&agent, &fixture.threads[3], true, 2), Ok(()));
    assert_eq!(refusal(&off, &confirmed, true, 2), Ok(()));
}

#[test]
fn the_spaces_files_stay_read_only_in_every_sandbox() {
    let files = super::super::policy::codehead_files();

    assert!(files.iter().any(|dir| crate::domain::spaces::dir().starts_with(dir)));
}

/// bwrap binds a path again inside a tmpfs: under another space's folder only the own folder, after the tmpfs.
#[test]
fn bwrap_mounts_a_tmpfs_on_another_spaces_folder_and_binds_only_the_own_inside() {
    let fixture = fixture("bwrap");
    let backend = Backend::Bwrap(PathBuf::from("/usr/bin/bwrap"));

    for template in [Template::Open, Template::Read, Template::Private] {
        let policy = fixture.policy(template, Vec::new());

        let command = crate::infra::sandbox::command(&backend, &policy, "true", Path::new("/"), Path::new("/x"));
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect();
        let tmpfs = args
            .windows(2)
            .position(|pair| pair == ["--tmpfs", &fixture.personal.display().to_string()]);
        let client = args.iter().position(|arg| *arg == fixture.client.display().to_string());
        let bound = args
            .windows(2)
            .filter(|pair| ["--bind", "--ro-bind"].contains(&pair[0].as_str()))
            .map(|pair| Path::new(&pair[1]))
            .filter(|path| path.starts_with(&fixture.personal))
            .collect::<Vec<_>>();

        assert!(tmpfs.is_some() && client > tmpfs, "{template:?}: {args:?}");
        assert_eq!(bound, vec![fixture.client.as_path()], "{template:?}: {args:?}");
    }
}

/// 1 broken space file: nobody knows the other spaces' folders, so all of $HOME hides. The thread's own checkout stays.
#[test]
fn broken_space_files_close_the_walls() {
    let fixture = fixture("broken");
    let spaces = known_spaces(Err("spaces/work.toml: typo".into()), fixture.own());
    let ground = Ground {
        spaces: &spaces,
        ..fixture.ground()
    };

    let walls = of(fixture.own(), Template::Open, &ground);

    assert!(
        walls.hide.contains(&real(&crate::infra::config::expand("~"))),
        "{walls:?}"
    );
    assert!(!walls.hide.iter().any(|dir| fixture.app.starts_with(dir)), "{walls:?}");
}

/// A thread in the home folder holds every repo below it: a job in a repo is of the repo's own thread.
#[test]
fn a_job_belongs_to_the_thread_with_the_closest_checkout() {
    let fixture = fixture("deepest");
    let mut records = fixture.threads.clone();

    records.rotate_right(1);

    let found = |dir: &Path| deepest(records.clone(), dir).map(|thread| thread.id);

    assert_eq!(records[0].id, "loose");
    assert_eq!(found(&fixture.app).as_deref(), Some("own"));
    assert_eq!(found(&fixture.blog).as_deref(), Some("loose"));
    assert_eq!(found(Path::new("/nowhere")), None);
}
