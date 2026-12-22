# Dev Agent

Takes a coding task and has Claude agents plan it, write tests, implement and review it. The result is a branch in your repository. It runs on Windows with your claude.ai plan; the agents work inside a WSL2 sandbox.

So far it is a command-line tool that works on local repositories. GitHub issues, pull requests and the desktop app come next: see [the milestones](docs/architecture.md#7-milestones).

## Set up once

1. Install WSL2, Rust and git.
2. Build the sandbox from Git Bash: `bash scripts/sandbox/provision.sh`
3. Sign Claude Code in inside it: `wsl -d devagent --cd "~"`, then `claude auth login`
4. Build and check: `cargo build --release`, then `target\release\devagent doctor`

## Use

```powershell
devagent project add C:\path\to\repository      # shows the checks it found, asks you to confirm
devagent task add --project repository --title "Add a length limit" --done-when "A slug is at most 40 characters"
devagent task run 1                             # stops when the plan is ready
devagent task approve 1                         # or: devagent task changes 1 "keep the old signature"
devagent task show 1                            # history and result
devagent task remove 1                          # deletes its sandbox folder; the branch stays
```

While a task is running, or when it needs you, from any window:

| Command | What it does |
|---|---|
| `devagent task answer 1 "..."` | Answers an agent's question, or one that came with a plan |
| `devagent task pause 1` | Interrupts it. `task run 1` continues the agent's conversation |
| `devagent task stop 1` | Ends it. Its work so far is kept, and `task run 1` picks it up again |
| `devagent task run 1 --note "..."` | Tries a task that needs you again, with something to tell the agents |
| `devagent work` | Works on every queued task, two at a time, and waits out usage limits |
| `devagent work --watch` | The same, and stays running to pick up new tasks |

Only one window does the work at a time. A command in a second window queues the task for the first. If the window closes or the PC restarts, `devagent work` continues where it was.

Settings, the task database and the run logs are in `%USERPROFILE%\.devagents\`. Set `DEVAGENT_HOME` to use another folder, for example to try something out. The task folders inside the sandbox are named by task number, so **don't keep tasks in two data folders at once**: they would overwrite each other's work.

## Limits of this version

- Nothing runs in the background by itself: `devagent work --watch` has to be running. The desktop app will do this.
- Waiting for a usage limit is tested with a fake agent only. The real limit hasn't been hit yet.
- Check commands come from `package.json`, `Cargo.toml` or `pyproject.toml`, not yet from CI files. Override them with `--setup`, `--test` and `--check`.
- A project needs a working test command. Agents have no network, so the tester can't add a test framework.
- No git submodules.

## Develop

`cargo fmt`, `cargo clippy --all-targets` and `cargo test` need no sandbox and use none of your plan. `cargo test -- --ignored` and `scripts/sandbox/verify.sh` check the sandbox.
