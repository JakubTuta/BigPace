# 0040: What you chose is what happens

## Context

A critical task had its plan and approval locked on and could not be set to merge when checks
pass. A risky area kept a task from merging by itself, and a planner that found a new one stopped
for approval although approval was off. The person could not choose what they wanted for the work
that mattered most to them.

## Choice

- The plan, its approval and "When it's done" are the person's for every task.
- Size and risk set what a task starts with (plan and approval on) and are still shown, and written
  into the pull request. They don't change or overrule a choice.
- A plan that isn't to be approved is applied. A planner's question still waits for an answer.
- The app still leaves a merge to the person where what would have checked the change can't be
  relied on: the project has no tests, a test was missed, or how checks run was changed. A
  reviewer asking for changes does so too.

## Why

The person confirms the setup having read the task, and the sandbox, the checks and the review run
whatever the size. A rule that overrides a choice made knowingly only gets in the way. "Merge when
checks pass" still needs checks that mean something.

## Consequences

- A critical or risky change can reach the base branch without anyone reading it, where the person
  chose that. Undoing it is a revert.
- A task's size is suggested by an agent reading text that may be someone else's. It no longer
  holds a task back from anything.
- A project whose own setting is "Merge when checks pass" now keeps it for critical tasks, where
  setup used to change it to a pull request.
