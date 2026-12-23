# 0037: The plan is yours to turn off

The exceptions for critical tasks, newly found risk and merging were removed by
[0040](0040-what-you-chose-is-what-happens.md).

## Context

A plan and its approval were locked on for tasks from issues and for risky areas
([0018](0018-github-issues-in-the-app.md), [0026](0026-setup-step.md)), so even a very small task
could not skip them.

## Choice

- They start switched on for those tasks, and setup still can't switch them off.
- You can switch them off when you confirm the setup. Only a critical task keeps them.
- A planner that finds a risky area setup didn't name still waits for your approval.
- A risky area keeps a task from merging by itself, with a plan or without one.

## Why

The lock was there so that an agent reading someone else's text could not skip your look at it.
You confirm the setup having read the task, so the choice can be yours.

## Consequences

- With the plan off, an issue's text goes to the implementer without you seeing what an agent
  makes of it. The sandbox, the review and your merge still stand between it and your branch.
- Every task from an issue still starts with the plan on, so a small one takes two clicks to skip it.
