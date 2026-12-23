# 0039: Tests can be skipped where the tester wrote none

## Context

A task whose tester wrote no test stopped with "The tester wrote no tests", and the only way on
was to run the tester again. Some changes need no new test, so such a task could not finish.

## Choice

- A tester that writes no test says why, and whether that is expected for this change.
- The task still stops and shows both. "Skip tests" goes on to the implementer. It is the main
  button where the tester calls it expected, and the second one where it doesn't.
- Where a test was missed (not expected, or the project has no tests at all), skipping marks the
  task with a warning. The pull request says so and the app doesn't merge it by itself.

## Why

The agent gives its view and the person decides: an agent's "no test needed" never moves a task by
itself, and a task's text may be anyone's. A warning on every skip would stop "Merge when checks
pass" for changes that have nothing to test.

## Consequences

- The tester is not offered again after a skip, until tests are asked for with a change.
- "New tests pass before any change" and "New tests fail" have no skip: there the tester did write
  tests.
