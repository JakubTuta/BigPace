# 0033: Tests can change with a change request

## Context

A change asked of an open pull request went to the implementer, which may not change tests. A
request such as "also cover the empty case", or one that changes behaviour, could not be done: the
test edits were undone and the task carried on as if it had worked.

## Choice

- **Request changes** and **Send to agent** have a tick, **Tests need to change too** (`--tests` on
  the command line). With it the tester goes first, then the implementer.
- These tests may pass or fail at the start. The usual rule that new tests must fail doesn't apply.
- Without the tick, a change that only edited tests stops at *Needs you* and says so.

## Why

The separation between who writes tests and who writes code is what makes a passing check mean
something, so it stays. Only I know whether a request is about tests. A teammate may only want more
coverage of code that already works, so requiring a failing test would reject good work.

## Consequences

The tests of such a change are not proven to fail without it. The review is what looks at them.
