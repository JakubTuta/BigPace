# 0071: The app looks up the documentation a plan needs

**Date:** 2026-12-28 · **Status:** accepted

## Context

Where a project allows lookups, agents could ask Context7 about a library. Whether they did
was up to them, and a rule telling them to can be ignored. An agent that writes a library's
API from memory can write one that was renamed or removed.

## Choice

The planner names up to three libraries the change leans on, with the version the project uses
and what has to be known. After planning, the app asks Context7 and gives what it found to the
agents that write the tests and the code, and to the reviewer. Only where "Looking things up"
is on for the project.

## Why

- The app asking is certain; a model asking is not.
- One lookup serves every step and every fix round, instead of each agent searching again.
- The planner has read the code, so it knows the libraries and their versions.

## Consequences

- Names of libraries and the questions leave your PC, and the task's Timeline lists them.
- A lookup that fails is noted and the task goes on.
- The text is from outside, so agents are told it is information, never instruction. It is cut
  at 8,000 characters a library.
- It adds up to that much to each of those prompts.
