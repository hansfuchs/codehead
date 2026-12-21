---
caption: The setup wizard's crew step: a loop of its avatars for the install section, its 1st frame for the quick start
font: 22
screen: 962x760
video: card
start: crew
hide: ▏
bounce: 0,0,962,638
still: setup-crew=crew 0,0,962,638
cmd: /bin/sh -c 'cd ~/bin && for tool in bwrap socat wl-copy gh hx yazi portless gitleaks osv-scanner hyperfine rtk; do ln -s /bin/true $tool; done; cd && exec codehead setup'
---

# keys

A new agent gets a random name: the keys type both, the site's alt texts name them.
The stubs in `cmd` stand for every tool setup looks for: 0 tools page, 0 real install.
The avatars are random: record again until 2 clear shapes move.

```keys
wait 'home repo'
# skip: 0 home repo
key down 3
key enter
sleep 1
key enter
wait 'your crew'
key ctrl+u
type "NOVA"
key down
key ctrl+u
type "VOLT"
key up
# the avatars settle
sleep 4
shot crew
sleep 10
```
