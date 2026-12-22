# 0002: Agents run isolated from my Claude setup

**Date:** 2026-12-22 · **Status:** accepted

**Context.** In the spike, a plain headless run limited to `Read,Grep,Glob` still loaded every claude.ai connector on the account, including tools that delete Notion pages. `--tools` limits only built-in tools.

**Choice.** Every agent run uses `--restricted --safe-mode --strict-mcp-config`, a cleaned environment, and the engine checks the start event before letting it continue.

**Why.** An agent reading untrusted issue text should have nothing it doesn't need. It also makes runs behave the same whatever I later install or connect.

**Consequences.** Agents don't see `CLAUDE.md`, skills or my MCP servers; the app passes project instructions itself. An agent that ever needs an MCP server must be given it explicitly.
