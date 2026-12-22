# 0012: The task panel, and the app does the work

**Date:** 2026-12-22 · **Status:** accepted

**Context.** The task panel needs buttons. A button only changes the database; without a worker nothing happens next.

**Choices and why**

| Choice | Why |
|---|---|
| The app runs the worker while it is open, holding the same lock as `bigpace work` | "Dispatcher inside the app" (design spec). Whoever has the lock works; the other queues through the database |
| The engine says which buttons a task has, and what they ask first (`detail.rs`) | Code decides the next step; the screens only draw it |
| Each button sends back which state it was shown for; a task that has moved on refuses it | A late click or a half-typed answer can't approve or answer something else |
| Open PR takes a task number, not an address, and opens only `https://github.com/` | Agent and issue text never picks what is opened |
| Agent and task text is shown as plain text; only backticks become code | Nothing to sanitise |
| Child processes get no console window when the app has none | A windowed app would flash one for every `wsl`, `git` and `gh` |
| With every slot taken, the rest show "Waiting for its turn" | The list never claims work that isn't happening |

**Drafted where the design has nothing** (for the user to correct): "Latest from the agent" (its last three tool uses), check output in a scrolling box, the reviewer's verdict under each "Done when" item, "Request changes" on an open pull request, and "Try again" on a blocked task.

**Left out of the design:** "Open in AO" (opening an agent session in a terminal would be a new way of launching Claude, to be decided), "Open worktree", "Edit myself".

**Consequences.** Opening the app starts any queued task. Closing the window ends the running step; it continues the next time a worker runs. Hiding to the tray is still to be built. `bigpace work` can't run while the app is open.
