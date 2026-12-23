# Big Pace

Takes a coding task, written by you or taken from a GitHub issue, and has Claude agents plan it, write tests, implement and review it. The result is a pull request, or a branch in your repository. It runs on Windows with your claude.ai plan or pre-paid API credits; the agents work inside a WSL2 sandbox.

In the desktop app you can add projects and tasks in it, change the settings, follow each task, start a task from a GitHub issue, approve, answer, retry, pause and stop, and it does the work while it is open or in the tray. A new install starts with a short setup. See [the milestones](docs/architecture.md#8-milestones).

## Set up once

1. Install WSL2, Rust and git. For GitHub, also the [GitHub CLI](https://cli.github.com/), signed in with `gh auth login`.
2. Build the sandbox from Git Bash: `bash scripts/sandbox/provision.sh`
3. Sign Claude Code in inside it: `wsl -d bigpace --cd "~"`, then `claude auth login`
4. Build and check: `cargo build --release -p bigpace`, then `target\release\bigpace doctor`

The app walks a new install through the same checks: it shows what is missing with the command that fixes it, checks the sign-in, and offers to start at login and to add your first project.

## Use

```powershell
bigpace project add C:\path\to\repository      # shows the checks it found, asks you to confirm
bigpace task add --project repository --title "Add a length limit" --done-when "A slug is at most 40 characters"
bigpace task run 1                             # setup: suggests how to work on it, then waits
bigpace task approve 1                         # confirms that; stops again when the plan is ready
bigpace task approve 1                         # or: bigpace task changes 1 "keep the old signature"
bigpace task show 1                            # history and result
bigpace task remove 1                          # deletes its sandbox folder; the branch stays
bigpace stats                                  # rounds, time and plan usage, per task and role
```

### The app

Build it (see [Develop](#develop)) and start `target\release\Big Pace.exe`. On **Projects**, **Add project** takes a folder, shows the check commands it found for you to confirm, and lets you run each one once in the sandbox. **New task** (Ctrl+N) adds a task: project, title, description and "Done when".

**Run setup** on the task has an agent look at the project and suggest how to work on it: size, whether to write a plan, and a model for each phase. You change what you like, set how much effort each phase gets, choose the fix rounds, what happens when it's done and when it starts (now, in a queue, at a time or after your usage limit resets), and confirm. Nothing is written before that.

**A project** can also be added without a test command: either its first task sets tests up, and asks you to allow the command before using it, or its tasks run with no test gate, carry a warning and are never merged by the app on its own. **Ask scout** has an agent read the project and suggest the commands; you still confirm them. A project's page holds its branches, the paths where a change is risky, and **Remove project**, which leaves the folder and its branches alone.

**Tasks** can be edited until they start, duplicated, deleted once stopped, and searched (Ctrl+F); right-click a row for its actions. A task in a **queue** starts after the one before it has merged (drag to reorder). Queued and scheduled tasks start only while the app or `bigpace work` is running.

**Settings** holds what new tasks start with (plan approval, fix rounds, what happens when done, tasks at once), the risky areas that make a plan wait for you, start at login, a Ctrl+Shift+D shortcut for a new task from anywhere, and a system check. A project can choose its own on **Projects**, and a task at its setup.

**Paying.** Agents use your claude.ai plan, and at its limit tasks wait for the reset. To use API credits, create a key in the [Claude Console](https://platform.claude.com), buy credits there, and save the key under **Settings > Billing**. Then choose **API credits**, or stay on the plan and tick **Switch to API credits at the plan's limit**. The key stays in the sandbox, where agents' commands can't read it. The app shows what was spent, as Claude estimates it, and sets no limit of its own. After updating from an older version, rebuild the sandbox once with `bash scripts/sandbox/provision.sh`.

**Notes** helps with meetings. **Daily**, **Weekly** and **Monthly** write what was done, what is left and what holds work up, from your tasks, your commits and your pull requests. Haiku words it, so each note uses a little of your plan or API credits. A note is a Markdown file in `Documents\dev-notes` that you can edit and copy. Under **Settings > Notes** you can have them written by themselves at times you set, and choose another folder. If Windows keeps Documents in OneDrive, the notes are synced there.

**New issues**, under the tasks, holds the open GitHub issues assigned to you that aren't tasks yet. Choosing one opens New task filled in from it. The issue's text is shown but not editable; what you want to add goes in its own field. A task from an issue always shows you its plan first. Without a "Done when" list in the issue, setup suggests one. GitHub is asked every five minutes and when you come back to the window.

Closing the window hides it and the work goes on. The tray icon shows whether a task needs you, waits for the usage limit or is running, and Windows notifications tell you when that changes. Quit from the tray icon's menu. Starting the app again brings the open one forward.

### GitHub

A project whose `origin` is on GitHub gets pull requests.

```powershell
bigpace inbox                                  # open issues assigned to you that aren't tasks yet
bigpace task add --project repository --issue 12
bigpace task run 2                             # setup
bigpace task approve 2                         # confirms it; a task from an issue then shows you its plan
bigpace task approve 2                         # implements, opens the pull request, waits for CI
bigpace task changes 2 "..."                   # after reading the pull request, ask for changes
```

"Done when" is read from a list under a `Done when` or `Acceptance criteria` heading in the issue. Without one, write it on New task, give `--done-when`, or let setup suggest it. Only the issue's title and description are read, not its comments.

Comments people leave on the pull request show on the task in the app. Tick the ones to act on and choose **Send to agent**; agents get them as quotes, and nothing is sent by itself.

A CI failure goes back to the implementer with the log, using one of the three rounds. `bigpace work` notices when you merge.

Set what happens when a task is done in the app's Settings, for every project that doesn't choose, or with `--when-done` on `project add` or one task:

| Option | What happens |
|---|---|
| `pr` (default on GitHub) | Opens a pull request. You merge |
| `auto-merge` | GitHub merges once the required checks pass. Needs auto-merge allowed and required checks on the branch, and is not used for critical or risky tasks. Otherwise it stays yours to merge |
| `dev-branch` | The pull request goes into `dev/<you>`, and the app merges it once CI passes. You bring that branch to `main` when you like |
| `keep-branch` | No pull request |

**Before you use it on a shared repository:** CI runs on the agent's code, with whatever secrets your workflows give pull requests, before you have read it. The app stops and asks only when a change edits `.github/`.

While a task is running, or when it needs you, from any window:

| Command | What it does |
|---|---|
| `bigpace task answer 1 "..."` | Answers an agent's question, or one that came with a plan |
| `bigpace task pause 1` | Interrupts it. `task run 1` continues the agent's conversation |
| `bigpace task stop 1` | Ends it. Its work so far is kept, and `task run 1` picks it up again |
| `bigpace task run 1 --note "..."` | Tries a task that needs you again, with something to tell the agents |
| `bigpace work` | Works on every queued task, two at a time unless Settings says otherwise, and waits out usage limits |
| `bigpace work --watch` | The same, and stays running to pick up new tasks |

Only one window does the work at a time, the app included. A command in a second window queues the task for the first. If that window closes or the PC restarts, the next worker (the app, or `bigpace work`) continues where it was.

Settings, the task database and the run logs are in `%USERPROFILE%\.bigpace\`. Set `BIGPACE_HOME` to use another folder, for example to try something out. The task folders inside the sandbox are named by task number, so **don't keep tasks in two data folders at once**: they would overwrite each other's work.

## Languages and tools

Node 26 with npm, Python 3.12 with pip, and Rust 1.100.1 are built in. Anything else a project asks for is downloaded before its first task, then reused:

| Tool | Read from |
|---|---|
| Another Node version | `.nvmrc`, `.node-version`, `volta.node`, or `engines.node` naming one major version |
| pnpm, Yarn | `packageManager` in `package.json`, or the lock file |
| Another Python version | `.python-version`, or a `requires-python` that rules out 3.12 |
| uv, Poetry | their lock file |
| Another Rust toolchain | `rust-toolchain` or `rust-toolchain.toml` |

`bigpace project list` shows what each project will get. Check commands are chosen when a project is added, so **if you added one before this version, add it again**.

## Tests that need settings

If a project's tests read a file that git ignores, such as `.env.test`, name it on the **Projects** page under **Test environment file**. Each task gets a copy before anything runs, and it is never committed. Agents can read it, so it must hold test values only, never real secrets. Git has to ignore the file, or it is refused.

## Limits of this version

- Work happens only while the app (open or in the tray) or `bigpace work` is running. Quitting ends the running step; it continues next time.
- Waiting for a usage limit is tested with a fake agent only. The real limit hasn't been hit yet.
- Successful auto-merge is tested with a fake GitHub only: it needs a paid plan or a public repository.
- `dev/<you>` is created from `main` the first time and is not updated from it after that.
- A pull request that conflicts with its base is yours to resolve.
- Check commands are suggested from the project's GitHub Actions workflows, then from `package.json`, `Cargo.toml` or `pyproject.toml`. A CI command that needs variables, a subfolder or a shell chain is left out. Change them on the **Projects** page, or with `--setup`, `--test` and `--check`.
- Setting tests up adds packages through the project's setup command, which is the only step with network access. It is tested with a fake agent only, and so is **Ask scout**.
- No private package registries, git submodules or Git LFS.
- Only what is listed above can be installed: no system packages, other languages, or services such as a database or Docker.

## Develop

The desktop app needs Node: run `npm ci` once, then `npm run app` to work on it with live reload, or `npm run app:build` to build `target\release\Big Pace.exe`. Quit the app from the tray before building: Windows locks a running program.

`cargo fmt`, `cargo clippy --all-targets`, `cargo test` and `npm run build` need no sandbox and use none of your plan. `cargo test -- --ignored` and `scripts/sandbox/verify.sh` check the sandbox.
