# 0034: Review drafts, never posted

## Context

Much of a working day is reviewing teammates' pull requests. The app already has a read-only
reviewer and a sandbox.

## Choice

- Open pull requests that request my review are listed under the new issues.
- **Draft a review** has an agent (Opus, high effort, read-only) read one and return a summary,
  findings by file and questions.
- **The app posts nothing.** I read the draft and copy what I agree with.
- None of the pull request's code is run: no setup, no checks.
- Its text is passed as a quote. The project's instructions are read from where it left the base
  branch.

## Why

A review carries my name, so I write what is said. The pull request's author controls its title,
description and files, so none of it may instruct the agent: a `CLAUDE.md` changed in the pull
request must not tell the reviewer to approve it. Not running anything means a hostile change can at
worst produce a bad draft.

## Consequences

- The review is from reading only: it can't say whether the tests pass. CI says that.
- A draft costs plan usage or API credits.
- The pull request's commits are kept in my repository under `refs/bigpace/pull/`.
- Text to copy has mentions and issue references written as code, so pasting it can't notify or
  close anything.
- Not yet tried against real GitHub or a real agent.
