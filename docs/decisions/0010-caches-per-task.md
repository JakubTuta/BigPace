# 0010: Each task has its own package caches and /tmp

**Date:** 2026-12-22 · **Status:** accepted

**Context.** All tasks shared the npm, general and cargo caches, and `/tmp`. Project code can write there: install scripts, tests and the agent's shell. A hostile package in one task could leave something that another task then installs or runs. The user chose isolation over faster setup, with company code in mind.

**Choices and why**

| Choice | Why |
|---|---|
| Mount the task's own folders over the usual paths, in a namespace around Claude, setup and checks | Holds for every tool and every write, whatever it reads from its environment. The sandbox profiles stay as they are |
| `/tmp` too, not only the caches | It was writable from all three sandboxes, and tools keep downloads and compiled code there |
| Delete them with the task, and start empty when a task is prepared again | A clean start, like the task's repository |

**Not chosen.** Pointing each tool at its own cache with environment variables: one forgotten variable, or a script that ignores it, would still reach a shared folder. Read-only shared caches filled by a trusted step: fast and safe, but that step would have to resolve dependencies without running project code, which differs for every package manager.

**Consequences.** Setup downloads everything again for each task. A task's caches use disk until it is removed. Toolchains stay shared, because project code can't write them ([0009](0009-toolchains.md)).
