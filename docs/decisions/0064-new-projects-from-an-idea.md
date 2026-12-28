# 0064: New projects from an idea

**Date:** 2026-12-28 · **Status:** accepted

## Context

Starting a project meant writing the same rules and giving the same commands again, with only
the idea different. Big Pace could work on a project only once it existed.

## Choice

- **New project** takes a name, the idea and a starting point: your own, written once in
  Settings, or one of your projects.
- An agent asks at most three questions, then plans the tools, a `CLAUDE.md` and up to six first
  tasks. It reads an empty folder, or the project you start from, and changes nothing.
- Nothing is made until you have read the plan and pressed **Create project**. Then the app, not
  an agent, makes the folder, its first commit (yours), the private GitHub repository and the
  tasks, in a queue, each building on the one before.
- The first task sets up the app with its tests. The setup and test commands on the plan are
  the ones you agreed to: the tester's commands are taken without asking only if they are those.
  A later task that starts from that work runs them too.
- **Trust** is ticked to begin with, as the project is new and yours. You can untick it.

## Why

- Code makes the repository and decides what runs when, so an agent can't publish anything.
- You see the plan before anything exists, and it costs two short runs.
- Asking again about a command you have just read would only stop the first task.

## Consequences

- One new project is in the making at a time. It is kept until you create or discard it.
- Where GitHub refuses, nothing is left on this PC. If only the first push fails, the empty
  repository stays on GitHub for you to delete.
- A project that keeps branches counts as having tests once they are on the base branch.
