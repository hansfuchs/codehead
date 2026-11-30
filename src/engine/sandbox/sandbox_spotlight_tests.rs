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

    let kept = kept(listed, &[PathBuf::from("/h/.ssh")]);

    assert_eq!(
        kept,
        [
            PathBuf::from("/h/projects/app/certs/dev.pem"),
            PathBuf::from("/h/Downloads/client_secret_1.json")
        ]
    );
}
