# 0070: Rules and skills are kept in the app

**Date:** 2026-12-28 · **Status:** accepted

## Context

There was one text for every project and one per project. A rule for one kind of work, for a
few projects, or a skill somebody else wrote, had nowhere to go.

## Choice

The app keeps a list of rules and skills. Each says when it is read, for which steps and for
which projects. **Always** puts it in the instructions of those steps. **When it fits** lists
it by name and description, and an agent opens it, as it does a project's own skills. A skill
can be read from a folder or from GitHub: the app saves a copy, without scripts.

## Why

- Every line that is always read costs every run and crowds out the task, so those are capped
  at 8,000 characters.
- A copy can't be changed under the agents by whoever wrote it.
- What a script does can't be judged by reading a list of rules, so none comes along.

## Consequences

- An imported text is someone else's instructions to your agents: it is shown to you before it
  is saved.
- The message copied for Claude Code carries these too, the ones read where they fit in full.
- Nothing is on until you add it.
