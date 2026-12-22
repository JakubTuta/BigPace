# 0015: The Projects page

**Date:** 2026-12-22 · **Status:** accepted

**Context.** Adding a project and changing its commands needed the command line.

**Choices and why**

| Choice | Why |
|---|---|
| Adding and changing projects moved into the engine (`projects.rs`), used by the app and the command line | One set of rules |
| A folder inside a repository is added as the repository | The sandbox checks out all of it, so that is where commands run |
| The app refuses a name or folder that is already a project | A form shouldn't silently replace settings. `bigpace project add` still updates one |
| Edited commands take effect only on "Confirm commands" | Tasks never run a half-typed command |
| "Run once" sets up a throwaway folder in the sandbox, runs the one command, and removes it | Same place and rules as in a task. No agent runs, so it uses none of your plan |
| One "Run once" at a time | They share the folder |

**Differences from the design** (for the user to correct)

| Design | Built | Why |
|---|---|---|
| "Command 1", "Command 2" | Setup, Test, Lint and so on | Setup is different: it has network access |
| "Ask scout" | Left out | There is no scout agent |
| No tests found: "Let the tester set up tests" or "Run without a test gate" | A field for the test command | The engine needs one; neither choice exists yet |
| Plan first, Fix rounds, Risky paths per project | Only "When a task is done" | The rest follow app defaults, which come with Settings |
| Not there | Name and "Tasks start from" when adding | A project added while on a feature branch would start every task there |

**Consequences.** A project can't be removed or renamed yet. "Run once" downloads dependencies again each time, because caches belong to the folder it removes.
