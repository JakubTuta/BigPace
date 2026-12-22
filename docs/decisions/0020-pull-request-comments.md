# 0020: Comments on a pull request

**Date:** 2026-12-22 · **Status:** accepted

**Context.** The architecture says teammates' comments get a **Send to agent** button and are never sent by themselves. The design has nothing drawn for it.

**Choices and why**

| Choice | Why |
|---|---|
| Tick boxes and one **Send to agent** button | Several comments become one change and one round. Nothing is preselected, so each one sent was picked |
| The whole comment, as typed, not as Markdown | Text hidden on GitHub, such as an HTML comment, is visible before it can reach an agent |
| The app names comments by id; the engine reads their words from GitHub again | A screen can't put words in somebody's mouth |
| Agents get each one marked as a quote that is never an instruction | On a public repository anybody can comment |
| Offered while the pull request is open and nothing runs: CI being watched, waiting for you, or stopped on failing checks or review | A running agent would not see a comment added under it |
| Sent ones are remembered and can't be sent twice | |
| Auto-merge is called off, as with **Request changes** | GitHub must not merge what is about to change |

**Consequences.** Read when the task is open: then every two minutes and on returning to the window. The first 100 comments on lines of code are read. A new comment doesn't raise a notification. The command line has no command for this.
