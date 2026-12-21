---
title: Sequences
description: The steps an agent of a thread takes for a kind of task, with gates and loops.
---

A **sequence** is the order of steps an agent of a thread takes, 1 step at a time. Each step says
what to do and when it is done. A **gate** holds the sequence until you approve. A **loop** goes
back until its condition holds. A **check** is a command codehead runs after the step: codehead
takes done from its exit code.

codehead ships 4 sequences. `◆` marks a step whose check codehead runs itself:

| Sequence | Steps | For |
| --- | --- | --- |
| `default` | plan → implement ◆ | most tasks: the smallest plan, then the change |
| `bug fix` | `#repro-fix` ◆ | a bug: a failing test first, then the root cause |
| `thorough` | plan → scrutinize plan → implement ◆ → `#review` verdict → ◇ review passed? | a change you would not merge on 1 agent's word: review and fix until it passes, max 3 rounds |
| `audit` | audit | a ranked list of findings in the repo, 0 changes |

Pick 1 on the agent's card of the new tab ([on a thread](#on-a-thread)), or write your own.

## Steps

Sequences are built from **steps**. A step is shared: edit it once, and each sequence that uses it
changes. A sequence can also hold a **one-off** step, with text for that sequence only; `s` on the rail
saves a one-off as a shared step. Every step of a sequence runs on the sequence's agent, unless
the step names a [guest](#guest-steps).

```markdown
---
description: another agent reviews the diff
done: the reviewer's findings came back (or 0 findings)
needs: [skill:code-review]
---
Get a review of the full diff of this thread from another agent ...
```

- `gate: true`: the sequence waits for your approval after the step.
- `done`: the exit criteria the agent checks.
- `needs`: `skill:<name>`, `mcp:<server>`, `harness:<name>`. The sequence's agent lacks one: the
  thread shows a warning.
- `check`: what codehead runs when the agent reports the step done: `checks` (every confirmed
  command of `.codehead/checks.toml`), `tests`, `lint`, `types`, `format`, or a command
  (`check = "just check"` works too). Pass: the next step. Fail: the failures go to the agent,
  it fixes and reports again. 3 fails: the sequence waits for you (1 more round, or move on: an
  override, logged).
- the text: `#shortcuts` expand when the step starts.

A step that needs another agent says so in its text: `peer-review` has the agent ask a reviewer
with `send` and wait for the reply.

## Sequences

```toml
name = "new feature"

[[step]]
id = "plan"
use = "plan"

[[step]]
use = "owner-gate"
label = "plan approval"
gate = { changes = "plan" }      # outcomes besides approve: outcome = step id

[[step]]
id = "review"
use = "peer-review"

[[step]]
use = "address-review"
loop = { to = "review", until = "0 findings", max = 3 }

[[step]]
text = "Update CHANGELOG.md"     # a one-off step
```

Per step: `use` (a shared step) or `text` (a one-off), `id`, `label`, `note` (text for this
sequence after the step's text), `done`, `check`, `gate`, `loop`. A loop at its `max` waits for
you: 1 more round, or move on.

## Step kinds

Most steps are an agent's. 4 kinds are not: codehead runs a **check** step (`$`), decides an
**if** step (`◇`), you decide a **gate** step (`■`), and an **action** step (`↑`) is a fixed job
codehead writes the task for. The field says the kind, `kind = "…"` only
makes it explicit. `thorough`, in short:

```toml
name = "thorough"
extends = "default"

[[step]]
use = "scrutinize-plan"
before = "implement"

[[step]]
id = "review"
text = "#review"
output = "verdict"                        # the agent ends the step with pass / fail + findings

[[step]]
label = "review passed?"
when = { review = "pass" }                # every fact holds: the next step (or `yes`)
else = { to = "implement", max = 3 }      # else back, at most 3 rounds; then your call
```

| Field | Kind | What it does |
| --- | --- | --- |
| `run = "checks"` | check | codehead runs a confirmed check (`checks`, `tests`, `lint`, `types`, `format`). Fail: back to the agent step above it, max 3, then your call |
| `when = { id = fact }` | if | the facts of steps above: a check step is `passed` / `failed`, a verdict step `pass` / `fail`. A step you skipped counts as held |
| `yes = "id"` | if | where to go when every fact holds (0: the next step) |
| `else = { to = "id", max = 3 }` | if | where to go when a fact does not hold, at most `max` rounds |
| `ask = "ship it?"` | gate | the sequence waits for you at this step |
| `skip_when = { id = fact }` | gate | every fact holds: the gate passes without you, logged (`■ look before the PR?: skipped · checks passed`). A step you skipped is 0 fact: the gate waits |
| `do = "draft-pr"` | action | the agent opens a draft PR for the thread's branch against the default branch (`pr`: a ready one). Same task as the changes view's PR button |
| `output = "verdict"` | agent | the step ends with `verdict` (pass / fail) and `findings` ([{file, line, blocking, text}]) |
| `agent = "DNA"` | agent | a [guest](#guest-steps) runs the step |

A verdict counts only blocking findings at a `file:line`: a fail with 0 of them is a pass. On an
else, the agent gets the round, not the step text: the facts and the blocking findings to fix.
A round whose blocking findings did not go down ends the loop early. Your call then says why
(`■ your call · review passed?: review fail (2 blocking) · after 3/3 rounds`) and lists the
findings: 1 more round, or move on (an override, logged).

A gate in front of an action is the usual pair: you look only when the checks are red.

A budget caps a run's working time: `budget_minutes = 90` at the top of the sequence (the
builder's head says `· 90 min`). Time the run waits on you does not count. From 80 % on, the run
bar counts it (`· 74/90 min`). Past it, the run stops before its next step, a loop's round
included, and waits on your call (`■ your call · the run took 94 of its 90 min · 4 of 6 steps
done · go on, or stop`): go on sends the step with no limit for the rest of the run; stop ends
it, and the bar says `ship · stopped at 4/6`.

```toml
[[step]]
ask = "look before the PR?"
skip_when = { checks = "passed" }         # green: on to the PR without you

[[step]]
do = "draft-pr"                           # ↑ open a draft PR
```

An action goes out only when the PR can: the thread works on its own branch, has commits ahead of
the default branch and passes the [ship gate](/docs/dx/review/#ship-gate) (a draft skips the unread files). The
log says what it opens before (`↑ open a draft PR · feat-parser → main · 3 commits`) and the PR's
URL after. When it cannot go out, the agent gets nothing and you get the why:

```text
■ your call · ↑ open a draft PR: ship gate: checks failed · 2 unread files · try again, open anyway (override, logged), or skip
■ your call · ↑ open a PR: 0 commits ahead of main: commit the thread · try again, or skip
```

`open anyway` overrides only the ship gate, and the override lands in the PR's evidence. A branch
or a commit missing has no override: fix it, then try again. 2 jobs only: `pr` and `draft-pr`
(0 `notify`: the agent's last message already notifies you).

A field of another kind is an error (`yes: only on an if step`, `check: not on an action step`): a
typo never turns into a silent agent step. The [sequences editor](#the-sequences-editor) adds and
edits every kind.

3 shapes run but cost you, so the editor warns (`⚠`) and says the fix, and the thread log says
it once when the sequence is set:

- an action with 0 check above it ships what never ran: add `run = "checks"` above.
- a gate after a check that asks on every run: `skip_when = { checks = "passed" }` asks only
  when red.
- an if whose `else` goes to a reviewer or a guest: they judge, 0 one fixes, and the rounds burn.
  Send the else to the step that does the work.

### Guest steps

A second opinion is a step on another agent. `agent = "DNA"` hands the step to @DNA (it joins the
thread if it is not on it), and the sequence stays yours:

```toml
[[step]]
id = "review"
text = "#review"
output = "verdict"
agent = "DNA"                             # @DNA reviews, @EVA's sequence goes on after it
```

The guest reads whose sequence it helps, the thread's task and that your changes are in the work
dir: its step, not your whole plan. It reports with `sequence` op step, `of`: EVA and `step`:
review, so a guest with its own sequence never moves the wrong one, and a late report (after you
skipped or jumped) is refused. Your own report waits until then. The rail tags the step `@DNA` in
the guest's color, the run bar says `review · @DNA runs it`.

- A guest not in the roster: the step runs on your agent; the log and the rail warning say so
  (`@DNA: 0 such agent in the roster (eva, max) · runs on @EVA`).
- A failed check goes back to your agent's nearest step: a guest reviews, it does not fix. So a
  guest step takes 0 `check`: add a check step below it.
- The guest's `needs` are checked against the guest.

A sequence can extend another; its steps go `before` / `after` a step of it (an id, else a step name),
else at the end:

```toml
name = "careful"
extends = "default"

[[step]]
use = "scrutinize-plan"
before = "implement"
```

Roles are gone: a `role` / `roles` key of an older file gives a warning and has 0 effect; the
next save drops it.

## Files

```
built-in                     in the codehead binary
~/.config/codehead/steps/    <name>.md      user steps; an edited built-in
~/.config/codehead/sequences/    <slug>.toml    user sequences; an edited built-in
<repo>/.codehead/steps/      <name>.md      repo steps: share them with git
<repo>/.codehead/sequences/      <slug>.toml    repo sequences
```

The last layer wins per name. `r` in the sequences editor resets an edited built-in.

## The sequences editor

Settings (`F4`, `alt+4`) → **sequences**. `←→` on the list: sequences / steps. Every
edit is saved at once.

- sequences: `n` new, `D` duplicate, `R` rename, `d d` delete, `m` user ↔ repo, `ctrl+f` search,
  `r` read the files again, `ctrl+d ctrl+d` an edited built-in back to its default,
  `enter` the canvas.
- the canvas: the sequence as cards, top to bottom, under the row `▶ start · new thread ·
  /sequence`. Each card shows its kind (`◆ agent`, `$ check`, `◇ if / else`, `■ gate`,
  `↑ action`), its title, a detail (`red: back to implement`, `checks ✓ + review ✓`, `your call
  when red`) and a tag (`verdict`, `else → implement`, `skips if checks ✓`). Only the kinds
  that are not an agent take a color. Dashed arcs on the right lead back up, muted, each with its
  label; the arcs of the card under the cursor take the accent. When the cards do not fit, they
  stack without their connectors before the canvas scrolls; the last row then says `↑ 1 more ·
  ↓ 2 more`. A card with an error has a red
  border; the rows under the canvas say why, or show the [lint](#step-kinds), the card under the
  cursor first. From 96 columns right of the list, the inspector sits right of the cards: every
  field of the card under the cursor, its errors, its prompt. A click on a card moves the cursor
  there.
- the canvas keys: `a` add a step: with 0 text the kinds come first: `$ check`, `◇ if / else`,
  `■ gate`, `↑ action`, each with defaults that run as they are (an if and a gate read the
  check above; an if goes back to the agent step above it, max 3). An if needs a check or a
  verdict step above it to read: with neither, the picker says so and adds nothing. Type to find
  a shared step, write a one-off, or make a new shared step; a kind's name (`gate`) picks the
  kind. `enter` edits any card, `J` `K` move, `d d` remove. On agent steps: `g` gate, `o` gate
  outcome (`O` clears), `L` loop (`+` `-` its max), `s` save a one-off as a shared step; on
  other kinds these keys say what edits the card instead.
- the step editor: the fields of the step's kind. An agent step: `agent` (a guest: `@DNA`; empty:
  the sequence's agent), `output` (`verdict`), `done when`, the text. A check: `run`. An if:
  `when` (`checks passed, review pass`), `yes` (empty: the next step), `else` (`implement max
  3`). A gate: `ask`, `skip when` (`checks passed`). An action: `do` (`pr`, `draft-pr`). `↑↓`
  the fields, a field that does not resolve (`checks pased`) keeps the editor open with the
  error and writes nothing, `ctrl+g` gate, `ctrl+f` fork a shared step into a one-off of this sequence, `#`
  shortcuts, `ctrl+s` save, `esc` close (edits: `esc` again within 2 s drops them).
- steps: usage count per step, `n` new, `enter` edit, `R` rename (sequences follow), `d d`
  delete (each sequence keeps the text as a one-off).

## On a thread

- new task: each agent card shows its sequence under the effort row. `ctrl+.` → sequence on a card: the sequences
  (`→` a sequence's steps: start at a later step, `0` none). A sequence picks the agent. The last sequence of
  a repo is the lead's default for the next task. Each agent's step 1 goes to it with the task.
- the thread view: the agent card of an agent with a sequence shows its step below the effort
  (`◆ 2/2 implement`; a wait: `⏸`, warnings: `!2`, a queued switch: `→ bug fix`). A click on that
  line, or `tab` to the agents box → an agent → `sequence`, opens the agent's sequence box (`> sequence`: of the agent a
  message goes to): its row (the sequence, the agent, then the steps as a strip: `✓ implement ─
  – checks ─ ● review ─ ◇ checks ok`; `✓` ran, `–` skipped or never ran, `●` now, `⏸` waits on
  you, ahead each step's kind (`◆ $ ◇ ■ ↑`), `· round 2/3` inside a loop that went round; too
  narrow, only the current step keeps its title: `✓ – ● review ◇`; narrower still, the card's
  form: `⏸ 4/9 plan approval`; then the wait, warnings), the steps with
  their arcs, `enter` (a click on the picked row) a step's text, `s` skip, `j` jump, `c` change the sequence, `u` undo a
  queued change, `e` edit it, `d d` remove it. The quick commands (`alt+m`) has the same per agent.
- the stream: no sequence lines. The agent card shows the step.
- a wait: the card says `⏸`, the sequence box's row `gate: answer below` (`your call`, `max
  rounds`, `over budget`, `check failed 3 times`). The wait is a question in
  the picker under the stream, after the agents' questions. It never takes the keys: write in
  the prompt,
  `ctrl+enter` sends a message (the wait stays); `shift+tab` then `1`-`9` / `↑↓` `enter` answers, the
  prompt's text goes to the agent as your note. Under the question: the evidence, each fact the
  run has in step order (`✓ run checks · passed`, `✗ review · fail`), the blocking findings with
  their line under the verdict that failed.
  - a gate: approve, or an outcome (`changes · back to plan`; it needs your note).
  - a loop at its max: 1 more round, or move on.
  - over budget: go on (no limit for the rest of the run), or stop the sequence.
  - `reply`: the prompt's text as a message, the wait stays.
- change the sequence: `switch now` stops the agent's running turn at its next tool boundary and
  starts the new sequence at the step you pick; `after current sequence` queues it.
- an agent leaves: its sequence ends. An agent replaced (agents box → `replace with`): the new agent
  takes the sequence over, the current step again with its 1st message.

An agent reports a step of its sequence done with `sequence` op step (codehead MCP); codehead hands it its
next step, or holds the sequence at a gate. An agent on autopilot can pass a gate itself
(`pass_gate`); the thread marks it. An agent can propose another sequence with `sequence` op suggest.

## Recipes

- [Fix a bug with a test that proves it](/docs/recipes/fix-a-bug/)
- [Audit a repo you inherited](/docs/recipes/audit/)
- [Share sequences and checks with your team](/docs/recipes/share-with-team/)
