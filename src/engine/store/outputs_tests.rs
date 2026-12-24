use super::{keep, mask, path, prune, whole_name, write};
use crate::engine::store::OUTPUT_CAP;

#[test]
fn a_cut_output_is_kept_whole_on_the_disk_for_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;

    let output = format!("{}\ntest result: FAILED", "line\n".repeat(OUTPUT_CAP));

    let kept = keep("outputs-whole", "toolu_1", &output);
    let file = path("outputs-whole", &whole_name("toolu_1"));

    assert!(kept.ends_with("test result: FAILED") && kept.len() < output.len());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), output);
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn a_short_output_needs_no_file_and_a_call_id_never_leaves_the_folder() {
    assert_eq!(keep("outputs-short", "toolu_2", "ok"), "ok");
    assert!(!path("outputs-short", &whole_name("toolu_2")).exists());

    let odd = path("outputs-short", "../../thread.json");

    assert!(odd.parent().unwrap().ends_with("outputs-short/outputs"), "{odd:?}");
}

#[test]
fn known_tokens_are_masked_and_plain_words_stay() {
    let token = format!("ghp_{}", "a1".repeat(18));
    let masked = mask(&format!("TOKEN={token} npm_config_user_agent=pnpm sk-learn"));

    assert_eq!(masked, "TOKEN=ghp_… npm_config_user_agent=pnpm sk-learn");
}

#[test]
fn over_the_limit_the_oldest_whole_output_goes_first_and_patches_stay() {
    let old = std::time::SystemTime::UNIX_EPOCH;

    for (name, at) in [("a.txt", 1), ("b.txt", 2), ("c.patch", 0)] {
        write("outputs-prune", name, &[b'x'; 10]).unwrap();

        let file = std::fs::File::open(path("outputs-prune", name)).unwrap();

        file.set_modified(old + std::time::Duration::from_secs(at)).unwrap();
    }

    prune(&super::dir("outputs-prune"), 10);

    let left = |name: &str| path("outputs-prune", name).exists();

    assert!(!left("a.txt") && left("b.txt") && left("c.patch"));
}

#[test]
fn a_private_key_is_masked_to_its_end() {
    let key = |body: &str| format!("a\n-----BEGIN RSA PRIVATE KEY-----\n{body}");
    let whole = key("Proc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,00\n\nMIIabc+/=\n-----END RSA PRIVATE KEY-----\nb");
    let cut = key("DEK-Info: AES-128-CBC,00\nMIIabc");

    assert_eq!(mask(&whole), "a\n-----BEGIN RSA PRIVATE KEY-----…\nb");
    assert_eq!(mask(&cut), "a\n-----BEGIN RSA PRIVATE KEY-----…");
}
