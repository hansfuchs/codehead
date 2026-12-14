use super::*;

#[test]
fn public_blob_is_the_second_word_of_a_public_key_file() {
    let file = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIKey work@laptop\n";

    let blob = public_blob(file);
    let empty = public_blob("");

    assert_eq!(blob.as_deref(), Some("AAAAC3NzaC1lZDI1NTE5AAAAIKey"));
    assert_eq!(empty, None);
}
