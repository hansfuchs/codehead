---
description: the owner reads every file, the ledger gates ship
gate: true
done: the ledger is green and every file is read, or the owner logged an override
---
Write a short summary for the owner: what changed, why, what the checks show (the ledger row of the changes view). Then call `sequence` op step and wait: the owner reads the changes; ship stays blocked on a red ledger and on unread files.
