---
font: 19
editor: hx
caption: The owner writes the rule in Helix and hands the tests to EVA. They keep typing and run the tests in a terminal while EVA works, then watch its edits live in their own editor.
ctx: EVA=21000
poster: watch
start: editor
---

# seed d41b07 · Partition webhook_attempts
agents DMON · branch main · state done · age 5400 · span 60

## owner · use partition-task
## DMON · use partition-scan

# live

## EVA · cost 0.21 · delay 1.5

### read src/idempotency.rs
```rust
pub fn replay(first: &Request, again: &Request) -> Reply {
```

### sleep 14

### write tests/idempotency.rs · real · 900ms
```rust
//! What a merchant gets when a request comes twice with 1 key.

use acme::idempotency::{Reply, Request, replay};

fn request(id: u64, body: &str) -> Request {
    Request { id, body: body.into() }
}
```

### sleep 1.8

### edit tests/idempotency.rs · real · 900ms
```old
    Request { id, body: body.into() }
}
```
```new
    Request { id, body: body.into() }
}

#[test]
fn the_same_request_gets_the_first_answer() {
    let first = request(1, r#"{"amount": 500}"#);

    assert_eq!(replay(&first, &request(2, &first.body)), Reply::Same(1));
}
```

### sleep 2

### edit tests/idempotency.rs · real · 900ms
```old
    assert_eq!(replay(&first, &request(2, &first.body)), Reply::Same(1));
}
```
```new
    assert_eq!(replay(&first, &request(2, &first.body)), Reply::Same(1));
}

#[test]
fn another_amount_with_the_same_key_is_a_conflict() {
    let first = request(1, r#"{"amount": 500}"#);
    let again = request(2, r#"{"amount": 900}"#);

    assert_eq!(replay(&first, &again), Reply::Conflict);
}
```

### sleep 1.5

### say
2 tests in `tests/idempotency.rs`: the same request gets the first answer, another amount is a conflict.

# keys

```keys
# before the video: the start screen's code tab on the file
wait 'message the thread'
key esc 2 0.12
sleep 1
key alt+1
wait 'NOR'
sleep 4
# Helix starts in its file picker
type "idempot"
wait 'src/idempotency.rs'
sleep 1
key enter
wait 'body: String'
sleep 4
# the agent and the space once, the picks stay
key alt+m
sleep 0.5
type "c"
wait 'New thread'
sleep 2
key tab
key enter
sleep 1
type "eva"
sleep 1
key space
sleep 1
shot agents
key esc 2 0.5
sleep 1
key tab
key right
sleep 1
shot space
key esc
sleep 3
shot editor
sleep 1
type "geo"
key enter
type "pub fn replay(first: &Request, again: &Request) -> Reply {\n"
type "if again.body != first.body {\nreturn Reply::Conflict;"
key down
key enter
type "Reply::Same(first.id)"
key esc
sleep 0.4
type ":w\n"
sleep 0.8
shot wrote
# the fn, then the form
type "mam"
sleep 0.8
shot selected
key alt+m
sleep 0.8
type "c"
wait 'New thread'
sleep 1
type "Write the tests for this"
sleep 0.8
shot form
key ctrl+enter
sleep 2.5
shot started
type ";mmO"
type "/// A key counts once: the first answer stays the answer."
key esc
sleep 0.3
type ":w\n"
shot typed
sleep 0.5
# the form is closed: the terminal takes its place
key ctrl+t
sleep 1.2
type "cargo test\n"
wait 'test result'
sleep 1.8
shot ran
key ctrl+t
sleep 0.6
key alt+w
wait 'the_same_request' 30
sleep 1.2
shot watch
wait 'is done' 30
sleep 2
shot done
key enter
sleep 2
shot opened
```
