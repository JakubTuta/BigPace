# 0001: Our own engine instead of an orchestrator

**Date:** 2026-12-22 · **Status:** accepted

**Context.** The first design put Orchestrator.inc (AO) under the app, with roles as subagents in one session.

**Choice.** A Rust engine runs each step as a separate `claude -p` process and owns all task state.

**Why.**
- AO and the app would both have decided a task's state.
- AO reads only GitHub and GitLab issues, and documents no round cap, worker pause or usage-limit handling.
- With subagents, a model and not code controls order, rounds and model choice.
- "The implementer can't edit tests" is only enforceable if the app checks the diff between steps.

**Consequences.** More code to write and maintain. Usage-limit waiting and resume are ours to build. No phone app. The engine can be tested without Claude.
