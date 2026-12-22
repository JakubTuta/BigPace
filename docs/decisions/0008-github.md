# 0008: How GitHub is used

**Date:** 2026-12-22 · **Status:** accepted

**Context.** Milestone 4: issues become tasks, and finished tasks become pull requests.

**Choices and why**

| Choice | Why |
|---|---|
| Only the Windows side talks to GitHub, with the user's `gh` and `git` logins | Agents and project code never see a credential |
| One interface (`Forge`) for everything that reaches GitHub | The whole PR flow is tested with a fake, without network or usage |
| The worker polls pull requests | No server or webhook to run on a PC behind a router. A minute's delay doesn't matter |
| Waiting for CI is its own state, outside the two agent slots | A slow CI run doesn't hold up other tasks |
| CI failures share the review rounds | One limit on how much a task can cost before a person looks |
| The inbox shows issues assigned to the user (their choice) | Quiet on a team repository |
| "Done when" from the issue's list, else the user writes it (their choice) | The reviewer's criteria come from a person, not from a model |
| Tasks from issues always wait for plan approval | The issue is someone else's text |
| Changes to `.github/` need approval before the push | A pushed workflow runs with the repository's secrets |
| References in written text are shown as code | An agent or an issue can't notify people or close other issues |
| Where nothing should behave differently, the tester still writes any tests asked for | Found in testing: a docs task asked for a test that the implementer may not write. Letting the implementer edit tests would weaken the gate |

**Consequences.** CI runs agent-written code before anyone has read it; plan approval, the review and the `.github/` rule limit that but don't remove it. Issue comments are not read. The app never rebases: conflicts are the user's to resolve.
