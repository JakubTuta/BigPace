# 0009: Toolchains are fetched by their own step

**Date:** 2026-12-22 · **Status:** accepted

**Context.** The sandbox had one Node, one Python and one Rust, plus npm and pip. Real projects pin versions and use pnpm, Yarn, uv or Poetry. The user chose fetching on demand: a slower first run is fine if the result works.

**Choices and why**

| Choice | Why |
|---|---|
| The app reads the version files itself and asks for exact tools | Code decides what gets downloaded. Only known tool names and versions that pass a strict check leave the app |
| The files are read from the base commit | A task can't choose its own tools by editing them |
| A separate step with its own network list, running no project code | It is the only step that may write toolchains, so nothing from a project can touch them |
| One shared folder that everything else can only read, filled through private caches | A tool is downloaded once for all tasks, and one task can't change another's compiler |
| The task's tools go first on `PATH` for agents, setup and checks | They all see the same versions |

**Not chosen.** Installing many versions up front: large, and still missing the one a project wants. Letting Corepack or uv download during setup: that step runs package install scripts, and would need write access to the tools.

**Consequences.** The first task with a new version is slower. uv and Poetry have one fixed version each. Stable Rust, when a project names it, is updated in place. Private registries, system packages and services such as a database are still out.
