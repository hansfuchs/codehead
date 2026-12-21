---
description: lowest-complexity plan, performance and security notes
done: plan written: option, files, order, tests, performance, security
---
Read the task and the code it touches. List the gaps, conflicts with existing features and edge cases first. Pick the option with the lowest complexity that does the whole task: the fewest new types, files and moving parts. Then the plan: the files to change, the changes in order, the tests that prove it. Performance: hot paths, allocations, I/O, the UI budget. Security: untrusted input, paths, secrets, commands. 0 question to the owner: decide, write why in 1 line.
