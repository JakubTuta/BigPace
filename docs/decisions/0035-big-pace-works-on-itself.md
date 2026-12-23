# 0035: Big Pace works on its own repository

## Context

The app should be tried on real work before daily use. Its own repository is a real codebase whose
results I can judge. But the rule here was to work only on `main`, CI ran only on pushes to `main`,
and the check commands found in CI build the Windows shell, which can't be built in the sandbox.

## Choice

- Ideas are GitHub issues. Big Pace takes them, and its work comes as pull requests I merge.
- CI also runs on pull requests.
- In the sandbox the checks cover the engine, the command line and the screens, not `src-tauri`.
- Claude Code working directly in the folder still commits to `main`.

## Why

Without CI on the pull request nothing would build the shell before a merge. Leaving the shell out
of the sandbox is better than adding the Linux desktop libraries there: that would check a build
nobody uses.

## Consequences

- A mistake in `src-tauri` shows only in CI, and costs a round.
- An app that is open keeps running the old version. A merged change is in use after the next build.
- CI takes about ten minutes on Windows, and a private repository has a monthly allowance.
