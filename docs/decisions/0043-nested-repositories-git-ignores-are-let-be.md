# 0043: Nested repositories in ignored folders are let be

**Date:** 2026-12-24 · **Status:** accepted · Amends [0005](0005-git-on-task-files.md)

## Context

`bigpace-git` refused to run if a task folder held any nested repository. Tests that build a
repository often do it in build output: Cargo gives them `target/tmp` for scratch files. Such a
task got stuck for good, since every run of the tests made the repository again.

## Choice

A nested repository is accepted when its folder is ignored by git and holds no tracked file. Every
other one is still refused, submodules included. The check runs inside the same sandbox as git.

## Why

The rule exists because git reads a nested repository's settings, which can name programs. Git does
that for a folder it tracks, or would add. It doesn't look into an ignored folder with nothing
tracked in it, and the app never makes it (no `add -f`, no `clean -x`). Asking agents to build
repositories elsewhere would depend on every agent, in every project, doing it every time.

## Consequences

- `verify.sh` plants a program in a nested repository's settings and checks both sides: refused
  where git would look, never run where it is accepted.
- Task code writes `.gitignore`, so it chooses what is ignored. That only takes a folder out of
  git's sight, and a change to `.gitignore` is in the diff you review.
- A commit from outside the task that adds a submodule where such a repository already lies could
  make that one git command read it. It happens inside git's sandbox, and the next command refuses.
