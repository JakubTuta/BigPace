# 0021: A test environment file per project

**Date:** 2026-12-22 · **Status:** accepted

**Context.** Task folders are fresh clones, so a git-ignored file such as `.env.test` isn't in them, and tests that need it fail. The architecture says `.env` files are never copied, and that a project can name a safe test env file.

**Choices and why**

| Choice | Why |
|---|---|
| The person names one file, inside the project folder | Nothing is copied that wasn't pointed at |
| Git must ignore it, and must not track it | An ignored file can't be committed by mistake; a tracked one is in the clone already |
| At most 64 KiB, a plain file | It holds settings, and a link could lead anywhere |
| Read from the project folder when a step needs it | The current values are used, and the app keeps no copy |
| Written again before agents and checks | What ran in the folder may have changed it |
| Written inside a sandbox that holds only the task folder | A link planted in a task folder can't send the file elsewhere |
| Unstaged after every `git add -A` | An agent that edits `.gitignore` still can't get it committed |

**Consequences.** Agents can read the values, and could copy them into a file they write. That is why the page says test values only. File names starting `.env` stay closed to their file tools, but not to code they run. The sandbox has to be rebuilt once (`provision.sh`) before a project that names a file can run tasks.
