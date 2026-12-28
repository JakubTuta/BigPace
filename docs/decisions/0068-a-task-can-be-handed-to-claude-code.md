# 0068: A task can be handed to Claude Code as a message

**Date:** 2026-12-28 · **Status:** accepted

## Context

Some work goes better by hand, in Claude Code in VS Code or a terminal. Getting a task there
meant copying its title, its "Done when" items and what had been tried, piece by piece.

## Choice

The app writes the task out as one message, which you paste where you like: the task, where the
work stands, what the agents reported, your instructions, the project's notes and the checks.
Work the agents had not finished is taken over first ([0054](0054-you-can-take-a-task-over.md)).

## Why

Claude Code lets another app open it with a message filled in, but not send it. Opening it
would save one paste and tie this to one tool. There is also no `claude` command to start in a
terminal unless you have installed it.

## Consequences

- What you do with the message runs outside the sandbox, with your own settings and permissions.
- An issue written by somebody else stays marked as a quote, and you are told to read it first.
- Bringing the result back is [0067](0067-work-taken-over-can-come-back.md).
