---
label: pull requests
order: 6
caption: 1 pull request beside the chat, then all of them on the start screen. A reply, then the merge.
gh: 7c2e91
font: 22
poster: list
still: merge=list
---

# seed 7c2e91 · Stop the 410 retry storm
agents EVA, HAL · branch fix/stop-the-410-retry-storm · age 7200 · span 3000 · state done

## owner · use task
## EVA · use analysis
## owner · use followup
## EVA · use fix

# keys

```keys
wait 'Stop the 410'
sleep 1
key alt+3
wait 'ready to merge'
sleep 1.5
key down 3 0.4
key right
sleep 1.5
shot thread
click ' home '
sleep 1
key alt+3
wait 'pull requests'
sleep 1.5
click 'acme   all' 7
sleep 1
click 'involves   all' 11
sleep 1.5
click 'fix\(webhook\)'
sleep 1.5
shot list
key down 6 0.3
key enter
sleep 0.8
type "Only the new ones. The backfill for the queued ones comes in #213."
sleep 0.8
shot typed
key ctrl+enter
sleep 2.5
shot posted
key up 3 0.4
# the merge box: the status first, then the merge
key right
key enter
sleep 1.2
shot enter1
key enter
sleep 10
shot merged
```
