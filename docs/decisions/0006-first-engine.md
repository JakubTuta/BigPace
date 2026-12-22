# 0006: How the first engine is built

**Date:** 2026-12-22 · **Status:** accepted

**Context.** Milestone 2: one task from the command line, start to finish.

**Choices and why**

| Choice | Why |
|---|---|
| Code moves in and out of the sandbox as git bundles; the result is a branch in your repository | No Windows drive is mounted, and a bundle carries commits only, no settings or hooks. Your checkout is never touched |
| Two scripts in the sandbox, `devagent-task` and `devagent-git`, are the only entry points | Rust never builds a shell command line from task text, and the rules are tested where they apply |
| The engine is synchronous, without an async runtime | One task at a time needs none, and it is easier to read. Revisit for parallel tasks in M3 |
| Every agent answers in a JSON schema | Code reads facts such as "disputed test" or "item not met" instead of guessing from text |
| The reviewer reports, code decides | A review passes only with a met verdict for every "Done when" item and nothing blocking |
| Pipeline tests use a fake agent and real git | They cost no usage and catch mistakes in the git commands, which mocks would not |

**Consequences.** Every step checks the folder itself instead of trusting the agent's report. A task's history is a list of text lines for now; it will need more structure for the timeline screen and work notes.
