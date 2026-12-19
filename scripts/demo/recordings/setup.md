---
caption: 0 video. 1 still of the setup wizard's crew step, for the install section and the quick start
font: 22
screen: 962x760
video: off
still: setup-crew=crew 0,0,962,638
cmd: /bin/sh -c 'cd ~/bin && for tool in bwrap socat wl-copy gh hx yazi portless gitleaks osv-scanner hyperfine rtk; do ln -s /bin/true $tool; done; cd && exec codehead setup'
---

# keys

A new agent gets a random name: the keys type both, the site's alt texts name them.
The stubs in `cmd` stand for every tool setup looks for: 0 tools page, 0 real install.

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
```
