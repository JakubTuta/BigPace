# 0048: Connected servers, spoken to by the app

**Date:** 2026-12-24 · **Status:** accepted

## Context

Useful things live outside the repository: an error report, a ticket, a design note. Claude Code
reaches them through MCP servers. Big Pace launches agents with no MCP servers, and `--safe-mode`
loads none anyway ([0045](0045-the-app-looks-things-up-for-agents.md)).

## Choice

- The app is the client. Agents get a server's tools from the app itself, as they get the
  documentation tools, so no launch flag changes.
- Remote servers over HTTPS only. No server that is a program on this computer.
- The person adds a server in Settings, ticks its tools (none to start with) and turns it on per
  project. A token is read from an environment variable and never saved.
- A tool that the server says changes something is never passed on. One that says nothing either
  way can be ticked, and is labelled so.
- Not for drafting a review of a teammate's pull request: what is written in it mustn't reach the
  person's servers.
- A server that can't be reached is noted on the task, which goes on without it.

## Why

- **A local server** would run beside the Claude login, outside the sandbox that holds commands.
- **Tickets and agents never push:** a tool that writes could open or merge a pull request, or
  close an issue, past the app. Code refuses it instead of a prompt asking the agent not to.
- **Tools that say nothing** are common (some public servers mark none), and leaving them all out
  would leave such a server useless. The person decides for each.

## Consequences

- The server's own word is all there is on what a tool does: connect only servers you trust.
- What a tool returns is untrusted text. With looking things up also on, it could talk an agent
  into putting what it read into a search. Settings says so.
- Each run connects first, which adds a moment before it starts.
