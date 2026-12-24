# 0044: Project instructions are read as Claude Code reads them

**Date:** 2026-12-24 · **Status:** accepted

## Context

Claude Code's own loading of instructions is off for agents ([0002](0002-isolated-agent-runs.md)),
and the app passed on only the top `CLAUDE.md`. Projects also keep guidance in `AGENTS.md`, in
imported files, in subfolders and in `.claude/rules/`. A `CLAUDE.md` that links to `AGENTS.md`
reached agents as the two words of the link. So the same work could come out worse than in Claude
Code itself.

## Choice

The app follows Claude Code's loading rules (`guidelines.rs`), reading everything from one commit.
It differs where it has to:

- Claude Code loads a subfolder's files and path rules when it first touches them. The app puts
  them all in at the start, each saying where it applies. Past 60,000 characters it names them.
- Nothing outside the repository is read, and other people's code is skipped.
- The files are introduced as firmly as Claude Code introduces them, below the role's own rules.

## Why

The app writes the prompt before the agent has touched anything. Letting Claude Code load the files
itself would mean dropping `--safe-mode`, which also lets in hooks, settings and connectors that
task code can plant. Reading from the commit keeps a task from changing its own rules.

## Consequences

- A project with much guidance costs more on every step.
- Claude Code may change how it loads these files. Compare when moving the pinned version.
- Skills, hooks and personal instructions are still not used.
