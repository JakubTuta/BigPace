# 0017: The Settings page, start at login and quick add

**Date:** 2026-12-22 · **Status:** accepted

**Choices and why**

| Choice | Why |
|---|---|
| Changes save at once; the engine checks them and returns what it kept | The design has no Save button, and a screen can't get around a rule |
| Billing shows whether the sandbox sign-in is a claude.ai plan, and has no "Change mode" | Version 1 is plan only, and the app never switches billing |
| "Start at login" is one entry under `HKCU\...\Run`, read back from there | Turning it off in Windows shows in the app too |
| Started that way, the app gets `--tray` and keeps its window hidden | "The app opens in the tray" |
| "Quick add" is off until turned on | A shortcut claimed everywhere should be asked for |
| "System check" runs each tool and reads its version and sign-in | It says what is wrong before a task does |

**Differences from the design** (for the user to correct)

| Design | Built | Why |
|---|---|---|
| "Limit parallel tasks" switch and a number | Only "Most tasks at once", 1 to 4 | Without a limit, one plan's window is gone in one go |
| "Pause the queue on failure" | Left out | There are no queues yet |
| Notes, "Start AO at login" | Left out | Not in version 1, and AO is gone |
| "Scout uses Haiku. Notes use Sonnet." | Left out | Neither exists |
| Tools: Claude Code, AO, GitHub CLI, Git | Sandbox instead of AO | It is what agents need |

**Consequences.** Start at login points at the program where it is now: moving or renaming the build folder breaks it until turned off and on. Queued tasks run after login without a window.
