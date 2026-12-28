# 0047: Questions about a project

**Date:** 2026-12-24 · **Status:** replaced by [0063](0063-chats-that-end-in-tasks.md)

## Context

Much of what a developer wants from an agent is to know something: where it happens, what would
break, how a part works. That took a task, although nothing should change.

## Choice

- A question is one run outside any task, like a review draft: read-only tools, Opus at high
  effort, in a sandbox folder made from the base branch as it is in the local repository, removed
  afterwards. It is given the project's instructions from that commit, and may look things up
  where the project allows it.
- The answer is Markdown with the files it rests on, kept in the database with the project, the
  time, the commit and what was looked up.
- One question at a time, and each on its own: no follow-up in the same conversation.

## Why

The base branch is what "how does it work" is about. Uncommitted and unmerged work would make the
answer depend on the state of a folder. A follow-up would need a session kept alive for something
that is mostly asked once.

## Consequences

A question uses the plan like any run, and is refused at the usage limit instead of waiting.
