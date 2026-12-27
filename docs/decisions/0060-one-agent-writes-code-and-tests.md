# 0060: One agent writes the code and the tests

**Date:** 2026-12-27 · **Status:** accepted

## Context

A tester wrote tests before an implementer who couldn't change them. In the first six real
tasks that split caused most of the unplanned stops. The tester also couldn't write tests that
sit inside a source file, as most of this project's do.

## Choice

- For a Small or Normal task the implementer writes the tests with the change.
- A Critical task, and a task that sets tests up, keep a tester of their own. A test its
  implementer disputes goes back to the tester once before you are asked.
- The app proves what it can, by running the test command:
  - **Tests exist** where the plan calls for new behaviour. If not, the implementer is sent back
    once, or says why none are needed.
  - **New tests fail without the change.** The app puts the old code back under them. If they
    pass, the implementer is sent back once. Only where the task starts from the base branch.
  - **Old tests weren't loosened.** Changed test files are run as they were, on the new code.
- What stays unproven is a warning, `tests: ...`. The reviewer is told of it, and the app
  doesn't merge the change by itself.
- Tests inside a source file can't be tried without the code. The reviewer does that, by
  breaking the code and seeing them fail.

## Why

- The split kept an agent from changing a test to fit its code. Running the tests against the
  old code checks the same thing without a second agent or a test it can't fix.
- A warning, and not a stop, for what the app can't judge: a changed test may be what the task
  asked for.

## Consequences

- One agent run less for most tasks, and two or three test runs more.
- A Rust test module in a source file is trusted as far as the reviewer proves it.
- "The implementer never writes tests" holds only for Critical tasks now. It replaces that part
  of [0058](0058-review-findings-go-to-whoever-can-fix-them.md) for the others.
