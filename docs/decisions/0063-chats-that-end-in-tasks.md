# 0063: Chats that end in tasks

**Date:** 2026-12-28 · **Status:** accepted; replaces [0047](0047-questions-about-a-project.md)

## Context

Much work with Claude Code is talk: asking how something works, weighing ways to do it, then
saying "do it". Big Pace could answer one question and nothing after it, and writing the task
that followed was left to you.

## Choice

- A **Chat** page holds conversations, each about one project. You choose the model (Opus,
  Sonnet, Haiku or Fable) and the effort, and can change both between messages.
- Its agent reads, runs commands, looks things up and uses connected tools, as the project
  allows. It changes nothing: before each message its folder is set back to the newest commit of
  the base branch. A trusted project's chat reaches the internet as its tasks do.
- A chat keeps its sandbox folder, so a follow-up continues the same Claude conversation
  (`--resume`). Only the 5 chats last spoken in keep one. An older chat, or one whose
  conversation is gone, is told what was said.
- Work is **proposed, never started by the agent**: an answer can carry tasks with a description
  and "Done when". You start one, edit it in New task, or start them all in order, which puts
  them in a queue. They then go the usual way, confirmations included.
- A task in a queue keeps the place it was made in while its setup waits for you, and those
  behind it wait.
- Ordered tasks build on each other. Where the one before left a kept branch that the base
  branch doesn't have, the next starts from it, and its agents are told it is finished work.
- The project's setup command runs in a chat's folder when the folder is new or the base branch
  has moved, and what it installs stays between messages.
- Earlier questions became chats.

## Why

- The same conversation keeps what was read, so a follow-up is fast and needs no retelling.
- Proposals keep the rule that code, not a model, decides what happens next.
- One way to change code means the checks and the review apply to everything.

## Consequences

- A chat can't be asked to edit a file: it proposes a task.
- The first answer of a chat takes as long as installing does.
- Ordered tasks in a project that keeps branches make branches stacked on each other: merging
  the last brings in all.
- Stopping an answer ends it; nothing of it is kept but that you stopped it.
- A chat that is being answered when the app is closed gets no answer.
