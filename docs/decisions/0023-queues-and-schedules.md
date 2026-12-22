# 0023: Queues and scheduled starts

**Date:** 2026-12-23 · **Status:** accepted

**Context.** These were listed as "later" in [architecture.md](../architecture.md). Notes and dailies were then parked and the rest of the Tasks, Projects and Settings screens asked for, which includes both: the design draws them.

**Choices and why**

| Choice | Why |
|---|---|
| A held task stays *not started*; only the worker releases it, each time it looks | No new state in the state machine, and one place that starts things |
| A queue works on one task at a time. The next starts after the one before is merged (or its branch kept), or once it has a pull request | Chosen per queue, as in the spec |
| A task that needs you holds its queue | The next one would build on something unfinished |
| A stopped task pauses its queue until it is retried, or **Continue queue** takes it out. A setting turns the pause off | Stopping is often a sign that what follows shouldn't run yet |
| **Start now** takes a task out of its queue | It no longer keeps the queue's order, so it shouldn't hold the others |
| A time already past today means tomorrow. A time passed while the PC was off starts at the next launch | |
| "After next reset" uses the reset time of the last run, a minute later. Unknown: you pick a time | The app can't ask the plan for it without running an agent |
| Quitting asks first when something is queued or scheduled | Nothing starts while the app is closed |

**Not built.** The command line can't queue or schedule.

**Drafted, not in the design.** The line above a queue's tasks (name, when it moves on, paused, **Continue queue**) and the **Move up** and **Move down** buttons.
