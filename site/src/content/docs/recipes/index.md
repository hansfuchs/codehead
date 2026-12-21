---
title: Recipes
description: 12 tasks from start to proof, each with a prompt to copy.
---

A recipe joins several features to get 1 result. Each has the steps, a prompt to copy, and what to
check on your screen at the end.

| Recipe | Use when | You need |
| --- | --- | --- |
| [Fix a bug with a test that proves it](/docs/recipes/fix-a-bug/) | you have a bug report or a stack trace | 1 agent |
| [Take an issue to a merged pull request](/docs/recipes/issue-to-merge/) | the work is in GitHub Issues, GitLab or Linear | 1 agent, a tracker, `gh` |
| [Get a second opinion before you merge](/docs/recipes/second-opinion/) | you would not merge on 1 model's word | 2 agents |
| [Clear PR feedback from the terminal](/docs/recipes/pr-feedback/) | a pull request has comments or red checks | 1 agent, `gh` |
| [Race 2 agents on 1 task](/docs/recipes/race/) | you do not know which approach fits | 2 agents |
| [Fan out a refactor into small pull requests](/docs/recipes/fan-out/) | a change is too big for 1 review | 1 agent, `gh` |
| [Audit a repo you inherited](/docs/recipes/audit/) | you take over code you did not write | 1 agent |
| [Prove a speedup with numbers](/docs/recipes/prove-a-speedup/) | the goal is speed, memory or size | 1 agent, hyperfine |
| [Cut the cost of a long thread](/docs/recipes/cut-cost/) | a phase of a long thread is done | 1 running thread |
| [Keep working when a plan limit hits](/docs/recipes/plan-limit/) | a subscription hits its limit | 2 agents |
| [Share sequences and checks with your team](/docs/recipes/share-with-team/) | several people run agents on 1 repository | a sequence |
| [Script a thread from the shell](/docs/recipes/script-a-thread/) | a script knows that an agent has work | 1 existing thread |

New here? Do the [quick start](/docs/quick-start/) first, then the 1st recipe.

The agents follow the prompt, but you decide from what codehead measured: the
[evidence ledger](/docs/dx/review/#the-evidence-ledger), the diff and the state of the pull request.
