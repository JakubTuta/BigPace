# 0069: A change can be read, and edited, in VS Code

**Date:** 2026-12-28 · **Status:** accepted

## Context

I read changes in VS Code. A finished task's branch showed there only after switching to it,
and then as commits, not as changes to compare. Asking for a fix meant describing it in words.

## Choice

The app makes a copy of the branch in its own data folder, with everything the task changed
left uncommitted, which VS Code lists and compares as usual. What you edit there, comments
included, can be sent back as a change request.

## Why

A clone leaves your repository and your folder exactly as they were. Editing the line, or
writing the remark next to it, is quicker and clearer than describing where it is.

## Consequences

- No hook runs in making the copy, and it has no remote to push to. Agents wrote what is in
  it, so VS Code asks whether you trust the folder.
- The agents make your edits themselves, with the checks and review that follow any change.
- VS Code stays open when the app is closed. For that, a process the app starts can ask to be
  left out of what ends with it; only the editor does.
- A copy is removed once its task is merged or deleted, at the next time one is opened or the
  app starts. One you edited stays.
