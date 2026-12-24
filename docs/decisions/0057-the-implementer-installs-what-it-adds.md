# 0057: The implementer installs what it adds

**Date:** 2026-12-24 · **Status:** accepted

## Context

Agents' commands have no network. An implementer that added a dependency edited the manifest
and finished without ever compiling against it. Setup ran only after its turn, so a wrong
version or API cost a round.

## Choice

The app serves the implementer a tool, `install`, with no arguments. It runs the project's
confirmed setup command, free to change the lock file, in the setup sandbox: package registries
only. It is refused where a script in `package.json` was changed, as after every round.

## Why

- The agent chooses neither the command nor the network. Both are what you confirmed and what
  setup already had after its turn.
- No launch flag changes: the app serves the tool as it serves skills
  ([0051](0051-the-app-serves-the-projects-skills.md)).

## Consequences

- A new dependency's install scripts run while the agent is working, not only after. They run
  in the same sandbox as before.
- A project without a setup command has no such tool.
