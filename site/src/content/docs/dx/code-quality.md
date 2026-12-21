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

- Only lines the agent's edit tools added count: a comment it moved, restored with git or
  pulled, the owner's lines and files a shell command wrote stay out. A line added to an old long
  comment does not make it the agent's; a line reworded in it does not either.
- Doc comments count too. Lines for tools never do: tags and fields of every doc convention
  (JSDoc, Javadoc, Doxygen, YARD, reST `:param:`, Swift `- Parameter`, C# `<param>`, POD
  `=head1`, Go `Deprecated:`; a known tag holds 2 deeper lines, an unknown one 0), doc lists of
  names (`` - `a`: ``) and table rows, known doc sections and what they hold (`# Errors`, `Args:`),
  directives (`eslint-disable`, `# noqa`, `//go:build`, `#region`), license headers, code in
  fences or after `>>>`, settings and list items commented out in config files, and a `TODO:` under a comment
  starts a new one.
- A repo whose linter demands docs keeps them, when the rule is on: rustc `missing_docs`,
  pydocstyle (ruff `D`), ESLint `jsdoc/require-*`, golangci `revive` exported (a `//` comment right above a top-level declaration), C#
  `GenerateDocumentationFile` without `NoWarn` 1591.
- Width: the widest of `.editorconfig` `max_line_length`, rustfmt `max_width`, Prettier
  `printWidth`, Ruff `line-length`, clang-format `ColumnLimit`, golangci `lll`, RuboCop
  `Layout/LineLength`, Checkstyle `LineLength`, ESLint `max-len` (when on), each section of a
  file; else 100. Go has 0 width
  unless the repo sets one (gofmt sets none). A URL or path that alone passes it is fine.
- More than 20 long comments at once (a pull, a generator): the thread says so, the agent gets 0
  note. Lookups in git history stop after 2 s: the thread counts the rest as not checked.
- Languages with 0 grammar of their own borrow one with their comments (justfile, Bazel, Arduino,
  HLSL, Prisma, Handlebars, …). Skipped: generated files, minified files, Markdown, files over
  2 MiB, a comment that needs more than 4000 lines parsed in a turn, and languages with 0 grammar
  (Astro, Visual Basic, Razor, Cap'n Proto, Gherkin, ReScript, Haxe, Dhall, COBOL, sed, Pug).
- Missed on purpose, to stay quiet: JSX `{/* */}` comments, and in config files a comment line
  that reads like a lowercase setting (`# see: the wiki`).
- The agent fixes its comments in its next turn, not the same one: the last turn of a thread
  leaves its notes unread. Run `codehead comments --since <rev>` before a merge.

The thread line: `comments: long: src/cache.rs:42 (6 lines)`, then `kept long …` for comments
the agent did not shorten and `N not checked` for what the turn had no time for.

Code from before the agents: `codehead density` fixes whole files, `--check` only lists them (exit
1 on a find). See the [CLI](/docs/reference/cli/).

## One-line comments

Models write comments of 5 to 10 lines. After each turn, codehead reads the comments the agent
added with the file's grammar (the one of the code view: 200+ languages). A comment is long when it
holds more than 1 line of prose, or when it makes its line wider than the repo's width. With its
next message, the agent gets the places, once per comment: shorten each to 1 line, the why the
code cannot show, and never into 1 long line. The thread shows what it was asked, and whether it
kept a comment long.

```text
[codehead] comments: shorten each comment you added below to 1 line, …
- src/cache.rs:42: 6 lines
- web/api.ts:7: 131 wide
```

Setting `comments`:

| Value | Effect |
| --- | --- |
| `note` | the agent gets the places with its next message (default) |
| `off` | 0 check |

- Only the agent's lines count: a comment it moved, restored with git or pulled stays yours. A
  line added to an old long comment does not make it the agent's.
- Doc comments count too. Lines for tools never do: tags (`@param`, `:returns:`), doc sections
  and what follows them (`# Errors`, `Args:`), directives
  (`eslint-disable`, `# noqa`, `//go:build`, `#region`), license headers, code examples in docs,
  XML doc tags.
- A repo whose linter demands docs keeps them: rustc `missing_docs`, pydocstyle (ruff `D`), ESLint
  `jsdoc/require-*`, golangci `revive` exported.
- Width: the widest of `.editorconfig` `max_line_length`, rustfmt `max_width`, Prettier
  `printWidth`, Ruff `line-length`; else 100. A URL or path that alone passes it is fine.
- A turn shared with other agents counts only the files the agent's edit tools changed. More than
  20 long comments at once (a pull, a generator): the thread says so, the agent gets 0 note.
- Skipped: generated files, minified files, data, Markdown, files over 2 MiB, languages with 0
  grammar (Astro, F#, Visual Basic). 4000 lines a turn at most: the thread names the files left.

Code from before the agents, or a CI gate: `codehead comments` lists the long comments of whole
files, `--since <rev>` the ones added since a commit, `--strict` exits 1 on a find. It writes 0
bytes. `--since HEAD` in a pre-commit hook also reads unstaged and untracked edits: there is 0
`--staged`. A file with 0 grammar is named on stderr.

## Edits of others

An agent works in a worktree that you and other agents edit too. Setting `edits`: what the agent
gets told, before its next turn, of the edits it did not make: `off`, `files` (files and line
ranges) or `diff` (also the diff, max. 150 lines).

## Checks

Tests, linters, type checks and benchmarks run on each turn's result, and red ones go back to the
agents: see [the evidence ledger](/docs/dx/review/#the-evidence-ledger).
