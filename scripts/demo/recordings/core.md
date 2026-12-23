---
label: the core
sandbox: off
order: 7
font: 24
poster: working
loop: working 3
caption: The owner quits codehead while EVA works: the thread host finishes the turn, and codehead ctl reads its state from the shell.
ctx: EVA=64000
cmd: env PS1='$ ' sh
---

# seed 7c2e91 · Stop the 410 retry storm
agents EVA · branch fix/stop-the-410-retry-storm · age 1800 · span 300

## owner · use task
## EVA · use analysis

# live

## EVA · use fix · when Go ahead

# keys

`cmd`: the recording starts in a shell, so the screen keeps going after codehead quits.

```keys
sleep 0.8
type "codehead --view 7c2e91\n"
wait 'Go ahead\?'
sleep 1.5
type "Go ahead."
sleep 0.4
key ctrl+enter
wait 'working' 30
sleep 3
# the site's core section loops the 3 s from here: cargo test runs, the screen holds still but for the spinners
shot working
sleep 3
# ctrl+c twice: quit. The host is its own session: the turn goes on
key ctrl+c 2 0.2
sleep 1
type "clear\n"
sleep 0.6
type "codehead ctl 7c2e91 '{\"op\":\"ping\"}'\n"
sleep 3
shot ping
type "codehead --view 7c2e91\n"
wait 'Want it\?' 150
sleep 2.5
shot back
```
