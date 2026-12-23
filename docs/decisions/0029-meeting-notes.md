# 0029: Meeting notes

## Context

I want help preparing for daily, weekly and monthly meetings: what was done, what is left and what
holds work up. This was parked until asked for. The first design had Markdown files written by
Sonnet from git history, pull requests and task events.

## Choice

- **Code gathers, the agent words.** Facts come from tasks, the person's commits in each project
  and their open and merged pull requests. Each fact has a section: done, left or held up. Haiku
  answers with lines that name the facts they cover; code places each line by those facts, adds
  any held up fact that no line covers, and writes the project and task numbers itself.
- **No tools.** The agent runs in an empty folder of the sandbox with no tools at all. Everything
  it works from is in its prompt, quoted as data.
- **One Markdown file per kind and day**, in `Documents\dev-notes` unless another folder is
  chosen. An automatic note never replaces a file; writing one again asks first; saving is refused
  if the file changed outside the app.
- **Manual or automatic.** Automatic is off at first. Daily goes by workdays, weekly by a weekday,
  monthly by a day from 1 to 28, each at its own time. A missed daily note is written later that
  day only; the others until the next one is due. Only the app writes them.
- A period always ends now: daily from the previous workday, weekly the last 7 days, monthly since
  the same day a month before.

## Why

A model decides only the wording. What counts as held up, and that nothing held up is dropped, is
code's job, the same as for task states. Titles, commit messages and summaries are written by
others, so the agent that reads them can do nothing but answer. Haiku is the smallest model, and
the facts are already sorted for it.

## Consequences

- Each note uses a little of the plan and waits out its usage limit.
- Work outside Big Pace that leaves no commit or pull request of yours isn't in a note.
- A commit whose subject is a task's title is taken to be that task's work and isn't listed again.
- Commits are read from the local repositories: what was never fetched isn't there.
- Where Windows keeps Documents in OneDrive, the notes are synced there.
- No notes command on the command line.
