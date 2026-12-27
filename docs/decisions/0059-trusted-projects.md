# 0059: Trusted projects run by themselves

**Date:** 2026-12-27 · **Status:** accepted

## Context

Claude Code in an editor starts on what you ask and reaches the internet after checking the
command. Big Pace waited for a setup and often a plan to be confirmed, and its agents' commands
were offline. For your own and your work projects that cost more than it protected.

## Choice

- A project has a switch, **Trust this project**. It is off until you turn it on.
- Its tasks start when added, and the app confirms the setup as suggested. The **Timeline** says so.
- It still waits for you: a Critical task, a risky area, an issue somebody else wrote, a
  question, a failure, a change to `.github/`, and a plan where the project says plans are to
  be approved.
- Its agents' commands may reach the internet: the agent names the sites in the call, and auto
  mode checks them with the command. A second managed settings file allows this, mounted over
  the first for those runs only.
- Looking things up is turned on with it.
- For every project, `git commit` is no longer refused. Commands can't write a task's git folder,
  so the rule only got in the way of scratch repositories.

## Why

- The sandbox stays, because it costs little: hardly any run was stopped by it. Waiting and
  being offline were what got in the way.
- The app's own check runs stay offline, so a passing check doesn't depend on a site.
- A list of allowed sites was the other way. It needs upkeep for every new library.

## Consequences

- Code from a trusted project can leave this PC through a command the check lets through.
- Your own issue is no longer treated as someone else's text. The app asks GitHub who wrote it.
- Where the app confirmed the setup and a change touches a risky path, it doesn't merge by itself.
- The sandbox has to be rebuilt once.
