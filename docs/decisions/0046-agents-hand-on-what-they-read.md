# 0046: Agents hand on what they read, and a retry doesn't start over

**Date:** 2026-12-24 · **Status:** accepted

## Context

Each step is a fresh session. In the logs of four real tasks, 64–82% of the lines an implementer
saw had already been read by an earlier step, and one made 20 tool calls before its first edit.
In another task the app's own git check failed after the implementer had answered, and the retry
ran the whole Opus round again.

## Choice

- **The planner names what to read:** files and line ranges, with `edit` for those to be changed,
  and notes on what it learned. The app puts them into the later prompts (`reading.rs`), out of
  git's copy of the folder, up to 100,000 characters.
  - Tester and implementer get the files that are only read, with the notes. A file to be changed
    is only named: Claude has to read it before it edits it, so sending it too would pay twice.
  - The reviewer gets every file named, and neither the notes nor the reasons.
- **Each agent's report goes to the next** one that works in the folder.
- **A kept answer:** where the app fails while acting on an agent's answer, the answer stays on
  the task and the retry starts from it. It is dropped when the person says something with the
  retry, or stops the task.

## Why

- Less searching leaves more of a session for the work, and costs less of the plan.
- **Not one long session for all roles:** the planner's instructions say it can only read, a long
  history costs more than the excerpts, and the reviewer would be judging its own reasoning.
- The reviewer stays independent: it sees what the planner saw, not what the planner thought.

## Consequences

- The plan is larger, and a wrong note can mislead the agents after it. They can still read and
  search as before.
- Excerpts come from what git has added, so a failed round's work is shown as that round left it.
