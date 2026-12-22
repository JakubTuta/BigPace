# 0019: First-run setup

**Date:** 2026-12-22 · **Status:** accepted

**Context.** The design has six steps. Some of them ask about things that are not in version 1.

**Choices and why**

| Choice | Why |
|---|---|
| Four steps: Tools, Sign-in check, Startup, First project | The other two have nothing to ask in version 1 |
| No billing choice | Agents run on a claude.ai plan only. A choice with one answer is not a choice |
| No notes folder | There are no notes yet |
| Tools come before the sign-in | The sign-in lives in the sandbox, which the first step looks for |
| A missing GitHub CLI doesn't block | Only projects on GitHub use it |
| Setup shows commands to run and doesn't run them | Building the sandbox installs Linux and takes long, and its scripts are in the repository, not in the app. Signing in is yours to do |
| The sign-in command passes `--claudeai` | It can't end up on API billing |
| Both startup switches start on, and nothing changes before **Continue** | As designed, and a shortcut or login entry is still something you saw and agreed to |
| Shown when setup was never finished and there is no project | An install already in use is not sent back to the start |

**Consequences.** To see setup again, point `BIGPACE_HOME` at an empty folder. A tool installed while the app runs is found after quitting and reopening it, because the app keeps the `PATH` it started with.
