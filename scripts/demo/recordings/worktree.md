---
font: 24
editor: hx
video: off
still: worktree-list=list; worktree-edit=edit; worktree-run=run
---

# seed d41b07 · Partition webhook_attempts
agents DMON · branch main · age 5400 · span 60

## owner · use partition-task
## DMON · use partition-scan

# seed e0a4c8 · Payout schedules: weekly and monthly
agents EVA, ENOCH · branch feat/payout-schedules · worktree /home/dev/.local/share/codehead/worktrees/acme/feat/payout-schedules · age 86400 · span 7200

## owner
Add weekly and monthly payout schedules, cutoff in the merchant's time zone.

## EVA · cost 2.31

### say
Weekly and monthly schedules work; the cutoff is 00:00 in the merchant's time zone.

# seed b9f310 · Refund rounding off by 1 cent
agents ENOCH · branch fix/refund-rounding · state done · age 172800 · span 1800

## owner
Refunds of split payments are off by 1 cent. Find out why.

## ENOCH · cost 0

### say
Fixed: refunds now round half to even per line item, not on the total. 12 merchant invoices re-checked, 0 diffs.

# keys

```keys
wait 'message the thread'
# the avatar's entrance is over
sleep 4
key alt+t
wait 'Payout schedules'
key down
sleep 1
shot list
key enter
wait 'Weekly and monthly schedules work'
key alt+2
wait 'schedule.rs'
sleep 2
shot diff
type "e"
wait 'NOR'
sleep 4
shot edit
key ctrl+t
sleep 1.5
type "cargo test\n"
wait 'test result'
sleep 1.5
shot run
```
