# 0038: The task page is a card and tabs

## Context

The task page was one long column in which everything looked the same. Finding out whether the
task needed you, and what had changed, meant reading all of it.

## Choice

- A card on top says the state and holds what belongs to it: the buttons and a question.
- Everything else is in six tabs that are always there, in the order a task goes through them:
  Task, Setup, Plan, Results, Pull request, Timeline. Setup has a tab of its own, where what it
  suggests is read and changed; "Confirm and start" stays in the card. The engine decides what
  goes where (`detail.rs`, `tabs.rs`); the screen only draws it.
- A tab that has changed since you looked says "New". The store keeps a fingerprint of each part
  and when it last changed, and when you last opened each tab (`marks.rs`). It notes changes
  whenever a task is saved, except while your own action is being carried out.
- New content never switches the tab or moves what you are reading.

## Why

Noting changes where a task is saved covers the worker, the app and the CLI alike, so no step has
to remember to say that it changed something. A fingerprint, not the save itself, keeps a task that
is saved again with the same content from looking new.

## Consequences

- What a part's fingerprint covers is a list in `marks.rs`. A new part, or something new in one,
  has to be added there, or it never shows as new.
- Tasks from before this count as looked at.
- The timeline never says "New": it changes with everything.
