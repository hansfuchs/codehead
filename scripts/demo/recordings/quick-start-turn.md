---
caption: 0 video. 1 still of the docs' quick start: the 1st turn done, the repo's checks green
font: 24
screen: 1280x800
video: off
sandbox: off
ctx: EVA=21000
still: qs-thread=turn
---

# seed 5d20c8 · Find a small bug in this repo and fix it.
agents EVA · age 60 · span 1

# live

## EVA · cost 0.42 · delay 0.6

### read src/webhook/retry.rs
```rust
    Verdict::Retry(b.base_ms * (b.factor as u64).pow(attempt))
```

### write tests/webhook_backoff.rs · real
```
use acme::webhook::retry::{verdict, Backoff, Verdict};

#[test]
fn a_late_attempt_keeps_the_longest_delay() {
    let backoff = Backoff { base_ms: 1_000, factor: 4 };

    assert!(matches!(verdict(503, 40, &backoff), Verdict::Retry(u64::MAX)));
}
```

### bash Run the new test: it fails · 900ms · fails
```sh
cargo test a_late_attempt
```
```
thread panicked at src/webhook/retry.rs:8: attempt to multiply with overflow
test result: FAILED. 0 passed; 1 failed
```

### edit src/webhook/retry.rs · real
```old
    Verdict::Retry(b.base_ms * (b.factor as u64).pow(attempt))
```
```new
    Verdict::Retry(b.base_ms.saturating_mul((b.factor as u64).saturating_pow(attempt)))
```

### bash Run all tests · 900ms
```sh
cargo test
```
```
test result: ok. 41 passed; 0 failed
```

### say
Found and fixed: from attempt 28 on, the retry delay in `src/webhook/retry.rs` overflowed `u64`. It now stops at the largest value.

The new test `a_late_attempt_keeps_the_longest_delay` fails without the fix. All 41 tests pass.

# keys

```keys
wait 'message the thread'
# the bug is on main only
type "! git switch main"
key enter
sleep 2
type "Find a small bug in this repo and fix it.\n"
type "Add a test that fails without the fix."
key ctrl+enter
wait 'stops at the largest' 60
sleep 10
shot turn
```
