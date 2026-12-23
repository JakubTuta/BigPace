# 0026: Every task is set up before anything is done about it

## Context

New task asked for size, plan first, rounds, "When it's done" and a start time before anyone had
looked at the code. Size is a property of the change, and tasks from other sources (GitHub now,
Jira or Linear later) don't come with these settings at all.

## Choice

- New task takes only project, title, description and "Done when".
- **Setup** is the first step of every task, run by hand. A read-only Sonnet agent reads the
  project and suggests size, whether to write a plan, whether to write tests first, a model for
  each phase, and "Done when" where a task has none.
- The task then **waits for me**. I can change everything but project, title and description,
  choose retries and "When it's done", and say when it starts.
- The agent never chooses "When it's done" or the number of rounds. They start from the project's
  and the app's defaults.
- A plan and its approval stay locked on for tasks from issues, critical tasks and risky areas,
  whatever the agent or the form says.
- Without a plan step no planner runs: what setup saw is what the implementer gets.

## Why

Code decides what runs; the model only suggests. A task's text may be someone else's, so it must
not be able to choose that its own change merges by itself or skips approval.

## Consequences

- One more agent run and one more confirmation per task. Tasks can't be queued unconfirmed.
- States: New, Setting up, Setup ready, Ready, then as before.
- Editing a confirmed task keeps its setup, unless it moves to another project.
- On the command line, `task approve` confirms the suggestion as it is.
