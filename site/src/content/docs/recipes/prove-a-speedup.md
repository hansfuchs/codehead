---
title: Prove a speedup with numbers
description: A benchmark in the repository decides if the change is faster.
---

> **Use when** the goal is speed, memory or size.

**You need:** 1 agent and [hyperfine](https://github.com/sharkdp/hyperfine) (`codehead tools
install`), 1.19 or newer for `memory`.

## Steps

1. Start a thread with the prompt below. `#perf` has the agent measure before it changes code.
2. The agent proposes a benchmark. Read its command: does it measure what your users wait for?
3. It commits `.codehead/bench.toml` as the 1st commit, so the same benchmark also measures the base.
4. codehead builds the base and the branch apart from your worktree and runs them in swapped order, so a
   busy machine hits both sides.
5. Press `B` in the changes view (`F3`) to measure again at any time.
6. Ship. The table goes into the pull request. A regression holds the ship gate.

## The prompt

```text
Parsing a 40 MB file takes 9 s. Get it under 5 s.
Propose a benchmark for it first and wait for my yes.
#perf
```

## Proof

The verdict is a measurement, with its spread:

```text
 bench ✓ parse_large −41.2 % ±0.8
```

- **Faster** counts only outside the spread of both sides.
- **A regression** is slower by more than `threshold` (default: 3 %) and outside the spread.
- **The tests** are green in the same ledger row.

## Variations

- **Memory or size**: `metric = "memory"` or `metric = "size"` in the benchmark.
- **Guard it from now on**: `paths` in the benchmark names the files; a later change to them measures
  again before it ships.
- **2 ideas**: [race 2 agents](/docs/recipes/race/) and let the benchmark pick.

## See also

[Benchmarks](/docs/dx/review/#benchmarks) · [Ship gate](/docs/dx/review/#ship-gate) ·
[Shortcuts](/docs/dx/shortcuts/)
