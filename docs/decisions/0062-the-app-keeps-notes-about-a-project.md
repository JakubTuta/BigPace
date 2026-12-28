# 0062: The app keeps notes about each project

**Date:** 2026-12-28 · **Status:** accepted

## Context

Every agent started from the repository and your instructions alone. What one task found out,
or got wrong, the next one had to find out again.

## Choice

- Each project has notes in the app's database, at most 6,000 characters.
- A short Sonnet run rewrites them after a task ends: its branch was kept, its pull request was
  merged, or you took it over. It reads the code and what happened: failed checks, review
  findings, unproven tests, CI failures, what you told the agents, and what you committed to the
  pull request yourself.
- A project without notes gets first ones, read off its code.
- Every agent of the project is given them, after your instructions, as help and not as rules.
  The reviewer treats a repeated mistake as a finding.
- **Words that others wrote are never a source.** Of a task from somebody else's issue, only
  your own words and commits are read. Comments you sent to the agents are left out, though an
  agent's summary of the round that followed can echo one.
- You can read, edit and empty them on the project's page, and never have to.

## Why

- You chose to leave the notes to the app: a list to approve would be one more thing to do.
- The limit makes each rewrite choose what matters, and keeps every prompt short.
- They are not in the repository, so they never reach a pull request or a teammate.

## Consequences

- One more Sonnet run after a task, and one for each project the first time.
- An agent can write down something wrong. It is help, not a rule, the instructions win over
  it, and a later rewrite checks it against the code.
- A run that fails is not tried again: the next task's makes up for it.
- Replaces "nothing is remembered by itself" in [0050](0050-your-own-instructions.md).
