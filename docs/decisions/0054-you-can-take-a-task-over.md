# 0054: You can take a task over

**Date:** 2026-12-24 · **Status:** accepted

## Context

A task could get stuck with most of the change written: tests failing after every round, review
findings left open, a usage limit hours away. The work was in the sandbox, and it reached your
repository only once a task finished. The way out was to retry, or to start over by hand.

## Choice

**Take over** is offered on a task that isn't going (needs you, paused, stopped, or waiting for
the limit) and got at least as far as writing tests. The app commits what the agents had not,
brings the task's branch to your repository and ends the task. Nothing is pushed.

- What an unfinished implementer changed in test files goes in a commit of its own.
- A merge with every conflict resolved is committed. One with conflicts left is dropped, and you
  are told.
- Where the branch changes `.github/`, you are warned.
- The task's folder in the sandbox is removed, and GitHub is told not to merge by itself.

## Why

- **The task ends** so that one side writes to the branch. A task that could go on would build
  on its own copy, and the two would grow apart.
- **Tests apart:** agents that write code may not change tests. Dropping those edits would lose
  work you might want; mixing them in would hide them. A commit of their own is easy to read and
  to drop.
- **A half-done merge is dropped** because your editor's merge tools need git's own conflict,
  not markers that have been committed.
- **The warning** stands in for the question the app asks before it pushes CI files: here you
  push them yourself.

## Consequences

- To have agents go on, make a new task that starts from your branch. Branches named `agent/...`
  are not offered there, so rename it first.
- A taken over task holds its queue like a stopped one.
- If you finish it and its pull request is merged, the task says Merged.
