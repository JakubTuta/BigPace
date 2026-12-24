# 0051: The app serves the project's skills

**Date:** 2026-12-24 · **Status:** accepted

## Context

Projects keep how-to instructions under `.claude/skills` and `.claude/commands`, such as how a
migration or a new page is added. `--safe-mode` loads none of them, so agents worked without
what Claude Code at a keyboard would have used.

## Choice

- Each agent is told the names and descriptions, and gets a tool that opens one, served by the
  app like the documentation tools.
- They are read from the commit the instructions are read from, never from the task folder.
- A skill marked `disable-model-invocation` is left out. Personal skills (`~/.claude`) are too.

## Why

- **Loading them** would mean giving up `--safe-mode`, and hooks would come with it.
- **Telling agents to read the files** would let a task's code rewrite what its reviewer is told.
- **Only the list up front:** a skill's text costs nothing until it is wanted.

## Consequences

- At most 40 skills and 60 files beside them, each cut at 40,000 characters.
- A skill that expects a tool agents don't have, or network, can only be followed in part.
- Each file read adds a moment to the start of a run.
