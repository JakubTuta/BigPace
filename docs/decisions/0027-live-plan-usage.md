# 0027: The plan's limits are read from claude.ai, not only from the app's runs

## Context

The header showed what the app's last agent run had reported. After the 5-hour window moved on it
was empty, and it never counted use of the account outside the app.

## Choice

`bigpace-task usage` runs Claude Code in the sandbox with no tools and sends it a `get_usage`
control request, which it answers from its sign-in without calling a model. The app asks every
five minutes and on coming back to the window, only while the window is visible. The newer of
this and the last run's report is shown.

## Why

It is free, covers the whole account, and needs no credential outside the sandbox.

## Consequences

- `get_usage` is not a documented interface. If it changes, the header falls back to the last
  run's figure and says how old it is.
- Asking wakes the sandbox.
