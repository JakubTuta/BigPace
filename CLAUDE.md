# Big Pace

A personal Windows app that takes coding tasks (local or GitHub Issues), has Claude agents plan, test, implement and review them, and ends in a pull request. Rust engine, Tauri 2 shell, React + TypeScript UI.

**Status:** Milestones 0 (spike), 1 (WSL2 sandbox), 2 (one task from the CLI), 3 (dependable) and 4 (GitHub: issues, pull requests, CI, finish options) done. Milestone 5 (desktop app, with first-run setup, queues and the project pages) built. The user runs the checkpoint in `docs/architecture.md` (about five real tasks, then tune) alongside. Meeting notes (the Notes page), following and updating pull requests, and review drafts are built.

## Read first
- `docs/architecture.md`: the decisions.
- `docs/spike-results.md`: how headless Claude Code behaves. Check it before touching how agents are launched.
- `docs/sandbox.md`: how the sandbox is built and what the engine must respect.

`README.md` is for people new to the app: keep it short, and put detail in `docs/guide.md`, `docs/cli.md` or `docs/development.md`.

## Rules that don't change without the user agreeing
- Code decides task state and the next step. Models only do the work inside a step.
- Agents and checks run only inside the sandbox. Task files are untrusted: git on them only through `bigpace-git`.
- Agents never push or open PRs; the app does. Nothing merges to `main` unless the user chose that option.
- Agents are paid for the way the user chose in Settings: their claude.ai plan, or their API credits. The app moves to credits by itself only if the user ticked that. The API key stays in the sandbox, goes only to the `claude` process, and agents' commands and file tools never reach it.
- Don't loosen the agent launch flags in `docs/architecture.md`.
- No secrets and nothing about company code in this repository.

## How we work
- The user is the only author on git and GitHub. No `Co-Authored-By` lines, no "Generated with" lines, no session links, in commits, PRs, issues or comments.
- Claude Code working in this folder commits to `main` and pushes, unless the user asks for a branch.
- Big Pace also works on this repository, from its GitHub issues. That work comes as pull requests, which the user merges. Its agents don't commit or push: the app does.
- The app shell (`src-tauri`) builds only on Windows. In the Linux sandbox, check with `cargo test -p bigpace-engine -p bigpace` and the same for `clippy`; CI on Windows builds the rest. Say in your summary if you changed `src-tauri`.
- Small commits. `cargo fmt`, `cargo clippy --all-targets`, `cargo test` and, for UI changes, `npm run build` pass before each commit.
- Test engine logic with `FakeAgent`, not real Claude runs; real runs use the user's limit.
- Run `scripts/sandbox/verify.sh` after changing anything in `scripts/sandbox/` (see `docs/sandbox.md`).
- Record each important choice in `docs/decisions/` (short: context, choice, why, consequences).
- The user is learning best practices: explain the why, and ask when a decision is theirs.
- UI wording: "Needs you", "Done when", "When it's done".
- The app itself is the UI reference. Draft new screens or parts in the same style and show the user.
