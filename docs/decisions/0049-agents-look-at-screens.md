# 0049: Agents can look at the screens they change

**Date:** 2026-12-24 · **Status:** accepted

## Context

An agent that changes a page judged it by reading code and running tests. Layout that is wrong
on screen passes both.

## Choice

- The sandbox holds Chrome's headless shell, pinned by version and checksum, owned by root.
- `screenshot <address or file> [name]` (`scripts/sandbox/screenshot.sh`) saves a picture in the
  task folder, which the agent opens with Read. `--serve` starts the app for the picture and
  stops it afterwards, since each command has a network of its own.
- The implementer is told to look where its change shows on a screen.
- The pictures' folder ignores itself for git, so none is ever committed.

## Why

One command with no packages of the project's own works for any web UI. A browser that agents
drive (clicks, typing) would be a tool server with much more to check, and can come later.

## Consequences

- The sandbox takes about 300 MB more; rebuild it with `provision.sh`.
- The browser runs without its own sandbox: the one around every command is the protection, and
  only this machine can be reached from inside it.
- A window that isn't a web page (a desktop or phone app) can't be looked at this way.
