# 0058: Review findings go to whoever can fix them

**Date:** 2026-12-24 · **Status:** accepted

## Context

A blocking finding about a test went to the implementer, whose test edits are undone, so it
used up every round and stopped at *Needs you*. Findings that didn't block were only listed in
the pull request, and you cleaned them up by hand.

## Choice

- A blocking finding about a test goes to the tester first, then the implementer. It is one
  round, like any other.
- A finding the reviewer marks as small and clearly right is fixed **once**, after the review
  has passed, then checked and reviewed again. It uses no round.
- If anything goes wrong in that pass (checks, review, a question), the app goes back to the
  commit that passed and finishes with it. Only a broken safety rule still stops the task.
- Small findings about test files stay in the pull request's text.

## Why

- The rule that the implementer never writes tests stays, so the finding has to move instead.
- An improvement after a passed review must never be able to lose the pass.

## Consequences

- A task with small findings takes one more implementer and reviewer run.
