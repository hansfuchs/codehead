---
caption: 0 video. 2 stills of the docs' quick start, the new-thread form: the task and its agent, the where list
font: 24
screen: 1280x800
video: off
still: qs-task=task; qs-where=where 0,102,1280,290
---

# live

## EVA
### say
Standing by.

# keys

```keys
wait 'free text for the agents'
sleep 1
type "Find a small bug in this repo and fix it.\n"
type "Add a test that fails without the fix."
sleep 0.5
# the space row: work
key down 2 0.2
key right
sleep 0.3
# the agent cards: EVA
key down 2 0.2
key right
key space
sleep 0.6
shot task
click 'current branch'
sleep 0.8
shot where
```
