---
caption: the chat card "questions" on the site: DMON thinks, asks, the owner picks, DMON goes on.
sandbox: off
font: 28
screen: 840x1038
video: card
prompt: 2
ctx: DMON=31000
---

# seed d41b07 · Partition webhook_attempts
agents DMON · branch main · age 900 · span 60

## owner · use partition-task
## DMON · use partition-scan

# live

## DMON · cost 0.12

### think
Reads filter by delivery_id within the last 72 h; retention is 90 days. The key decides how retention works: the owner picks it.

### question
#### Which partition key for webhook_attempts? · Key
- created_at, monthly (Recommended)
- created_at, weekly
- delivery_id, hash ×16

### think
Monthly range partitions on created_at, then. Next: the new table, a dual-write trigger, the backfill in 50k batches.

### read migrations/0007_webhook_attempts.sql
```
create table webhook_attempts (id uuid primary key, delivery_id uuid not null, status int, created_at timestamptz not null default now());
```

### think
The trigger copies each insert into webhook_attempts_p; 1 partition per month from 2026-06 to 2027-01.

# keys

```keys
wait '1 read-only query'
sleep 1.5
type "Go on. Ask me what you need."
sleep 0.5
key ctrl+enter
wait '4. Other: type' 40
sleep 2.5
key down
sleep 0.8
key down
sleep 0.8
key up
sleep 0.6
key up
sleep 1
key enter
# DMON goes on: the clip ends while DMON works, then loops
wait '2 thoughts' 40
sleep 2.5
```
