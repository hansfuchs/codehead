---
font: 19
editor: hx
sandbox: off
caption: e on a line of the diff opens it in Helix, next to the chat. The owner edits it, and EVA gets the edit with the next message.
ctx: EVA=64000
poster: edit
start: changes
---

# seed 7c2e91 · Stop the 410 retry storm
agents EVA · branch fix/stop-the-410-retry-storm · age 1800 · span 300

## owner · use task
## EVA · use analysis
## owner · use followup
## EVA · use fix

# live

## EVA · name cap-test · when boundary · cost 0.18 · delay 0.8

### think
The owner set the cap to 15 min by hand. The boundary test has to follow it.

### read src/webhook/retry.rs
```rust
pub const MAX_WAIT_MS: u64 = 15 * 60 * 1000;
```

### edit tests/webhook_retry.rs · real
```old
// 5 tests: 410, 5xx + 429, timeouts, other 4xx, the 30 min cap
```
```new
// 5 tests: 410, 5xx + 429, timeouts, other 4xx, the 15 min cap
```

### say
I saw your edit: `MAX_WAIT_MS` is 15 min now. The boundary test uses the new cap.

# keys

```keys
wait 'Want it\?'
sleep 1.2
# before the video: the changes tab with the branch's commits
key alt+2
sleep 1
click 'all changes'
sleep 1.5
shot changes
sleep 1
click 'pub const MAX_WAIT_MS'
sleep 1.2
shot diff
type "e"
wait 'NOR'
sleep 1.8
shot open
type "f3;"
sleep 0.5
type "r1"
sleep 0.4
type "lr5"
sleep 0.8
type ":w\n"
sleep 1.2
shot edit
key alt+m
sleep 0.6
type "c"
sleep 0.6
type "15 min is enough. Move the boundary test too"
sleep 0.5
key ctrl+enter
wait 'I saw your edit' 30
sleep 3
shot answer
```
