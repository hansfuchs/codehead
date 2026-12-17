---
title: Script a thread from the shell
description: Send a message to a running thread from a git hook, a cron job or another program.
---

> **Use when** something outside codehead knows that an agent has work to do.

**You need:** 1 existing thread. The script talks to that thread; it cannot start a new one.

## Steps

1. Find the thread's id. Each thread is a folder, the newest first. The start of an id is enough
   when no other id starts the same:

   ```sh
   ls -t ~/.local/share/codehead/threads | head
   ```

2. Check that it answers. Its host starts if it is down:

   ```sh
   codehead ctl 6a1f3c '{"op":"ping"}'
   ```

3. Send a message as if you typed it:

   ```sh
   codehead ctl 6a1f3c '{"op":"prompt","text":"main is red after the merge. #green-ci"}'
   ```

4. Put that line into your script.
5. Follow what happens, 1 event per line, until you stop it:

   ```sh
   tail -f ~/.local/share/codehead/threads/6a1f3c*/events.jsonl
   ```

## The prompt

A message from a script has no one behind it to ask. Make it safe to send twice, and say when to
stop:

```text
main is red after the merge. Fix the cause on this branch.
Already fixed, or the same failure as last time: change nothing, report it.
Not sure about the cause: report what you found as blocked.
```

## Proof

- **`ping`** names the agent as busy right after the message.
- **The thread view** shows your message and the turn:

  ```sh
  codehead --view 6a1f3c
  ```

- **`events.jsonl`** in the thread's folder holds both, for a script that reads the result.

## Variations

- **1 agent of the thread**: add `"to":["HAL"]` to the message.
- **Stop the running turn**: `{"op":"interrupt"}`.
- **End the host**: `{"op":"stop"}`. The next message starts it again.

## See also

[Scripting](/docs/concepts/threads/#scripting) · [Records](/docs/concepts/threads/#records) ·
[The CLI](/docs/reference/cli/)
