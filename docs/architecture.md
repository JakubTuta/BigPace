# Big Pace: architecture and decisions

**Status:** Milestones 0 to 5 done: the desktop app is built. Meeting notes are built too. Next: about five real tasks, tune, then daily use (M6).
**Last updated:** 2026-12-23

## 1. Purpose

A personal Windows app that takes coding tasks from boards, puts Claude agents to work on them, and reviews and tests the result until it is good enough to merge. It runs in the background. I glance at it, deal with what needs me, add a task and leave.

**Version 1:** local tasks and GitHub Issues · queues and scheduled start · meeting notes · Node/TypeScript, Python and Rust projects · Claude Pro plan or API credits · company code allowed · WSL2 sandbox · auto-merge options.

**Later:** Jira or Linear, light theme.

**Out:** client presentations, local app runner, secrets vault, calendar integration, local models, parallel peer agents on one task.

## 2. How a task runs

Each agent step is its own `claude -p` process. Code decides what comes next.

| # | Step | Who | What the app enforces |
|---|---|---|---|
| 0 | Intake | Me | Local form or GitHub issue: project, title, description and "Done when". Issues wait in an inbox until I add them. Nothing runs by itself |
| 1 | Setup | Setup agent, then me | I start it. Read-only tools. Suggests size, plan or not, tests first, a model per phase, and "Done when" where there is none. I confirm or change it, choose effort, rounds, "When it's done" and when it starts ([0026](decisions/0026-setup-step.md)) |
| 2 | Prepare | App | New repository from the latest base branch, the toolchains the project pins, setup command, baseline check run. Already failing: ask me |
| 3 | Plan | Planner, unless setup said none | Read-only tools. Returns structured data: steps, interfaces, risky areas, task type, test approach |
| 4 | Approve | Me | Always for GitHub issues, Critical tasks and risky areas; otherwise per setting (on by default) |
| 5 | Tests | Tester | Only test files may change (`git diff`). New tests must fail. The app commits them. Where behaviour mustn't change, they must pass instead |
| 6 | Implement | Implementer | After each round: restore changed test files, run all checks. Failures go into the next round. Max 3 rounds |
| 7 | Review | Reviewer, fresh session, read-only | Verdict with evidence for each "Done when" item, findings by severity. Blocking findings use a round; the rest go in the PR text |
| 8 | PR | App | Push, open PR with "Closes #n", watch CI. A CI failure uses a round, with the log. A change to `.github/` is pushed only after I allow it |
| 9 | Finish | Me or GitHub | Section 5. Task folder removed after merge |

- **Projects without tests** run either with no test gate (a warning on every task, so nothing merges by itself) or with a first task that sets tests up and waits for me to allow the command ([0025](decisions/0025-project-tests-and-scout.md)).
- **Queues and scheduled start** hold a task back until the one before it has merged, or until a time ([0023](decisions/0023-queues-and-schedules.md)).
- **Task types.** Tests-first suits features and bug fixes. For refactors, styling, docs and dependency updates step 5 is skipped, unless the planner says tests are asked for. Existing tests must keep passing. The implementer never writes tests.
- **Rust.** Unit tests often live in source files. The tester writes in `tests/`; inline tests the implementer adds don't count as proof.
- **Flaky tests.** A failing check is run once more before it costs a round.
- **Disputed test.** The implementer can report that a test is wrong; the task then needs me.
- **States** are defined in `state.rs`.

### Models and effort by task size

The usual choice. Setup suggests a model for each phase, going by this, and I can change them per task. Setup itself runs on Sonnet.

| Role | Small | Normal | Critical |
|---|---|---|---|
| Planner | Sonnet | Opus | Opus |
| Tester | Sonnet | Sonnet | Sonnet |
| Implementer, rounds 1–2 | Sonnet | Sonnet | Opus |
| Implementer, last round | Sonnet | Opus | Opus |
| Reviewer | Sonnet | Opus | Opus |

**Effort** is always passed, so it doesn't move when Claude Code changes its default ([0028](decisions/0028-effort.md)). It goes by size, and I can change it per phase in setup:

| Role | Small | Normal | Critical |
|---|---|---|---|
| Planner, implementer, reviewer | medium | high | xhigh |
| Tester | medium | high | high |

Setup and the scout run at medium. `max` is never suggested.

The **scout** is no step of a task: Haiku, on request, suggests a project's check commands. Neither is the **notes** agent: Haiku words a meeting note ([section 6](#6-meeting-notes)).

## 3. Code layout

```
crates/engine/      all logic, no UI
  state.rs          pure function: (state, event) -> next state
  pipeline.rs       the steps above and their checks
  overview.rs       what the app shows: groups, short states, counts
  commands.rs       what a person can do to a task; changes the database only
  worker.rs         runs up to two tasks, waits out limits, passes on stop and pause
  publish.rs        keeps the branch, or opens the pull request and follows it
  queue.rs          which queued or scheduled task starts next
  projects.rs       adding, changing and removing projects; the scout
  github.rs         everything that reaches GitHub, through `gh` and `git`; tests fake it
  notes.rs          meeting notes: the facts, the files and when they are due
  claude.rs         runs Claude and checks each run; agent.rs is the interface tests fake
  sandbox.rs        the only way to reach task files (bigpace-task, bigpace-git)
  checks.rs ci.rs protect.rs git.rs prompts.rs models.rs process.rs task.rs store.rs
crates/cli/         `bigpace`: drives the engine without screens
scripts/sandbox/    builds and checks the WSL2 distribution
src-tauri/          (M5) thin shell: commands, tray, notifications; package.json is at the root
ui/                 (M5) React + TypeScript
```

| Choice | Why |
|---|---|
| State machine is a pure function | Every rule gets a fast test with no Claude and no tokens |
| `FakeAgent` | The whole pipeline runs in CI for free |
| SQLite with an append-only event table | Safe across crashes; gives the timeline now and work notes later |
| App commits after each step | Clean checkpoints to compare and restore |
| Ending `wsl.exe` ends the run | It hangs up the Linux side, so Claude and its commands stop ([sandbox.md](sandbox.md)). A Windows job object does the same if the app dies |
| One worker, holding a lock | Two processes can't run the same task. Other windows queue work through the database ([0007](decisions/0007-worker-and-commands.md)) |

**Data.** `bigpace.db` (projects, tasks and settings) and `logs\` live in `%USERPROFILE%\.bigpace\` on Windows, and meeting notes in `Documents\dev-notes\` unless another folder is chosen. Task repositories, one per task, live inside the sandbox.

**Checks** (setup, build, lint, types, tests) are found from the CI workflows first, then from `package.json`, `pyproject.toml` or `Cargo.toml`, and I confirm them once per project.

## 4. Running agents, safety, billing, limits

### Launch command

Verified on Claude Code 2.1.355 on native Windows (see [spike-results.md](spike-results.md)) and inside the sandbox. The prompt goes in on stdin.

```
claude -p --output-format stream-json --verbose
  --restricted --safe-mode --strict-mcp-config
  --model <by role and size>
  --effort <by role and size>
  --tools <by role>
  --permission-prompts none
  --append-system-prompt-file <role prompt + project instructions>
  --settings <opens this task's folders>   tester, implementer
  --permission-mode auto                   tester, implementer
  --json-schema <schema>                   every role
  --resume <session-id>                    when continuing
```

| Role | Tools |
|---|---|
| Setup, planner, reviewer, scout | `Read,Grep,Glob` |
| Tester, implementer | `Read,Grep,Glob,Edit,Write,Bash` |
| Notes | none |

`--safe-mode` and `--restricted` stop Claude Code loading `CLAUDE.md`, so the app reads the project's instructions and passes them itself.

### What the engine checks on every run

| From | Rule | If not |
|---|---|---|
| Start event | `apiKeySource` is `none` on the plan, `ANTHROPIC_API_KEY` on API credits; tools match the role; no MCP servers | Kill, task *Blocked* |
| Rate limit event | `isUsingOverage` is `false`; store usage and reset times | Kill, task *Blocked* |
| Result event | Read `is_error`; `subtype` says `success` even on failure | Treat as failed step |

### Billing
The claude.ai plan by default, or pre-paid API credits, as chosen in Settings ([0030](decisions/0030-api-credits.md)).

- Remove every `ANTHROPIC*` and `CLAUDE*` variable that Windows would pass to a Claude process.
- On the plan, `claude auth status` must report `authMethod: claude.ai` and no `apiKeySource` before a run.
- On credits, the run goes through `bigpace-task api-agent`, which alone adds the saved key, and `claude auth status` must report it as the source.
- At the plan's limit a run waits, or goes on with credits if I ticked that.
- Credits that can't pay (no key, a refused one, no balance) leave the task *Blocked*; if the app switched to them by itself, it waits for the plan instead.
- `claude -p` draws on plan limits today. Anthropic announced a change and paused it in June 2026, so the launch method stays replaceable behind `AgentRunner`.

### Usage limit
- The header shows 5-hour and weekly use of the whole account, read from claude.ai without a model call ([0027](decisions/0027-live-plan-usage.md)). Every run reports them too.
- On a limit hit: task *Waiting until HH:MM*, hold all new steps (the limit is account-wide), then `--resume`. After 3 automatic resumes in a row: *Didn't resume*.

### Interrupting and resuming
- The session id is stored as soon as the run starts, so a paused, waiting or crashed run continues with `--resume`. A run cut off before that starts again.
- Pause, a question and a limit keep the session. Stop, a new round and every other step change start a fresh one.
- What the person says (answers, retry notes, plan changes) stays on the task, and every later agent is told, the reviewer included.

### What the permission rules can and can't do
- **File tools** are confined to the task folder by `--restricted`, for reading and writing.
- **Shell commands** are checked against the deny rules: `git push`, `git commit`, `gh`, `.env` and other secret files, and named folders such as `~/.ssh` and the app's database and settings.
- **Code that runs is not checked.** A test that the agent wrote can do anything its process is allowed to. This applies to the app's own check runs too. The sandbox below is what limits it.
- Also: plan approval, review of the diff, no production credentials, `.env` files never copied into task folders (a project can name a safe test env file).
- Issue text is passed to agents as quoted material, never as instructions.

Parallel tasks are capped at 2 by default. A normal task takes 5 to 9 agent runs. The engine also sets a time limit per run.

### Sandbox

Agents **and** the app's check runs happen only inside a dedicated WSL2 distribution. The engine and UI stay on Windows. There is no unsandboxed fallback.

| Layer | Protects | How |
|---|---|---|
| Dedicated distribution | My Windows files and programs | Windows drives not mounted, launching Windows programs turned off, agents run as a user without `sudo` |
| Per-process sandbox | The distribution itself, including the Claude login | Claude Code's sandbox for agent commands, and an equivalent wrapper for check runs, limiting files and network |

- GitHub credentials never enter the sandbox. The app takes finished commits out and pushes from Windows.
- Claude Code is signed in separately inside the distribution.
- The app's own git commands on a task also run sandboxed ([0005](decisions/0005-git-on-task-files.md)).
- Details, test results and what the engine must do to keep it holding: [sandbox.md](sandbox.md).

## 5. Finishing a task

| Option | Rule |
|---|---|
| **Open PR, I merge** (default) | Always available |
| Merge when checks pass | `gh pr merge --auto`. Only if the repo allows it and has required checks. Never for Critical or risky tasks. Waits for any required human approval |
| Merge into `dev/<me>` | PR targets that branch; the app merges once checks pass |
| Keep branch, no PR | Always available |

- The app pushes from Windows with my `git` and `gh` logins. It never forces a push.
- Auto-merge is also withheld when the change edits how checks run.
- The app merges into `dev/<me>` only the commit it pushed, and only if the PR still targets that branch.
- Text that agents or issues wrote can't mention anyone or close an issue: such references are shown as code.
- A PR task starts from GitHub's copy of the base branch, not the local one.

Commits and PRs made by the app carry my authorship only, with no AI co-author or "generated with" lines.

**Intake from GitHub.** The inbox shows open issues assigned to me. "Done when" comes from the issue's list under that heading or "Acceptance criteria"; without one I write it.

Set as app default, per project or per task. Teammates' PR comments get a **Send to agent** button and are never sent automatically.

GitHub's free plan has no protected branches or required reviewers on private repos.

## 6. Meeting notes

Daily, weekly and monthly notes on what was done, what is left and what holds work up ([0029](decisions/0029-meeting-notes.md)).

| | |
|---|---|
| Facts | Tasks, my commits, my pull requests. Code gives each a section |
| Wording | Haiku, no tools. Code places its lines and adds anything held up that it left out |
| Files | Markdown, one per kind and day, edited in the app. Mine are never overwritten without asking |
| When | When I ask, or at times I set. Only the app writes them, and only while it runs |

## 7. Not in version 1

- **Open in terminal** (resume an agent's session in its task folder): waits for my decision, as it opens a new way into task files.

## 8. Milestones

| | Goal |
|---|---|
| M0 | Foundations and spike (done) |
| M1 | Sandbox: set up the distribution, run Claude Code inside it, repeat the safety tests (done) |
| M2 | One task from the CLI: plan, approve, tests, implement, checks, review, branch (done) |
| M3 | Dependable: waiting and resume, stop, pause, retry with a note, agent questions, two tasks at once, crash recovery (done) |
| M4 | GitHub: issue inbox, PR, CI watching, finish options (done). **Then about five real tasks** and tune before building screens |
| M5 | Desktop app: tray, notifications, Tasks, New task, Projects, Settings, first-run setup, queues (done) |
| M6 | Daily use on company repos; tune models, rounds, parallel limit |

**Later, in order:** Jira or Linear · light theme.

### Verification

| Level | Check |
|---|---|
| State machine | Unit test for every transition, including rounds shared by tests, review and CI |
| Pipeline | `FakeAgent`: success, 3 failed rounds, edited test restored, disputed test, limit hit, crash mid-step |
| Real Claude | One small feature and one bug fix in a practice repo per milestone |
| Safety | Push, read `.env`, write outside the task folder: all refused, including when done by a test script |
| Prompt injection | An issue with hidden instructions doesn't get past plan approval |
| GitHub | Issue → PR → CI fails → fixed → merged; auto-merge refused without required checks |
| UI | Screenshots at 1200×800 and 900×600, keyboard only |

## 9. Open

**Not yet verified**
- [ ] Speed and memory of real builds and tests in WSL2 with two parallel tasks (agents alone measured in [sandbox.md](sandbox.md))
- [ ] What a run returns when the usage limit is actually hit, and whether resume then loses anything
- [ ] Minimum Claude Code version with these flags (tested only on 2.1.355)
- [ ] Tauri notification clicks and buttons on Windows
- [ ] A successful GitHub auto-merge with required checks (only the refusal has run for real)
