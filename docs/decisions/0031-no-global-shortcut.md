# 0031: No global shortcut

## Context

Ctrl+Shift+D opened New task from anywhere in Windows. It could be switched off in Settings and in
first-run setup. I don't use it.

## Choice

Remove the shortcut, its plugin, its setting and both switches. **Ctrl+N** in the window and **New
task** in the tray menu stay.

## Why

A shortcut taken system-wide can collide with other programs, and an unused feature still has to be
kept working and explained.

## Consequences

A settings file that still holds the old choice is read as before; the value is ignored.
