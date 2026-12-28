# 0072: Agents use the app like a person

**Date:** 2026-12-28 · **Status:** accepted

## Context

`screenshot` takes one still picture ([0049](0049-agents-look-at-screens.md)). Whether a button
does anything, or a form saves, was judged from the code. The reviewer didn't look at all.

## Choice

- A project can say how its app is started and where it answers.
- `browse` (`scripts/sandbox/browse.js`) starts it, runs the agent's own Playwright script and
  takes pictures. Playwright's core library alone, pinned by version and checksum.
- The implementer tries its change. The reviewer tries each "Done when" item that shows on a
  screen, and names the pictures that show it. The app takes those out of the sandbox and shows
  them next to the item.
- **Try it** on the project's page runs the command once, as a task would.

## Why

- A script in a language models already write beats a command language of our own.
- It adds no reach: a script is one more program inside the command sandbox.
- A verdict with a picture can be checked by the person at a glance.

## Consequences

- Rebuild the sandbox once (`provision.sh`).
- The sandbox has no Unix sockets, so a dev server that needs them, Nuxt's among them, has to
  be replaced by a built app. Allowing them would open WSL's own sockets to commands.
- A picture is agent output: it is read inside a sandbox that holds only the task folder, has
  to be a PNG of at most 5 MB, and no more than 20 are kept for a task.
- Tasks of a project with this filled in use more of the plan.
- Web pages only.
