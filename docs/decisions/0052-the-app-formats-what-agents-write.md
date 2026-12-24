# 0052: The app formats what agents write

**Date:** 2026-12-24 · **Status:** accepted

## Context

Projects expect their formatter to have been run. A format check was among a task's checks only
where the project's CI or scripts named one, and otherwise the change failed CI or arrived
unformatted.

## Choice

- At the start of a task the app looks for the project's formatter: its "format" check, or else
  Cargo (`cargo fmt`), Prettier, Biome, Ruff, Black or `format` scripts in the files of the
  base commit.
- It is used only if its check passes on the untouched code. The Timeline says which.
- The app then runs it after the tester and after the implementer, before the checks.

## Why

- **Code, not a prompt:** a command does it the same every time and costs no plan usage.
- **The check first:** a project that was never formatted must not get a change that reformats
  files nobody asked about.

## Consequences

- A formatter that isn't installed in the sandbox is left out, like code it wouldn't pass.
- Test files are formatted when the tester writes them; after that they are protected as before.
- While a merge is resolved nothing is formatted: it brings in what others wrote.
- Only formatters at the top of the repository are found.
