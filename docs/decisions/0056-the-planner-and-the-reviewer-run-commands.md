# 0056: The planner and the reviewer run commands, and see the whole change

**Date:** 2026-12-24 · **Status:** accepted

## Context

The planner couldn't read the git history or try anything. The reviewer couldn't prove a
suspected defect, and its diff was cut at 60,000 bytes without saying which files were left
out. Claude Code used directly has neither limit.

## Choice

- Planner and reviewer get `Bash`, in the same command sandbox as the implementer: no network,
  the task's folders only. This adds `--settings` and `--permission-mode auto` to their launch.
  They still have no tool that edits.
- After each of them the app puts the folder back to the last commit.
- The reviewer is shown every changed file by name, and whole patches up to 120,000 bytes. Lock
  files are named and not shown.
- Setup, review drafts and questions stay as they were: nothing of a teammate's pull request is
  run.

## Why

- What a command does is limited by the sandbox, not by which step started it.
- Putting the folder back keeps one rule true: only the tester and the implementer change the
  work.

## Consequences

- The planner now runs commands before you approve its plan, so text in an issue could steer
  what it runs there. The commands stay in the sandbox without network, and can't write the
  task's git folder (`verify.sh` checks this).
- Files git ignores, such as installed packages, are not put back.
- Both may run for 30 minutes instead of 15, and may use more of the plan.
