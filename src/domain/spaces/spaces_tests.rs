use std::path::Path;

use super::{Space, cli, home_repo, load, of_dir, of_remote, of_repo, remote_owner, seed};
use crate::infra::fixture::{sh, temp_dir};

fn write(dir: &Path, id: &str, text: &str) {
    std::fs::write(dir.join(format!("{id}.toml")), text).unwrap();
}

#[test]
fn load_reads_each_file_with_its_stem_as_id() {
    let dir = temp_dir("spaces-load");

    write(
        &dir,
        "work",
        "name = \"Work\"\ncolor = \"teal\"\nroots = [\"/w\"]\n[github]\nowners = [\"acme\"]\n",
    );
    write(&dir, "private", "subscriptions = [\"claude@me\"]\nhome = \"~/x\"\n");

    let spaces = load(&dir).unwrap();

    let ids: Vec<&str> = spaces.iter().map(|space| space.id.as_str()).collect();

    assert_eq!(ids, ["private", "work"]);
    assert_eq!((spaces[1].name.as_str(), spaces[1].color.as_str()), ("Work", "teal"));
    assert_eq!(spaces[1].github.owners, ["acme"]);
    assert_eq!((spaces[0].name.as_str(), spaces[0].color.as_str()), ("private", "sky"));
}

#[test]
fn load_without_dir_gives_0_spaces() {
    let dir = temp_dir("spaces-none").join("missing");

    assert_eq!(load(&dir), Ok(Vec::new()));
}

#[test]
fn load_refuses_bad_color_bad_id_and_shared_keys() {
    let dir = temp_dir("spaces-bad");

    write(&dir, "work", "color = \"red\"\n");

    assert!(load(&dir).unwrap_err().contains("color \"red\""));

    write(&dir, "work", "subscriptions = [\"claude@work\"]\n");
    write(&dir, "private", "subscriptions = [\"claude@work\"]\n");

    assert_eq!(
        load(&dir).unwrap_err(),
        "subscription claude@work in 2 spaces: private and work"
    );

    write(&dir, "private", "[github]\nowners = [\"Acme\"]\n");
    write(&dir, "work", "[github]\nowners = [\"acme\"]\n");

    assert_eq!(
        load(&dir).unwrap_err(),
        "github owner acme in 2 spaces: private and work"
    );

    std::fs::remove_file(dir.join("private.toml")).unwrap();
    write(&dir, "my_space", "");

    assert!(load(&dir).unwrap_err().contains("spaces/my_space.toml: file name"));
}

#[test]
fn of_repo_takes_the_longest_folder() {
    let dir = temp_dir("spaces-roots");

    write(&dir, "private", "roots = [\"/p\"]\n");
    write(&dir, "work", "roots = [\"/p/work\"]\n");
    let spaces = load(&dir).unwrap();

    let id = |path: &str| of_repo(&spaces, Path::new(path)).map(|space| space.id.clone());

    assert_eq!(id("/p/work/api").as_deref(), Some("work"));
    assert_eq!(id("/p/other").as_deref(), Some("private"));
    assert_eq!(id("/p/workshop").as_deref(), Some("private"));
    assert_eq!(id("/elsewhere"), None);
}

#[test]
fn remote_owner_reads_ssh_scp_and_https() {
    let pair = |host: &str, owner: &str| Some((host.to_string(), owner.to_string()));

    assert_eq!(remote_owner("git@github.com:Acme/api.git"), pair("github.com", "acme"));
    assert_eq!(
        remote_owner("ssh://git@git.acme.io:2222/team/api"),
        pair("git.acme.io", "team")
    );
    assert_eq!(remote_owner("https://github.com/me/notes\n"), pair("github.com", "me"));
    assert_eq!(remote_owner("/srv/repo.git"), None);
}

#[test]
fn of_remote_matches_owner_and_host() {
    let dir = temp_dir("spaces-remote");

    write(&dir, "work", "[github]\nowners = [\"acme\", \"git.acme.io/team\"]\n");
    let spaces = load(&dir).unwrap();

    let id = |url: &str| of_remote(&spaces, url).map(|space| space.id.clone());

    assert_eq!(id("git@github.com:ACME/api.git").as_deref(), Some("work"));
    assert_eq!(id("https://git.acme.io/team/api").as_deref(), Some("work"));
    assert_eq!(id("https://git.acme.io/acme/api"), None);
    assert_eq!(id("git@github.com:team/api.git"), None);
}

#[test]
fn of_dir_falls_back_to_the_origin_owner() {
    let dir = temp_dir("spaces-dir");
    let repo = dir.join("repo");

    std::fs::create_dir_all(&repo).unwrap();
    sh(
        &repo,
        "git init -q && git remote add origin git@github.com:acme/api.git",
    );
    write(&dir, "work", "[github]\nowners = [\"acme\"]\n");
    let spaces = load(&dir).unwrap();

    let space = of_dir(&spaces, &repo);

    assert_eq!(space.map(|space| space.id.as_str()), Some("work"));
}

#[test]
fn cli_add_and_folder_write_and_check() {
    let dir = temp_dir("spaces-cli");
    let folder = dir.join("work-repos");

    std::fs::create_dir_all(&folder).unwrap();

    cli::add(&dir, "work", "teal").unwrap();
    cli::folder(&dir, "work", &folder).unwrap();
    let again = cli::folder(&dir, "work", &folder).unwrap();

    cli::add(&dir, "private", "sky").unwrap();
    let clash = cli::folder(&dir, "private", &folder).unwrap_err();

    assert!(again.ends_with("already there"));
    assert!(clash.contains("in 2 spaces: private and work"), "{clash}");
    assert!(
        !std::fs::read_to_string(dir.join("private.toml"))
            .unwrap()
            .contains("roots")
    );
    assert_eq!(cli::add(&dir, "work", "sky").unwrap_err(), "space work: already there");
    assert!(cli::list(&dir).unwrap().contains("work  work  teal  folders: "));
}

#[test]
fn seed_writes_the_shipped_spaces_into_an_absent_dir() {
    let dir = temp_dir("spaces-seed").join("spaces");

    seed(&dir, &[]).unwrap();

    let spaces = load(&dir).unwrap();

    let shipped: Vec<(&str, &str)> = spaces
        .iter()
        .map(|space| (space.id.as_str(), space.color.as_str()))
        .collect();

    assert_eq!(shipped, [("personal", "mauve"), ("work", "sky")]);
}

#[test]
fn seed_leaves_an_empty_dir_empty() {
    let dir = temp_dir("spaces-seed-empty");

    seed(&dir, &["claude@work".to_string()]).unwrap();

    assert_eq!(load(&dir), Ok(Vec::new()));
}

#[test]
fn seed_puts_accounts_into_spaces_by_name() {
    let dir = temp_dir("spaces-seed-names").join("spaces");
    let accounts = [
        "claude@work",
        "codex@work",
        "claude@personal",
        "codex@private",
        "claude@other",
    ]
    .map(str::to_string);

    seed(&dir, &accounts).unwrap();

    let spaces = load(&dir).unwrap();

    assert_eq!(spaces[0].subscriptions, ["claude@personal", "codex@private"]);
    assert_eq!(spaces[1].subscriptions, ["claude@work", "codex@work"]);
}

#[test]
fn home_repo_is_the_space_home_never_the_setting_of_another() {
    let home = temp_dir("spaces-home");
    let space = |home: &str| Space {
        id: "work".into(),
        home: home.into(),
        ..Space::default()
    };

    assert_eq!(home_repo(Some(&space(&home.to_string_lossy()))), Some(home.clone()));
    assert_eq!(home_repo(Some(&space(&home.join("missing").to_string_lossy()))), None);
    assert_eq!(home_repo(Some(&space(""))), crate::infra::config::home_repo());
    assert_eq!(home_repo(None), crate::infra::config::home_repo());
}
