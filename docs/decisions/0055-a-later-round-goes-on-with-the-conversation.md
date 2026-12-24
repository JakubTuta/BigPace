# 0055: A later round goes on with the conversation

**Date:** 2026-12-24 · **Status:** accepted

## Context

Every step was a new `claude -p` conversation, also a second round of the same step. The
implementer of round 2 read the same files again, didn't know why it had done what it did, and
wasn't even told that its work was in the folder. A run that failed or hit its time limit was
paid for again from the start.

## Choice

- The implementer and the reviewer keep their last finished conversation on the task. The next
  round continues it with `--resume`, saying only what is new: the failures or findings, your
  notes and the tester's report; for the reviewer, the diff since its last review.
- Only where the model is the same and the run ended less than 50 minutes ago. Otherwise it
  starts fresh, and is told the round, how earlier rounds ended and that their work is in the
  folder.
- A failed run keeps its conversation, so **Try again** continues it. If that fails too, the
  next one starts fresh.

## Why

- Agent runs are cached for an hour. Within it, reading a conversation again costs little; after
  it, starting over does no worse.
- Another model can't use the cache, and the last round is meant as a fresh pair of eyes.

## Consequences

- A second review judges from what it saw before plus what changed, not from a fresh reading.
- Conversations are dropped when the folder is changed by something else: a new start, a
  disputed test, an update of the pull request.
