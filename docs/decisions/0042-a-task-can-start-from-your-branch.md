# 0042: A task can start from your branch

## Context

Every task started from the project's base branch. Work you had begun yourself could not be handed
over with "finish this" or "add tests to this".

## Choice

A task can name a local branch. Its own branch starts at that branch's last commit, and yours is
only read. The pull request goes where it would otherwise go, with your commits and the agents'.

- **What the agents changed** is counted from your last commit, by the test gate and the reviewer.
- **Checks that fail at the start** are a warning and don't stop the task. A setup command that
  fails still does.
- **What they printed** has a field of its own on the task, apart from the feedback, until the
  checks pass. The planner, the tester and the implementer's first round are given it; later rounds
  get what the round before them printed.
- **CI files in your own commits** need your approval before they are pushed, like the agents'.
- **After an update** of the pull request, the reviewer's diff starts from your last commit and the
  new base merged together (`git merge-tree`, git 2.43 or later in the sandbox).

## Why

- Unfinished work often fails its checks, and making them pass is part of what is asked for.
- Feedback is cleared after planning and after the tests are written. The implementer would never
  have seen what failed.
- Until a round passes, a disputed test puts the folder back to your code. If a failing round had
  dropped the report, the app would no longer know that the tests failed there from the start, and
  would stop the task over it every time.
- Files in `.github/` run with the repository's secrets once pushed. Your commits may never have
  been on GitHub, so everything the pull request adds is looked at, not only the agents' part.
- An update moves the task's base to the pull request's base branch, which doesn't have your
  commits. Compared with that alone, the reviewer would judge your work as the agents'.

## Consequences

- The warning means "Merge when checks pass" leaves the merge to you. That is deliberate: if tests
  already failed, new tests were never shown to fail first. Merging into the integration branch is
  not held back, as with any warning.
- Where the tests already failed, tests for a change that must not alter behaviour may fail too:
  that failure says nothing about the new ones.
- Changes you haven't committed are left out. The branch is read when the task starts, not when it
  is added.
- A branch deleted or renamed before the task starts stops it, with its name.
- Where git can't merge your last commit with the new base after an update, the reviewer gets your
  commits in the diff too.
