# 0066: The reviewer tries to break each "Done when" item

**Date:** 2026-12-28 · **Status:** accepted

## Context

Measured on six changes with known mistakes ([0065](0065-the-reviewer-is-measured.md)), the
reviewer already sent back five. Where it fell short, it had judged an item met without trying
it on unusual input, or had called a real defect minor because it would seldom happen.

## Choice

The reviewer is told to try to make each item false before calling it met, with a short list of
where to look, and to grade a defect by what it does, not by how seldom it happens.

## Why

One run each, known mistakes that sent the change back:

| Changes | Before | After |
|---|---|---|
| Two versions of one feature, which the wording was written from | 1 of 5 | 4 of 5 |
| One from another repository, held back | 0 of 1 | 0 of 1 |

Every new blocking finding was true.

## Consequences

- The gain is shown only on changes the wording was written with in mind. On the held-back one
  nothing changed.
- A defect that hardly ever happens can now cost a fix round. One of the new blocking findings
  was of that kind.
- A review takes about as long and uses about as much of the plan as before.
