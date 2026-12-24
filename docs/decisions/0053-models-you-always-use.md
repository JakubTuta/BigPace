# 0053: A model you always use for a step

**Date:** 2026-12-24 · **Status:** accepted

## Context

Models were chosen by a task's size, and by what the setup step suggested. Wanting the stronger
model for every implementation meant changing each task.

## Choice

Settings holds an optional model for the planner, tester, implementer (every round) and
reviewer. Where one is set, it replaces the usual choice and the setup step's suggestion. It
can still be changed on a task. Unset is as before, and is the default.

## Why

The setup step is told to suggest the cheapest model that will do. A person's standing choice
about quality against plan usage must not be undone by it.

## Consequences

- Opus everywhere uses the plan's limits much faster.
- Tasks already set up keep the models they have.
