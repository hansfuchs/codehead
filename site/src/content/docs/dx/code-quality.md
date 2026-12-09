---
title: Code quality
description: The code rules in each agent's prompt, and the blank-line check on the lines an agent added.
---

codehead holds agents to 2 rules on top of your own checks: the smallest complete change, and
code with air between its steps. The 1st lives in the system prompt, the 2nd is a check on the
lines each turn added.

## Lean code

Every agent's system prompt carries code rules: read the code first, take the smallest change
that does the whole task, reuse what the repo has, leave a test for new logic, name what it
skipped. The rules are inspired by the [ponytail](https://github.com/dietrichgebert/ponytail)
plugin. Setting `lean_code`, for new sessions:

| Value | Rules |
| --- | --- |
| `off` | 0 code rules in the prompt |
| `lite` | builds what was asked, names the smaller option |
| `full` | the smallest complete change (default) |
| `ultra` | also pushes back on parts of the request |

## Density

Short is not dense. When an agent's turn ends, codehead reads the lines that turn added and
checks the blank lines between the steps of each function:

1. after a multi-line block (`if`, loop, `match`, `try`, closure body)
2. before a multi-line block
3. after a group of declarations
4. above a comment that opens a group
5. before the result of a body with more than 5 statements

A guard stays directly under the line that sets its variable: an `if` whose body only exits
(`return`, `continue`, `break`, `throw`), on 1 line or more. The blank line goes after the guard.

```ts
const rows = list.querySelectorAll('a');
if (!rows.length) return;

at = (index + rows.length) % rows.length;
```

Setting `density`:

| Value | Effect |
| --- | --- |
| `fix` | codehead inserts the missing blank lines and removes the one above a guard, after the turn (default) |
| `note` | the agent gets the places with its next message |
| `off` | 0 check |

- Only the agent's lines count: old code stays as you left it.
- 0 parser per language: the check reads indentation and brackets. TypeScript, JavaScript, Rust,
  Go, Java, C, C++, Kotlin, Scala, Swift, C#, Dart, Python, Ruby and shell.
- Skipped: generated files (`@generated`, `DO NOT EDIT`), minified files, data, Markdown.
- A repo with its own padding linter keeps its language: ESLint
  `padding-line-between-statements`, golangci-lint `wsl`, a `tests/tidy`.

Code from before the agents: `codehead density` fixes whole files, `--check` only lists them (exit
1 on a find). See the [CLI](/docs/reference/cli/).

## Edits of others

An agent works in a worktree that you and other agents edit too. Setting `edits`: what the agent
gets told, before its next turn, of the edits it did not make: `off`, `files` (files and line
ranges) or `diff` (also the diff, max. 150 lines).

## Checks

Tests, linters, type checks and benchmarks run on each turn's result, and red ones go back to the
agents: see [the evidence ledger](/docs/dx/review/#the-evidence-ledger).
