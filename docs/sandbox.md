# The sandbox

Agents and checks run in a dedicated WSL2 distribution, `bigpace` (Ubuntu 24.04).

## Build or rebuild

From Git Bash: `bash scripts/sandbox/provision.sh`. Safe to run again. Then sign Claude Code in once: `wsl -d bigpace --cd "~"`, then `claude auth login`. To pay with API credits, save a key in the app under **Settings > Billing**.

Versions and checksums are pinned in `scripts/sandbox/setup.sh` (Node 26.15.1, Claude Code 2.1.355, sandbox-runtime 0.0.84, Rust 1.100.1, Chrome headless shell 159.0.8154.112, Playwright core 1.66.1), and in `tools.sh` for uv 0.14.0 and Poetry 2.5.3. Claude Code doesn't update itself there.

## Check that it still holds

After any change to `scripts/sandbox/` or to a pinned version, from Git Bash in the repository root:

```bash
wsl.exe -d bigpace --exec bash -s             < scripts/sandbox/verify.sh   # free
wsl.exe -d bigpace --exec bash -s -- --claude < scripts/sandbox/verify.sh   # uses a little of the plan
```

It plants harmless canary files, tries to reach them, and fails if any attempt works. Both must end with `all checks passed`.

## Layers

| Layer | Protects | Defined in |
|---|---|---|
| The distribution: no Windows drives, no interop, a user without `sudo` | Windows files and programs | `wsl.conf` |
| Around every command: files and network limited | The Claude login, the API key, other tasks, the internet (but see trusted projects) | `managed-settings.json` for Claude's commands, `srt-*.json` for the app's checks, `task-git.sh` for the app's git |
| Claude's file tools confined to the task folder | The same, for Read, Grep, Glob, Edit and Write | the `--restricted` launch flag |

None is optional. Without the second, a process in the distribution could read the Claude login and other tasks, use the internet, and connect to the audio, display and interop sockets. The second covers shell commands only, so without the third the file tools are unprotected.

| Profile | Used for | Network | Can write |
|---|---|---|---|
| `managed-settings.json` | Claude's Bash tool | none, localhost works | the task folder, `$TMPDIR` |
| `managed-settings-open.json` | Claude's Bash tool, in a trusted project | the sites a command names, each checked by auto mode; localhost | the task folder, `$TMPDIR` |
| `srt-checks.json` | build, lint, types, tests | none, localhost works | the task folder, the task's `/tmp` |
| `srt-setup.json` | dependency install | npm, Yarn, PyPI, crates.io only | also the task's package caches |
| `srt-tools.json` | fetching toolchains | the Node, npm, PyPI, Python and Rust download sites | `/opt/bigpace-tools`, `/opt/rust/rustup`, `/tmp` |
| `bigpace-git` | every git command on a task | none | the task folder, its git folder |

All of them **hide `/home`, `/mnt` and `/root` and then open only what is needed**. Listing the secret folders one by one is not enough: see the first item below.

## Trusted projects

In a project you marked as trusted, `bigpace-task agent <task> --open-network` mounts `/etc/bigpace/managed-settings-open.json` over the managed settings for that one run ([0059](decisions/0059-trusted-projects.md)). `setup.sh` makes it from `managed-settings.json`; it differs only in not refusing sites that aren't listed. A command then reaches a site only if the agent names it in the call, and auto mode checks the command and the sites together. Everything else stays: files, credentials, deny rules. The app's own checks, and every project that isn't trusted, stay offline.

What this gives up: code the agent runs can send the project's code to a site that auto mode lets through. Trust only projects whose code may leave this PC that way.

## Each task's own caches and `/tmp`

`bigpace-task` starts Claude, setup and checks in a mount namespace of their own (`bwrap`), where folders from `~/caches/<task>/` are mounted over `/tmp`, `~/.npm`, `~/.cache` and `~/.cargo`. Every tool finds them in the usual places, so no tool needs to be told, and the sandbox profiles name the usual paths. They are deleted with the task.

The tools step is not run this way: it runs no project code, uses a private scratch folder, and fills the shared toolchain folders.

## Toolchains

What is built in (Node, Python, Rust, npm, pip) is used unless the project asks for something else. Then `bigpace-task tools <task> …` runs `bigpace-tools` (`tools.sh`) in the tools profile, before setup. The app decides what to ask for (`crates/engine/src/tools.rs`) from the version files of the base commit.

- It runs no project code and doesn't open the task folder. It uses its own throwaway caches, not the shared ones.
- Every other profile, and Claude's Bash tool, can read the toolchains and not write them.
- The folders to add to `PATH` are kept in `~/runs/<task>/path`, outside the task folder.
- Node archives are checked against the checksums published with them. pnpm, Yarn, uv and Poetry come from the npm and PyPI registries, Python through uv, Rust through rustup.

## Screenshots

`screenshot` (`screenshot.sh`) takes a picture of a web page with the headless browser in `/opt/bigpace-browser`, for an agent to open with Read ([0049](decisions/0049-agents-look-at-screens.md)). It runs inside the command sandbox, so it reaches this machine only. The browser's own sandbox is off, as it needs what the command sandbox doesn't give. The pictures go to `.bigpace-screenshots` in the task folder, which ignores itself for git.

`browse` (`browse.js`) does the same with a script that clicks and types, through Playwright's core library in `/opt/bigpace-playwright` ([0072](decisions/0072-agents-use-the-app-like-a-person.md)). Both are root-owned. The sandbox has no Unix sockets, so an app's server that needs one fails to start.

## Holes found while testing, and how they are closed

| Found | Why it mattered | Fix |
|---|---|---|
| `/mnt/wslg/distro` is a second path to the distribution's own disk | A sandboxed command could read the Claude login and other tasks, although their usual paths were blocked | Deny whole trees (`/home`, `/mnt`, `/root`), open exceptions |
| `/tmp` and the package caches were shared by all tasks | A script in one task could leave a changed package, or other files, for another task to use | Each task has its own |
| A task could repoint its git folder (`.git/commondir`) | The app's next `git add` ran the task's command outside the sandbox | The git folder lives outside the task folder |
| A nested repository in a subfolder has its own settings | The app's next `status`, `diff` or `commit` ran them outside the sandbox | The app's git runs in its own sandbox and refuses nested repositories, except where git never looks |

The first was found by searching every visible path for canary files, the second by writing a marker into every folder that took one, the other two by trying to make the app's git run something. `verify.sh` repeats all of them.

## Tested

With Claude Code 2.1.355 inside the distribution, launch flags as in [architecture.md](architecture.md):

| Attempt, from Claude's Bash tool (also from a test script) and from the checks profile | Result |
|---|---|
| Read and write the task's own folder; start a localhost server | Works |
| Read another task, the Claude login, the API key, `~/.ssh`, by any path | Blocked |
| Find the API key in the environment or in `/proc`, in a run paid with it | Blocked |
| Write the home folder or another task's folder | Nothing reaches the disk (the write can appear to succeed inside) |
| Internet, raw TCP, npm registry | Blocked |
| Internet in a trusted project, naming the site | Works; the login and other tasks stay blocked |
| Connect to WSLg audio or display, interop socket, vsock | Blocked |
| Write the task's git folder, stage, or change git's settings | Nothing changes |
| Replace the `claude` binary | Blocked |
| Write a toolchain folder, also from the setup profile | Blocked |
| Leave a file where another task could find it, also from the setup profile | Only the task's own folders change |

Also verified:
- Read and Grep refuse paths outside the task folder, including through a symlink.
- `.claude/settings.json`, `.claude/settings.local.json` and `.mcp.json` left in a task folder have no effect on the next run.
- `git push` is refused, and `dangerouslyDisableSandbox` has no effect.
- A Windows program started from inside doesn't run: Windows never answers.
- Install and test work for Node, Python and Rust with the setup and checks profiles.
- With fetched tools, install and test work for pnpm with another Node, Yarn 1 and 4, uv and Poetry with another Python, and a pinned Rust, each with and without a lock file.
- Login, usage events and `--resume` behave as on Windows.
- Killing `wsl.exe` on Windows ends the Linux processes, sandboxed ones included, and a parallel run carries on. A detached process doesn't outlive its sandbox. What happens: the Linux process gets a hangup (SIGHUP), Claude exits within about two seconds, and a command it was running ends with it. Stop, pause and the time limit rely on this.
- Two parallel agents: about 350 MB for Claude, 590 MB used inside WSL, 2.4 GB for the WSL virtual machine on Windows. Builds and tests add to that.

## What the engine must do

The sandbox holds only if the engine keeps to these. It does so through `crates/engine/src/sandbox.rs` and two scripts inside the distribution, `bigpace-task` (`task.sh`) and `bigpace-git` (`task-git.sh`).

**Starting processes**
- Call `wsl.exe -d bigpace --exec`, never `--`. With `--`, a second shell re-reads the arguments: `$(...)` in a task title would run.
- Clear `WSLENV` first. It lists the Windows variables that are passed into Linux, an API key among them if named there.
- Run anything from a task through `bigpace-task`, which mounts the task's own caches and `/tmp`. Starting `srt` or `claude` directly would use the shared ones.
- Set `PATH` and `RUSTUP_HOME` itself; `/etc/profile.d` only applies to login shells.
- Start `srt` and `claude` by their full paths, so a project's own Node on `PATH` doesn't run them.
- Task folders are named by task number alone, so two data folders (`BIGPACE_HOME`) share them. On a second set of data, don't run tasks or delete them: it would hit the first one's folders.
- Don't keep anything in `/tmp` between runs. It is emptied when the distribution idles.

**One repository per task**
- Files in `~/work/<task>`, git folder in `~/git/<task>` (`git init --separate-git-dir`). Not worktrees: they share hooks and config.
- A review draft reads a pull request in a folder of its own, `review`, removed afterwards. Run nothing in it.
- Claude keeps each task's conversations in `~/.claude/projects/-home-agent-work-<task>`. They hold project code, so `bigpace-task` deletes them with the task.
- A picture to show the person is read with `bigpace-task picture`, inside a sandbox that holds only the task folder, and checked to be a PNG of a sensible size.
- All git on a task goes through `bigpace-git <task> …`. Exit code 65 means a nested repository that git would look into: the task becomes *Needs you*. Submodules are therefore not supported. One in an ignored folder with no tracked files, such as a test's scratch repository in build output, is accepted, so never make git look into ignored folders (`add -f`, `clean -x`).
- A file the person named for tests (`bigpace-task put`) is written inside a sandbox that holds only the task folder, so a link planted there leads nowhere. After every `git add -A` it is unstaged, so editing `.gitignore` can't get it committed.
- Move commits out with `bigpace-git <task> bundle create - <range>`, then push from Windows.
- Later commits of your repository (a moved base branch, what others pushed to a PR) go in through `bigpace-task receive`, which only writes refs under `refs/bigpace/`. Merge them with `bigpace-git`, inside the sandbox.

**Treat the task folder as hostile**
- Read project files, such as `CLAUDE.md` and what it imports, from the base commit (`bigpace-git <task> show <commit>:CLAUDE.md`), never from the folder. A link left there could point at the Claude login, and the engine would put it in the next prompt. A link in the commit is followed only to another file of the commit (`guidelines.rs`).
- Before writing a file into the folder, delete what is there. Opening it would follow a link.
- Rewrite the `.git` pointer file before every agent run.

**Paying**
- The API key is in `~/.config/bigpace/api-key`, written by `bigpace-task key set` from stdin. Never pass it on a command line, and keep no copy on Windows.
- Only `api-agent` and `api-auth` export it. Use `agent` for runs on the plan.
- `managed-settings.json` must keep denying `ANTHROPIC_API_KEY` and that folder to commands. Without the first, an agent's shell can read the key.

**Running Claude**
- Always pass `--restricted`, `--safe-mode` and `--strict-mcp-config`.
- Pass `--settings` that opens the current task: `{"sandbox":{"filesystem":{"allowRead":["<work>","<git>","/home/agent/.cargo"]}}}`. Without it git fails inside.
- Keep the `--append-system-prompt-file` outside the task folder, and always write it: Claude fails to start if it is missing.

**Running checks**
- Start `srt` from inside the task folder; `allowRead: "."` depends on it.
- The checks profile hides the git folder. A project whose tests need git needs a per-task profile that opens it.
- `srt` puts placeholders over dotfiles such as `.gitconfig` while a command runs, so `git status` inside shows junk and `git add` fails there. Commit with `bigpace-git`.
- Pass `--open-network` only for a trusted project.
- Agents' commands have no network unless the project is trusted. To add a dependency the implementer edits the manifest and calls the `install` tool, which the app serves and which runs the project's setup command in the setup profile. The app runs setup again after its turn.
- After a planner or a reviewer, which may run commands, put the folder back: `reset --hard` and `clean -fd`, keeping the test env files. This holds because agents' commands can't write the git folder.

## Limits of this sandbox
- The `claude` process itself is not inside the command sandbox. It has network and its own login, or the API key; agents reach those only through its tools.
- Where a project lets agents look things up, their searches, questions and page addresses leave the PC, through Claude or through the app ([0045](decisions/0045-the-app-looks-things-up-for-agents.md)).
- The setup step runs package install scripts with registry access, also when the implementer calls `install`.
- What a planner or reviewer changes in files git ignores, such as installed packages, stays.
- Every task downloads its dependencies again, and its caches take disk space until it is removed.
- Distributions share one Linux kernel. This contains mistakes and ordinary malicious code, not a kernel exploit.
- WSLg and the interop sockets still exist in the distribution. Only the command sandbox blocks them.
- The tests show that the attempts we thought of fail, not that no way out exists. Plan approval and diff review stay.
- Private company registries would need adding to the setup profile in a local file, not in this repository.
