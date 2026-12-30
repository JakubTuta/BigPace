# 0075: Warnings don't hold back the integration branch

**Date:** 2026-12-31 · **Status:** accepted

## Context

[0040](0040-what-you-chose-is-what-happens.md) says the app leaves a merge to the person where
the checks can't be relied on. The code does that for "Merge when checks pass" only, and the
docs read as if it did it for every merge.

## Choice

The code stays as it is and the docs say so. "Merge into my integration branch" merges once CI
passes, whatever the task's warnings. It is left to the person only where the pull request was
changed on GitHub or a reviewer asked for changes.

## Why

The integration branch isn't the base branch: the person decides when it goes there.

## Consequences

- A change with no tests, a missed test, edited check configuration or a risky path can reach the
  integration branch unread. Later tasks of that kind start from it.
- Read the warnings before bringing the integration branch to `main`.
