# 0005: The app's git runs sandboxed

**Date:** 2026-12-22 · **Status:** accepted, amended by [0043](0043-nested-repositories-git-ignores-are-let-be.md)

**Context.** Git settings can name programs for git to run. Task code writes the task folder, and the app runs git on that folder afterwards. Testing got a task's command to run outside the sandbox twice: by repointing the git folder, and through a nested repository.

**Choice.** Three things together. The git folder lives outside the task folder. Every git command on a task goes through `bigpace-git`, which runs it in a small sandbox (no network, only that task). It refuses to run if the folder holds a nested repository.

**Why.** Turning off the dangerous options one by one (hooks, `fsmonitor`, filters, submodules) only covers the ones we know. Sandboxing git contains the unknown ones too. The other two measures stop task code from changing what gets committed or pushed, which the sandbox alone would allow.

**Consequences.** No git submodules in version 1. The engine never calls plain `git` on a task. The same rule applies to anything else the engine does with task files: assume they were written to attack it.
