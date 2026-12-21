//! Sequences of the tests: the 2 sequences the built-ins had before the default pipeline (a 3-step
//! chore, a 9-step new feature with a gate and a loop), as user files of the test data dir.

const CHORE: &str = r#"name = "chore"
description = "small task: do, verify, report"

[[step]]
use = "implement"

[[step]]
use = "verify"

[[step]]
use = "report"
"#;

const NEW_FEATURE: &str = r#"name = "new feature"
description = "scrutinize, plan, gate, build, review, report"

[[step]]
use = "scrutinize-task"

[[step]]
use = "open-questions"

[[step]]
id = "plan"
use = "plan"

[[step]]
use = "owner-gate"
label = "plan approval"
gate = { changes = "plan" }

[[step]]
use = "implement"

[[step]]
use = "verify"

[[step]]
id = "review"
use = "peer-review"

[[step]]
use = "address-review"
loop = { to = "review", until = "the reviewer reports 0 findings of severity medium or higher", max = 3 }

[[step]]
use = "report"
"#;

/// `chore` and `new-feature` into the user layer (the test data dir); again each call: a test
/// may have cleared the dir.
pub(crate) fn install() {
    let dir = super::user_dir(super::SEQUENCES);

    let _ = std::fs::create_dir_all(&dir);

    for (name, text) in [("chore", CHORE), ("new-feature", NEW_FEATURE)] {
        let file = dir.join(format!("{name}.toml"));

        if std::fs::read_to_string(&file).ok().as_deref() != Some(text) {
            let _ = crate::engine::write_atomic(&file, text.as_bytes());
        }
    }
}
