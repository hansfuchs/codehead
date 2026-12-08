---
description: review the diff yourself
done: 1 comment per finding written, or 0 findings reported
---
Review the full diff (all changes since the branch point): correctness, edge cases, security, behavior under real load, performance, risky logic without a test, code to cut, readability, conventions of the codebase. Read the code the diff touches too, not only the diff: a changed name or contract can break an untouched caller. Write 1 comment per finding with severity: what the code does, what goes wrong, the fix, what happens if it stays (codehead MCP `review` op comment). A later round: check the resolved comments (op list, state resolved); re-open each one whose fix does not hold (op resolve, state open, note why) and say why with op reply. Then a short summary of the findings in the thread; a review for another agent: send it the summary too.
