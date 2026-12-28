# 0065: The reviewer is measured

**Date:** 2026-12-28 · **Status:** accepted

## Context

Six tasks and seven reviews had sent nothing back, though two of the changes had design
mistakes. Changing what the reviewer is told and hoping is no way to tell whether it helps.

## Choice

- `bigpace bench review` gives the reviewer changes whose mistakes are known, through the
  pipeline's own review step, and keeps what it said.
- Which finding is which known mistake is judged by whoever reads them.
- The cases, results and copies of the repositories are in the data folder, never here. The
  bench has its own database, so no project notes or instructions can give the answers away.
- It stops once it has used its share of the 5-hour window.

## Why

- Running the real step means an improvement to it is measured without copying it.
- A second agent to do the matching would cost more runs and add its own mistakes, for a
  handful of findings a person reads in a minute.

## Consequences

- A review costs 1 to 3 points of the 5-hour window, so the whole set can be run often.
- Reviews differ from run to run: one run of a case proves little.
- Cases from other repositories are held back from tuning, to check that a change helps
  elsewhere too.
