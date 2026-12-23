# 0028: Effort is chosen with the model, and always passed

## Context

Agents ran at Claude Code's default effort. That default differs between models and moves with
Claude Code versions (on the current ones it is `medium`), so quality and plan use could change
without anyone choosing it.

## Choice

- Every agent is launched with `--effort`.
- By size: small `medium`, normal `high`, critical `xhigh` (the tester `high`). Setup and the
  scout run at `medium`.
- Setup shows an effort next to each phase's model, prefilled from the size, and I can change it.
  The setup agent doesn't suggest it.
- `max` can be chosen and is never a default.
- Each run records its effort, shown by `bigpace stats`.

## Why

Effort is part of what a run costs and how good it is, so code decides it, as with the model. A
table is enough to start with: the agent would only be guessing, and the recorded runs give
something to tune from.

## Consequences

- Normal and critical tasks use more of the plan than they did at the default.
- The defaults are a first guess, to be tuned on real tasks.
- Tasks confirmed before this go by their size.
- `CLAUDE_CODE_EFFORT_LEVEL` would override the flag. The sandbox doesn't set it.
