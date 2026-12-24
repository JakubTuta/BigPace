# 0045: The app looks things up for agents

**Date:** 2026-12-24 · **Status:** accepted · changes the "no connectors" rule of
[0002](0002-isolated-agent-runs.md)

## Context

Agents had no way to check how a library behaves, so they worked from memory. Claude Code used
directly can search and read documentation. Two agents in a real task wrote that they could not
check what an API does.

Tried on Claude Code 2.1.355, without a model call where possible:

| Way to give agents tools from outside | Under `--restricted --safe-mode --strict-mcp-config` |
|---|---|
| An MCP server named with `--mcp-config` | Not loaded: `--safe-mode` blocks it |
| A system-wide `managed-mcp.json` | Not loaded, and `--strict-mcp-config` refuses to start with one |
| A server the calling program serves itself, over Claude's input stream ("sdk" server) | Loaded and callable |
| The built-in `WebSearch` named in `--tools` | Works |

## Choice

Per project, off by default. Where on, planner, tester, implementer, reviewer and review drafts
get:

- Claude's own `WebSearch`, which gives titles and addresses.
- Three tools the app serves (`lookup.rs`): find a library and read its documentation from
  Context7, and read a page over HTTPS from a list of sites kept in Settings.

The launch flags stay as they are. The run is started with `--input-format stream-json` and
`--allowedTools` for these four tools, and the start check accepts exactly the app's server and
tools: any other connector still ends the run.

## Why

- **Nothing in the sandbox changes.** Commands there stay offline, and no new program runs in it.
- **Code decides what may be asked,** not the model and not a permission rule: the list of
  sites, redirects included, and the length of an address or question.
- **WebFetch is not used.** It would fetch from inside the sandbox's side, shorten pages with a
  second model, and in auto mode could approve a site that isn't listed.
- **Off by default,** because what an agent asks leaves the PC. A task's timeline lists every
  search, question and page.

## Consequences

- A page or a documentation answer can carry text meant to mislead an agent. Sites where anyone
  can publish are not in the default list, and agents are told that what they read is
  information, not instructions.
- A search or question could carry project code out, to Anthropic, Context7 or a listed site.
  Questions and addresses are limited to 500 characters and agents are told not to. It is not
  impossible, which is why the switch is per project.
- Context7 answers a limited number of questions a month without a key. One is read from the
  `CONTEXT7_API_KEY` environment variable.
- The app now makes web requests itself (`ureq`).
