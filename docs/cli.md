# Command line

Projects and tasks can also be worked with from a terminal. The app and the command line share their data.

Some things only the app does, among them: removing a project; its risky paths, test environment file, own choices and connected tools; a new project from an idea; editing or duplicating a task; changing what setup suggests; queues and schedules; rules, settings and meeting notes.

Build it once, in the Big Pace folder:

```powershell
cargo build --release -p bigpace
```

The program is `target\release\bigpace.exe`. It is not put on your `PATH`: call it by its path, or add `target\release` to `PATH` yourself. The examples below write `bigpace`.

`bigpace doctor` checks that the sandbox is ready and signed in. `bigpace <command> --help` lists a command's options.

## A task, start to end

```powershell
bigpace project add C:\path\to\repository   # shows the checks it found, asks you to confirm
bigpace task add --project repository --title "Add a length limit" --done-when "A slug is at most 40 characters"
bigpace task run 1                          # setup: suggests how to work on it, then waits
bigpace task approve 1                      # confirms that; stops again when the plan is ready
bigpace task approve 1                      # or: bigpace task changes 1 "keep the old signature"
bigpace task show 1                         # history and result
bigpace task remove 1                       # deletes its sandbox folder; the branch stays
```

On a GitHub project the second `approve` implements, opens the pull request and waits for CI. `bigpace task add --project repository --issue 12` takes the task from an issue.

## Finish something you started

`--from` starts a task from a branch of yours instead of the project's base branch:

```powershell
bigpace task add --project repository --from half-done-limit --title "Finish the length limit" --done-when "A slug is at most 40 characters"
```

- **Your branch is never changed.** The work goes on a new branch that starts at your branch's last commit, and a pull request holds your commits and the agents'.
- **Only commits count.** Changes you haven't committed are not included.
- The branch is read when the task starts, so what you commit before that is included. It has to be a branch in your repository, not one that is only on GitHub.
- If checks already fail on your branch, the task goes on: the agents get the output, and the task gets a warning. "Merge when checks pass" then leaves the merge to you.
- If your own commits change files in `.github/`, you are asked before they are pushed.

## Projects

| Command | What it does |
|---|---|
| `bigpace project add <path>` | Adds a repository, or adds it again keeping your choices |
| `bigpace project list` | Projects, their commands and the tools they will get |
| `bigpace project trust <name>` | Tasks run without confirmations, and their commands may reach the internet; `--off` stops that |
| `bigpace project notes <name>` | Shows the notes the app keeps about a project; `--clear` empties them |
| `bigpace project suggestions <name>` | What would stop a mistake that happened again; `--add <number>` does it, `--dismiss <number>` drops it |
| `bigpace project lookup <name>` | Lets the project's agents search the web and read documentation; `--off` stops that |
| `bigpace project screen <name>` | How agents use its app on screen: `--start` and `--address` set it, `--try <file.png>` starts it once, `--off` stops it |

`project add` takes `--name`, `--base`, `--setup`, `--test`, `--check name=command`, `--when-done pr|auto-merge|dev-branch|keep-branch`, `--dev-branch` and `--yes`.

| Command | What it does |
|---|---|
| `bigpace instructions` | What you tell the agents of every project; with `--project <name>`, of one |
| `bigpace instructions --add "..."` | Adds a line; `--file <path>` replaces them all |

`task changes`, `task answer` and `task run --note` take `--remember`, which also tells the project's later tasks what you wrote.

## Tasks

| Command | What it does |
|---|---|
| `bigpace task add` | `--project`, then `--title` and `--done-when` (repeatable), or `--issue`. Also `--description`, `--when-done`, `--from <branch>` |
| `bigpace task list`, `task show <id>` | Where tasks are, and one in full |
| `bigpace task run <id>` | Sets up, starts, or tries again. `--note "..."` tells the agents something |
| `bigpace task approve <id>` | Confirms the setup, or approves the plan |
| `bigpace task skip-tests <id>` | Goes on without new tests, where the tester wrote none |
| `bigpace task changes <id> "..."` | A different plan, or a change to the pull request. `--tests` if the tests must change too |
| `bigpace task answer <id> "..."` | Answers an agent's question |
| `bigpace task update <id>` | Brings the pull request up to date with its base branch |
| `bigpace task pause <id>` | Interrupts it; `task run` continues the conversation |
| `bigpace task stop <id>` | Ends it, keeping the work; `task run` picks it up again |
| `bigpace task take-over <id>` | Puts the unfinished work of a task that isn't going on its branch in your repository, and ends the task |
| `bigpace task hand-off <id>` | Prints the task as one message to paste into Claude Code. Unfinished work is taken over first |
| `bigpace task look <id>` | Makes a copy of the branch with the task's changes not committed, and prints where it is |
| `bigpace task send-edits <id> ["…"]` | Sends what you edited in that copy to the agents, as a change request |
| `bigpace task check-back <id>` | Checks and reviews what you committed on a taken-over task's branch, and finishes it as the task says |
| `bigpace task remove <id>` | Forgets it and deletes its sandbox folder; a finished branch stays |

## Chat

| Command | What it does |
|---|---|
| `bigpace ask <project> "..."` | Starts a chat: an agent reads the base branch and answers. Nothing is changed. `--model` and `--effort` choose how |
| `bigpace ask <project> "..." --chat <number>` | Goes on with a chat |
| `bigpace ask <project> --list` | Its chats, the one last spoken in first |
| `bigpace ask <project> --delete <number>` | Forgets one |

Tasks a chat proposes are printed; start them in the app, or with `task add`.

## GitHub and reviews

| Command | What it does |
|---|---|
| `bigpace today` | All that waits for you, in every project: tasks, your pull requests, reviews and new issues |
| `bigpace inbox` | Open issues assigned to you that aren't tasks yet (`--project` for one) |
| `bigpace reviews` | Pull requests that ask for your review |
| `bigpace review <project> <number>` | Drafts a review and prints it. Nothing is posted. `--saved` prints the last draft |

## Measuring the reviewer

`bigpace bench review --label before` has the reviewer read changes whose mistakes you already know, through the same step a task goes through. `bigpace bench report --full` shows each review next to those mistakes; matching one with the other is yours to do. Use it before and after changing what the reviewer is told, with a new `--label`.

A case is a JSON file in `bench\cases` in the data folder. It stays on this PC:

```json
{
  "repo": "C:\\path\\to\\repository",
  "from": "the commit the change was made on",
  "to": "the commit that holds it",
  "checks": { "setup": "npm ci", "test": "npm test", "others": [] },
  "title": "What the task was",
  "done_when": ["What had to be true"],
  "mistakes": ["What a good review finds"]
}
```

`description`, `size` and `plan` are optional. The repository is copied, never changed. The bench has its own database and no project notes, and stops once it has used `--budget` points of the 5-hour window (25 unless said otherwise).

## Running the work

| Command | What it does |
|---|---|
| `bigpace work` | Works on every queued task and waits out usage limits |
| `bigpace work --watch` | The same, and stays running to pick up new tasks |
| `bigpace stats` | Rounds, time, tokens and plan usage, per task and role |

`work` runs two tasks at once unless Settings or `--parallel 1..4` says otherwise. Only one window does the work at a time, the app included: a command in a second window queues the task for the first. If that window closes or the PC restarts, the next worker continues where it was.

Set `BIGPACE_HOME` to keep data somewhere other than `%USERPROFILE%\.bigpace\`, and don't keep tasks in two data folders at once.
