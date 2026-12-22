# 0018: GitHub issues in the app

**Date:** 2026-12-22 · **Status:** accepted

**Context.** The architecture asks for a **New issues** group that opens New task filled in. The command line already had this as `bigpace inbox` and `task add --issue`.

**Choices and why**

| Choice | Why |
|---|---|
| What counts as a new issue moved into the engine, used by both the command line and the app | One rule: open, assigned to you, not already a task |
| The group sits under the task groups, above Done | Tasks that are running or need you come first |
| The issue's text is shown and can't be edited. Your own words are a separate field, stored as a note | Anyone can write an issue, so agents get it as quoted material. What you type is an instruction, and the two must not mix |
| "Plan first" is on and locked | A task from an issue always shows its plan first |
| Read when projects change, every five minutes, and on returning to the window | Fresh enough without calling GitHub constantly |
| A project that can't be read shows one line; the others still list | One broken project shouldn't hide the rest |
| "Issue #n" on a task opens an address the app builds from the project and number | The screen can't make the app open any other address |

**Consequences.** Only the title and description are read, not comments. An issue that is closed or taken between listing and choosing is refused when it is read.
