# 0073: Repeated mistakes become suggestions

**Date:** 2026-12-28 · **Status:** accepted

## Context

A project's notes warn agents of earlier mistakes. A note is advice: an agent can read it and
make the mistake anyway, and the next rewrite says the same thing again.

## Choice

- The run that rewrites the notes after a task may also suggest one thing, and only for a mistake
  the notes it was given already warned of.
- A **check** where a tool can catch it. Added, it becomes a task that goes through the usual
  pipeline.
- A **rule** where none can. Added, it is an "Always" rule for that project, under **Rules and
  skills**.
- The person adds or dismisses it. An answered one is kept, so that it isn't suggested again.
  At most five wait at once.

## Why

- A failing check can't be read past, and costs no words in any prompt. So it comes first.
- The suggestion is written by an agent from what agents did, so nothing is done with it until
  the person has read it.
- The notes run already has the old notes beside what went wrong, so it costs no extra run.

## Consequences

- "Already warned of" is the model's judgement; a wrong suggestion costs one **Dismiss**.
- A project's first notes, and a task with nothing to teach, suggest nothing.
