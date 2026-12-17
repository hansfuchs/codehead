---
title: Monorepos
description: Checks, local files and benchmarks in a repository with many packages.
---

A thread gets a worktree of the whole repository, so an agent can change 2 packages in 1 diff. 3 things
need a decision: which checks run, how a worktree gets its dependencies, and which benchmark
belongs to which package.

## Checks

codehead has 1 command per kind (`test`, `lint`, `types`, `format`) and runs it at the root of the
worktree, after each turn that changed files. In a big repository, use a command that only runs what
changed:

```toml
# .codehead/checks.toml
[checks]
test = "pnpm turbo run test --affected"
lint = "pnpm turbo run lint --affected"
```

Nx, Bazel and others have a command like it. With 0 such tool, name the packages that matter.

## Setup

- **`.env` files**: without a `.worktreeinclude`, codehead copies each ignored `.env*` file, in the
  packages too. With the file, list each path: `apps/web/.env.local`.
- **Dependencies**: install in `.codehead/setup`. A package manager with a shared store (pnpm, bun)
  makes a 2nd worktree cheap.
- **Dev servers**: 2 apps in 1 worktree each get a URL, with `portless run <command>`.

## Benchmarks

`paths` ties a [benchmark](/docs/dx/review/#benchmarks) to a package. It runs only when a change touches
those files. An agent that wants a new benchmark asks you first.

## Keep a thread small

- **Name the package in the task**: "Only `packages/api`. Other packages: read, 0 changes."
- **Instructions per package**: a harness that reads nested `CLAUDE.md` or `AGENTS.md` files does so
  here too.
- **A change across many packages**: 1 thread per slice, see
  [fan out a refactor](/docs/recipes/fan-out/).

## See also

[The evidence ledger](/docs/dx/review/#the-evidence-ledger) ·
[Worktrees](/docs/concepts/threads/#worktrees) · [Configuration](/docs/reference/configuration/)
