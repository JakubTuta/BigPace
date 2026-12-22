# 0016: App defaults that projects and tasks follow

**Date:** 2026-12-22 · **Status:** accepted

**Context.** "Plan first", "Fix rounds" and "When it's done" were fixed in code or set once per project.

**Choices and why**

| Choice | Why |
|---|---|
| A new task takes the task's choice, else the project's, else the app's (`settings.rs`) | The design's "App default": change one setting and every project that didn't choose follows |
| A project's choice can be empty | Following is different from having picked the same value |
| An app-wide "When it's done" a project can't do falls back to a pull request, or keeping the branch without GitHub | One setting has to work for every project |
| A task keeps what it started with | Changing a setting never changes a task under way |
| The risky areas go to the planner with the task | The list is yours to edit, so it can't be fixed in the prompt |
| The worker rereads "tasks at once" as it runs | Lowering it shouldn't need a restart |
| Settings are in `bigpace.db`, not `settings.json` | One place, and the worker and screens already open it |

**Consequences.** Projects added before this keep what they had as their own choice for "When it's done". Set it to "App default" to follow the app.
