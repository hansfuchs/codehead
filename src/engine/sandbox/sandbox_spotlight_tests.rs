use super::*;

/// Hits of the broad query: key files kept; source code, skipped dirs, build output out.
#[test]
fn spotlight_hits_keep_key_files_only() {
    let listed = "/h/projects/app/certs/dev.pem\n\
        /h/projects/app/src/oauth.ts\n\
        /h/projects/app/node_modules/pkg/test.pem\n\
        /h/projects/app/dist/server.key\n\
        /h/.ssh/id_ed25519\n\
        /h/Downloads/client_secret_1.json\n";

    let home = Path::new("/h");
    let kept = kept(listed, (home, home), &[PathBuf::from("/h/.ssh")]);

    assert_eq!(
        kept,
        [
            PathBuf::from("/h/projects/app/certs/dev.pem"),
            PathBuf::from("/h/Downloads/client_secret_1.json")
        ]
    );
}

/// mdfind's resolved paths (`/private/var/…`): back under HOME as given (`/var/…`), 0 twice.
#[test]
fn spotlight_hits_keep_the_given_spelling_of_home() {
    let listed = "/private/var/h/projects/app/dev.pem\n/private/var/h/.ssh/id_ed25519\n";

    let kept = kept(
        listed,
        (Path::new("/var/h"), Path::new("/private/var/h")),
        &[PathBuf::from("/var/h/.ssh")],
    );

    assert_eq!(kept, [PathBuf::from("/var/h/projects/app/dev.pem")]);
}
