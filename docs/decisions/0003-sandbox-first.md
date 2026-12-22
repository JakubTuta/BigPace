# 0003: Sandbox before the engine

**Date:** 2026-12-22 · **Status:** accepted

**Context.** The spike showed that permission rules check the command an agent types, not what the code then does: a test wrote into a denied folder. The engine will also run agent-written tests itself.

**Choice.** Agents and checks run only inside a dedicated WSL2 distribution. It is built and tested before the engine, and there is no unsandboxed fallback.

**Why.** Company code and GitHub issues are involved. Process control and file paths differ inside WSL2, so adding it later would mean rework.

**Consequences.** WSL2 must be installed. Project toolchains have to exist inside the distribution. Windows Job Objects don't reach Linux processes, so stopping a task means stopping its process group there. Spike results from native Windows have to be confirmed again inside.
