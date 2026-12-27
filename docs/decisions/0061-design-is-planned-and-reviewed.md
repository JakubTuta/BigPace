# 0061: Design is planned and reviewed

**Date:** 2026-12-27 · **Status:** accepted

## Context

The same issue was built by Claude Code used directly and by Big Pace. Big Pace avoided two
bugs, but asked GitHub for one item at a time where one request was enough, and its review
didn't mention it. The task had no plan step. Another review found that two runs share a folder,
and left it because older code did the same.

## Choice

- Normal and Critical tasks always get a plan step, by Opus unless you chose another model for
  planning. You can still switch the plan off when you confirm the setup.
- The planner answers four questions: how often it runs and with how much data, what runs at
  the same time, what happens when something fails, and which existing part it should resemble.
- The reviewer checks the change against the same four. A real defect blocks, also where older
  code does the same. A test of how documentation is worded is a defect.

## Why

- These are what separates code that passes its tests from code you would have written.
- Planning took one to two minutes in the tasks that had it.

## Consequences

- One more Opus run for Normal tasks that setup would have sent straight to the change.
- More blocking findings, and with them sometimes one more round.
