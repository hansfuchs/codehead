---
label: the loop
order: 1
font: 19
caption: 1 comment on a line, EVA changes it, codehead runs the tests: red. The ship gate holds, the red check goes back to EVA, the red mark on the file clears.
ctx: EVA=64000
sandbox: off
poster: gate
still: review=green 0,0,1139,956; docs-review=green 0,0,1139,956; docs-gate=gate
---

# seed 7c2e91 · Stop the 410 retry storm
agents EVA · branch fix/stop-the-410-retry-storm · age 1800 · span 300

## owner · use task
## EVA · use analysis
## owner · use followup
## EVA · use fix

# live

## EVA · name line-fix · when 0009 · cost 0.21 · delay 0.8

### think
A free-text reason can't be queried. An enum type in the migration.

### edit migrations/0009_endpoint_disabled.sql · real
```old
alter table webhook_endpoints add column disabled_reason text;
```
```new
create type endpoint_disabled_reason as enum ('gone', 'manual');
alter table webhook_endpoints add column disabled_reason endpoint_disabled_reason;
```

### say
Done: `disabled_reason` is an enum now (`gone`, `manual`).

## EVA · name red-fix · when green · cost 0.34 · delay 0.8

### think
codehead's test run is red: the sender still binds a string to the enum column. A Rust enum for it, 1 test.

### edit src/webhook/sender.rs · real
```old
        .bind("gone")
```
```new
        .bind(DisableReason::Gone)
```

### edit tests/webhook_retry.rs · real
```old
// 5 tests: 410, 5xx + 429, timeouts, other 4xx, the 30 min cap
```
```new
// 5 tests: 410, 5xx + 429, timeouts, other 4xx, the 30 min cap
// + the reason is an enum: `gone` round-trips through the column
```

### say
Fixed the cause: the sender binds `DisableReason::Gone`, 1 new test for the round trip.

# keys

```keys
wait 'Want it\?'
sleep 1.2
# the changes tab: the changes left, the chat right
key alt+3
sleep 1
# the branch's commits: the panel's "all changes" row (the default view: uncommitted only)
click 'all changes'
sleep 1.5
shot review
# the keys to the review: a click on the migration's box head
click 'migrations/0009_endpoint_disabled\.sql'
sleep 0.8
type "n"
sleep 0.6
key down 3 0.25
sleep 0.4
key space 2 0.35
sleep 0.5
type "c"
sleep 0.8
type "an enum, not free text: we will filter on it"
sleep 0.5
shot comment
key ctrl+enter
sleep 0.8
key ctrl+enter
wait 'is an enum now' 60
# codehead runs the repo's checks on the new tree (0 row for them in the view: the gate names the red one)
sleep 8
shot red
# ship: the gate holds (red tests, unread files)
click 'UNPUSHED'
sleep 0.5
key ctrl+.
sleep 1.2
shot menu
type "p"
sleep 0.8
key enter
sleep 3
shot gate
key esc
sleep 0.6
# the cursor back on the 1st file: `shot green` is the site's review image
click '0009_endpoint_disab'
sleep 0.6
click 'message the thread'
sleep 0.4
type "make it green"
sleep 0.5
key ctrl+enter
wait 'Fixed the cause' 60
# the red check's mark on the file, until the checks pass on the new tree
wait 'sender\.rs ✗1' 60
wait 'sender\.rs ✗1' 60 gone
sleep 2.5
shot green
key esc
sleep 0.5
click '☐ migrations/0009_endpoint_disabled\.sql'
sleep 0.8
type "v"
sleep 2.5
shot end
```
