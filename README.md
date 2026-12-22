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

`task run` also retries a task that needs you, for example after a usage limit.

Settings, the task database and the run logs are in `%USERPROFILE%\.devagents\`. Set `DEVAGENT_HOME` to use another folder.

## Limits of this version

- One task at a time, and no pause or stop. After Ctrl+C, `task run` repeats the interrupted step.
- Check commands come from `package.json`, `Cargo.toml` or `pyproject.toml`, not yet from CI files. Override them with `--setup`, `--test` and `--check`.
- A project needs a working test command. Agents have no network, so the tester can't add a test framework.
- No git submodules.

## Develop

`cargo fmt`, `cargo clippy --all-targets` and `cargo test` need no sandbox and use none of your plan. `cargo test -- --ignored` and `scripts/sandbox/verify.sh` check the sandbox.
