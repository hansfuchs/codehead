---
description: another agent reviews the diff
done: the reviewer's findings came back (or 0 findings)
---
Get a review of the full diff of this thread (all changes since the branch point) from another agent: `agents` (codehead MCP) shows the agents; pick one whose harness or model differs from yours, a reviewer when there is one. `send` it the request: review correctness, edge cases, security, performance, tests, readability and the conventions of the codebase; 1 comment per finding with severity and the exact text of its line as `quote` (`review` op comment: a quote not at the line drops the comment); a later round: check the resolved comments (`review` op list, state resolved) and re-open each one whose fix does not hold (op resolve, state open, note why) and say why with op reply; then a short summary back to you. Wait for its reply. 0 other agent: say so in the thread and review the diff yourself the same way.
