# 0004: How the sandbox is built

**Date:** 2026-12-22 · **Status:** accepted, Claude side not yet verified

**Context.** A separate Linux distribution hides Windows, but everything inside it is still reachable by any process in it.

**Choice.** A dedicated distribution built by a script, plus Anthropic's sandbox around every command: Claude Code's built-in one for agent commands (set in root-owned managed settings), and `sandbox-runtime` (`srt`) for the app's own checks. One clone per task.

**Why.** The same sandbox engine covers both paths. Managed settings can't be edited by the agent user or overridden by launch flags. A script makes the setup reviewable and repeatable.

**Consequences.** No network for agents. Clones use more disk than worktrees. Tool versions are pinned and updated on purpose. `sandbox-runtime` is labelled a research preview, so its settings may change.
