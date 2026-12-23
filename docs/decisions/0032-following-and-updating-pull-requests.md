# 0032: Following and updating pull requests

## Context

Once a task had a pull request that waited for me, the app said nothing more until it was merged or
closed. A conflict, a failing check or a reviewer's answer I found on GitHub, and a conflict I had
to resolve by hand.

## Choice

- The once-a-minute look labels the task with what stands out: conflicts, failing CI, commits from
  someone else, changes requested, new comments, approved. A change of label notifies me.
- **Update** merges the branch on GitHub and then the base branch into the task, inside the sandbox.
  It never rebases or force-pushes. A clean merge is checked and reviewed like any change.
- The implementer resolves conflicts, and the result is one merge commit. A conflict in a test file
  is mine to resolve.
- If someone else pushed to the branch, the app doesn't push over it. It asks for an Update.
- It is a button, not automatic.

## Why

Merging keeps the history reviewers have already read, and needs no forced push. Code from the base
branch and from other people is untrusted like any other, so the merge happens where agents and
checks run. The implementer may not change tests, so it can't be the one to resolve a conflict in
them. Updating uses agent runs, so I decide when.

## Consequences

- The sandbox has one more command, `bigpace-task receive`, and has to be rebuilt once.
- Pull requests get merge commits.
- A CI change I had allowed is asked about again after an update.
- Not yet tried with a real agent resolving a real conflict.
