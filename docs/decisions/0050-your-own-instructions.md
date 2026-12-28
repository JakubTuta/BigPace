# 0050: Your own instructions, kept in the app

**Date:** 2026-12-24 · **Status:** accepted; the app's own notes are [0062](0062-the-app-keeps-notes-about-a-project.md)

## Context

Agents knew only what a repository said. A person's own preferences had to be committed to each
repository or repeated on each task, and a correction given to one task was lost for the next.

## Choice

- Text for every project (Settings) and for one (its page), saved by the app, never in the
  repository.
- "Remember this for the project", with what you type to a task's agents, adds it to the
  project's text. An agent's question is kept with the answer.
- Nothing is remembered by itself, and comments on a pull request can't be.
- Where they disagree: your text for the project, then the repository's, then your text for all.

## Why

- **Not `~/.claude/CLAUDE.md`:** it is written for work at a keyboard, and would reach agents
  without you meaning it to.
- **Only what you choose:** an agent that writes its own rules could keep a mistake, or a line
  planted in an issue, for every later task. A teammate's comment is someone else's text.

## Consequences

- The text goes into every prompt, so it is limited to 10,000 characters.
- It is one list: trim it on the project's page when lines go out of date.
