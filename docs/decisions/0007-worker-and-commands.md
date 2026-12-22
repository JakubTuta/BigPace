# 0007: A worker does the work, commands only change the database

**Date:** 2026-12-22 · **Status:** accepted

**Context.** Milestone 3: stop, pause, waiting, two tasks at once and crash recovery. A person has to be able to act on a task while it runs.

**Choices and why**

| Choice | Why |
|---|---|
| One worker process runs tasks, on a thread each | A lock file makes "who is running this?" a fact instead of a guess |
| Commands write to the database; the worker reads it several times a second | They work from any window, and the desktop app can call the same functions. No server or sockets to build |
| Threads, not an async runtime | Two tasks need two threads. This closes the question left open in [0006](0006-first-engine.md) |
| A task's state says what to continue (`Waiting`, `Paused` and `Stopped` remember the step) | Recovery needs no extra bookkeeping: a task in a running state with nobody on it is simply run again |
| A step interrupted by stop or pause is discarded, even if it just finished | One rule, and repeating a step is safe because the app checks the folder, not the agent's report |
| A Windows job object ends child processes with the app | A crashed app must not leave agents using the plan |
| What the person says is kept on the task and given to every later agent | Without it the reviewer flags a decision it never heard of, and agents ask again (seen in testing) |

**Consequences.** Nothing moves unless a worker is running; until the desktop app, that is `devagent work --watch`. Stop and pause take up to a few seconds. The usage-limit path has only run against the fake agent.
