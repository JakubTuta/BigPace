# 0039: The integration branch is kept up to date

## Context

"Merge into my integration branch" made `dev/<you>` from the base branch the first time and never
brought anything from the base branch into it afterwards. Tasks started from older and older code.

## Choice

Each time such a task is prepared, GitHub merges the base branch into the integration branch
(`POST /repos/{owner}/{repo}/merges`), and the task starts from the result. On a conflict, or any
other refusal such as a protected branch, nothing is changed: the task starts from the integration
branch as it is and says so under what to check.

## Why

GitHub does the merge by itself, so it needs no sandbox, no local git and no agent. A task that
starts from slightly old code is still worth running, so a failed merge warns and doesn't stop it.

## Consequences

- Merge commits appear on the integration branch under your GitHub login.
- Conflicts are yours to resolve. Until you do, each such task warns again.
- The merge happens only when a task is prepared, so the branch can fall behind between tasks.
- The base branch gets nothing from this.
