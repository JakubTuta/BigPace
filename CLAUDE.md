# Big Pace

A personal Windows app that takes coding tasks (local or GitHub Issues), has Claude agents plan, test, implement and review them, and ends in a pull request. Rust engine, Tauri 2 shell, React + TypeScript UI.

**Status:** Milestones 0 (spike), 1 (WSL2 sandbox), 2 (one task from the CLI), 3 (dependable) and 4 (GitHub: issues, pull requests, CI, finish options) done. Now: Milestone 5, the desktop app (the frame, task list, task details, actions, New task, the tray and notifications exist, and the app runs the worker; next Projects, Settings, first-run setup and GitHub issues in the app). The user runs the checkpoint in `docs/architecture.md` (about five real tasks, then tune) from the CLI alongside.

## Read first
- `docs/architecture.md`: the decisions. It wins over the design spec where they differ.
- `docs/spike-results.md`: how headless Claude Code behaves. Check it before touching how agents are launched.
- `docs/sandbox.md`: how the sandbox is built and what the engine must respect.
- `dev-agent-design/README.md`: UI reference, needed from Milestone 5. Local only (git-ignored), so a fresh clone or worktree won't have it. Don't edit that folder.

## Rules that don't change without the user agreeing
- Code decides task state and the next step. Models only do the work inside a step.
- Agents and checks run only inside the sandbox. Task files are untrusted: git on them only through `bigpace-git`.
- Agents never push or open PRs; the app does. Nothing merges to `main` unless the user chose that option.
- Agents run only on the user's claude.ai plan. Never pass an API key to an agent, never switch billing.
- Don't loosen the agent launch flags in `docs/architecture.md`.
- No secrets and nothing about company code in this repository.

## How we work
- The user is the only author on git and GitHub. No `Co-Authored-By` lines, no "Generated with" lines, no session links, in commits, PRs, issues or comments.
- Work directly on `main`: no feature branches or pull requests. Commit all work there and push. (This is about building Big Pace; the rule above on what the app may merge still applies.)
- Small commits. `cargo fmt`, `cargo clippy --all-targets`, `cargo test` and, for UI changes, `npm run build` pass before each commit.
- Test engine logic with `FakeAgent`, not real Claude runs; real runs use the user's limit.
- Run `scripts/sandbox/verify.sh` after changing anything in `scripts/sandbox/` (see `docs/sandbox.md`).
- Record each important choice in `docs/decisions/` (short: context, choice, why, consequences).
- The user is learning best practices: explain the why, and ask when a decision is theirs.
- UI wording: "Needs you", "Done when", "When it's done".
- For parts the design doesn't cover (its section 9), draft them in the same style and show the user.
