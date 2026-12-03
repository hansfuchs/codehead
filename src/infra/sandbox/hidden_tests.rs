use super::*;

/// A temp dir NAME with the entries MAKE puts in.
fn dir(name: &str, make: impl Fn(&Path)) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-hidden-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).expect("dir");
    make(&dir);
    dir
}

/// macOS's `~/Library` holds a `Cookies` dir: 0 profile, its app support stays readable.
#[test]
fn a_cookies_dir_marks_no_session() {
    let library = dir("library", |dir| {
        std::fs::create_dir(dir.join("Cookies")).expect("cookies");
    });

    let found = is_session(&library);

    assert!(!found);

    let _ = std::fs::remove_dir_all(&library);
}

/// Chromium's `Cookies` file, Firefox's `profiles.ini`, a `Local Storage` dir: each a profile.
#[test]
fn profile_marks_of_their_kind_mark_a_session() {
    let chromium = dir("chromium", |dir| {
        std::fs::write(dir.join("Cookies"), "").expect("cookies");
    });

    let firefox = dir("firefox", |dir| {
        std::fs::write(dir.join("profiles.ini"), "").expect("ini");
    });

    let electron = dir("electron", |dir| {
        std::fs::create_dir(dir.join("Local Storage")).expect("storage");
    });

    let found = [&chromium, &firefox, &electron].map(|dir| is_session(dir));

    assert_eq!(found, [true; 3]);

    for dir in [chromium, firefox, electron] {
        let _ = std::fs::remove_dir_all(dir);
    }
}
