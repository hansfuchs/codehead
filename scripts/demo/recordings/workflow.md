---
label: the workflow
order: 1
font: 22
caption: 1 task from start to finish: a new worktree, the plan, EVA's fix, your comment on a line, codehead's green checks, the commit and the push.
ctx: EVA=18000
start: start
poster: start
---

# live

## EVA · name overflow-plan · cost 0.11 · delay 0.8

### grep `pow\(` · in src/webhook
```
src/webhook/retry.rs:8:    Verdict::Retry(b.base_ms * (b.factor as u64).pow(attempt))
```

### read src/webhook/retry.rs
```rust
/// Exponential backoff: 1 s, 4 s, 16 s, ... per attempt.
pub struct Backoff { pub base_ms: u64, pub factor: u32 }

pub enum Verdict { Retry(u64), GiveUp }

pub fn verdict(status: u16, attempt: u32, b: &Backoff) -> Verdict {
    // every non-2xx status retries
    Verdict::Retry(b.base_ms * (b.factor as u64).pow(attempt))
}
```

### say
Cause: `4^32` is larger than a `u64`. From attempt 32 the delay wraps to 0, so a dead endpoint gets retried without a pause.

1. a test for attempt 40, red today
2. saturating math and a 30 min cap in `retry.rs`

Go ahead?

## EVA · name overflow-fix · when [Gg]o ahead · cost 0.24 · delay 0.8

### write tests/webhook_backoff.rs · real
```
use acme::webhook::retry::{verdict, Backoff, Verdict};

#[test]
fn attempt_40_waits_30_min() {
    let backoff = Backoff { base_ms: 1_000, factor: 4 };

    assert!(matches!(verdict(503, 40, &backoff), Verdict::Retry(1_800_000)));
}
```

### bash Run the new test · 1.6s · fails
```sh
cargo test --test webhook_backoff 2>&1 | tail -4
```
```
running 1 test
test attempt_40_waits_30_min ... FAILED

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### edit src/webhook/retry.rs · real
```old
    Verdict::Retry(b.base_ms * (b.factor as u64).pow(attempt))
```
```new
    let delay = (b.factor as u64).saturating_pow(attempt).saturating_mul(b.base_ms);

    Verdict::Retry(delay.min(1_800_000))
```

### bash Run all tests · 2.2s
```sh
cargo test 2>&1 | grep '^test result'
```
```
test result: ok. 41 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.41s
```

### say
Fixed: the delay stops at 30 min and never wraps. The new test was red before the fix, now all 41 pass.

## EVA · name overflow-name · when const · cost 0.08 · delay 0.8

### edit src/webhook/retry.rs · real
```old
/// Exponential backoff: 1 s, 4 s, 16 s, ... per attempt.
```
```new
/// The longest wait between 2 attempts: 30 min.
pub const MAX_DELAY_MS: u64 = 30 * 60 * 1000;

/// Exponential backoff: 1 s, 4 s, 16 s, ... per attempt.
```

### edit src/webhook/retry.rs · real
```old
    Verdict::Retry(delay.min(1_800_000))
```
```new
    Verdict::Retry(delay.min(MAX_DELAY_MS))
```

### say
Done: the cap is `MAX_DELAY_MS` now.

# keys

```keys
wait 'free text for the agents'
sleep 1
shot start
sleep 0.6
type "Webhook retries overflow from attempt 32 on.\n"
type "Plan the fix first, then add a test that fails without it."
sleep 0.6
# the space row: work
key down 2 0.2
key right
sleep 0.5
# the branch row: a new worktree
key down
sleep 0.4
key enter
sleep 0.8
key up 2 0.35
sleep 0.5
shot where
key enter
sleep 0.6
click 'EVA'
sleep 0.8
shot ready
key ctrl+enter
wait 'Go ahead\?' 40
wait '40 passed, by codehead'
sleep 0.8
shot plan
type "go ahead"
sleep 0.3
key ctrl+enter
wait 'all 41 pass' 60
sleep 6
shot fixed
key alt+2
sleep 1.5
shot changes
type "n"
sleep 0.6
key down 8 0.15
sleep 0.5
shot line
type "c"
sleep 0.8
type "make the 30 min a named const"
sleep 0.5
shot comment
key ctrl+enter
sleep 0.8
key ctrl+enter
wait 'const MAX_DELAY_MS' 60
sleep 6
shot green
key shift+tab
sleep 0.4
key ctrl+.
sleep 1.2
shot menu
type "w"
wait 'ctrl\+enter commits' 40
sleep 2
shot commit
key ctrl+enter
sleep 2.5
shot committed
# the ship gate: every hunk of the branch read, the checks green
type "v"
sleep 0.7
type "v"
sleep 1
shot read
key shift+tab
sleep 0.4
key ctrl+.
sleep 1.2
type "p"
sleep 2
shot push
key enter
sleep 3
shot pushed
```
