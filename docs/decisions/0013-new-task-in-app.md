# 0013: New task in the app

**Date:** 2026-12-22 · **Status:** accepted

**Context.** Tasks could only be added from the command line.

**Choices and why**

| Choice | Why |
|---|---|
| The engine says what a project allows when a task is done, and makes the task (`newtask.rs`) | Code decides; the screen only draws |
| The engine checks the form again: title, description, "Done when", 1 to 5 rounds, critical means plan first and no auto-merge | A screen can't get around a rule |
| GitHub is asked about auto-merge only once its project is chosen | A slow or offline GitHub doesn't hold up the form |
| No "Start" field | Queues and scheduled starts come later; every task starts when there is a free slot |
| What was typed stays when the dialog closes | Esc or a stray click loses nothing |

**Consequences.** Adding a project and taking a task from a GitHub issue are still command line only.
