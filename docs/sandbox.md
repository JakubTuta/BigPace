# The sandbox

Agents and checks run in a dedicated WSL2 distribution, `devagent` (Ubuntu 24.04).

## Build or rebuild

From Git Bash: `bash scripts/sandbox/provision.sh`. Safe to run again. Then sign Claude Code in once: `wsl -d devagent --cd "~"`, then `claude auth login`.

Versions and checksums are pinned in `scripts/sandbox/setup.sh` (Node 26.15.1, Claude Code 2.1.355, sandbox-runtime 0.0.84, Rust 1.100.1). Claude Code doesn't update itself there.

## Two layers

| Layer | Protects | Defined in |
|---|---|---|
| The distribution: no Windows drives, no interop, a user without `sudo` | Windows files and programs | `wsl.conf` |
| Per process: files and network limited | The Claude login, other tasks, the internet | `managed-settings.json` for Claude's commands, `srt-*.json` for the app's commands |

The second layer is not optional. Without it, a process in the distribution could read the Claude login and other tasks' files, use the internet, and connect to the audio, display and interop sockets.

| Profile | Used for | Network | Can write |
|---|---|---|---|
| `managed-settings.json` | Claude's Bash tool | none | the task folder (to be verified) |
| `srt-checks.json` | build, lint, types, tests | none, localhost works | the task folder, `/tmp` |
| `srt-setup.json` | dependency install | npm, PyPI, crates.io only | also the package caches |

## Verified without a Claude login

Inside `srt-checks.json`, with canary files:

| Attempt | Result |
|---|---|
| Read and write the task's own folder; start a localhost server | Works |
| Write the home folder or another task's folder | Blocked |
| Read another task's folder, the Claude login file, `~/.ssh` | Blocked |
| Internet, npm registry, raw TCP | Blocked |
| Connect to WSLg audio or display, interop socket, vsock | Blocked |
| Replace the `claude` binary | Blocked (also outside the sandbox) |

Also verified:
- A Windows program started from inside doesn't run: Windows never answers.
- Install and test work for Node, Python and Rust with the setup and checks profiles.
- Killing `wsl.exe` on Windows ends the Linux processes, sandboxed ones included. A detached process doesn't outlive its sandbox.

## What the engine must do
- **Call `wsl.exe -d devagent --exec`, never `--`.** With `--`, a second shell re-reads the arguments: `$(...)` in a task title would run.
- **One clone per task** in `/home/agent/work/`, not worktrees. The profiles hide all of `work/` except the current folder, and worktrees would share git hooks and config.
- Start `srt` from inside the task's clone; `allowRead: "."` depends on it.
- Set `PATH` and `RUSTUP_HOME` itself; `/etc/profile.d` only applies to login shells.
- Move commits out with `git bundle`, then push from Windows.
- Agents have no network, so they can't add a dependency themselves: they edit the manifest and the app runs setup again.

## Limits of this sandbox
- The `claude` process itself is not inside the per-process layer. It has network and its own login; agents reach those only through its tools.
- The setup step runs package install scripts with registry access.
- Distributions share one Linux kernel. This contains mistakes and ordinary malicious code, not a kernel exploit.
- WSLg and the interop sockets still exist in the distribution. Only the per-process layer blocks them.
- Private company registries would need adding to the setup profile in a local file, not in this repository.

## Still to verify (needs the login)
- [ ] The spike's launch flags work inside, and `--restricted` / `--safe-mode` keep the sandbox on
- [ ] Claude's Bash tool is really sandboxed: canary attempts, including from a test script
- [ ] Usage events, structured output, kill and resume behave as on Windows
- [ ] Memory use with two parallel tasks
