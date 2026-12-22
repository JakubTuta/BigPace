# 0004: How the sandbox is built

**Date:** 2026-12-22 · **Status:** accepted, verified

**Context.** A separate Linux distribution hides Windows, but everything inside it is still reachable by any process in it.

**Choice.** A dedicated distribution built by a script, plus a sandbox around every command: Claude Code's built-in one for agent commands (set in root-owned managed settings), and `sandbox-runtime` (`srt`) for the app's own checks. Both hide `/home`, `/mnt` and `/root` and open only what a run needs. One repository per task.

**Why.** The same sandbox engine covers both paths. Managed settings can't be edited by the agent user. A script makes the setup reviewable and repeatable. Hiding whole trees came out of testing: blocking the secret folders by path missed a second path to the same disk (`/mnt/wslg/distro`). A list of what to block is only as good as what you know exists; a list of what to open fails closed.

**Consequences.** No network for agents. Repositories use more disk than worktrees. Tool versions are pinned and updated on purpose, and `verify.sh` is run after each change. `sandbox-runtime` is labelled a research preview, so its settings may change.
