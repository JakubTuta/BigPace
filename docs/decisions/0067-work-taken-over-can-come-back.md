# 0067: Work taken over can come back

**Date:** 2026-12-28 · **Status:** accepted

## Context

A task that was taken over ended there ([0054](0054-you-can-take-a-task-over.md)). Whatever was
then written by hand, or with Claude Code, got no checks and no review from the app, and the
pull request was made by hand too.

## Choice

A taken-over task can be checked and reviewed again. The app makes its folder afresh from the
branch as it is in your repository, runs the project's checks on it and has the reviewer read
the whole change. It then finishes as the task says.

| What happens | Then |
|---|---|
| Checks pass | Review |
| Checks fail | The implementer gets the output, on top of your commits |
| The review finds something | A fix round, as for any task |

## Why

The back-and-forth of working by hand and the app's judging are each good at what the other
isn't. Only committed work is taken: the app never reads your working folder.

## Consequences

- The agents commit on top of your commits. While the branch is checked out, they can't write
  to it, and the app asks you to switch.
- Where you merged the base branch into yours, what it brought is left out of the review.
- Comments already on the pull request count as answered.
