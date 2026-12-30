# Big Pace: architecture and decisions

**Status:** the desktop app is built, with GitHub follow-up, review drafts and meeting notes. Next: about five real tasks, tune, then daily use.
**Last updated:** 2026-12-31

## 1. Purpose

A personal Windows app that takes coding tasks from boards, puts Claude agents to work on them, and reviews and tests the result until it is good enough to merge. It runs in the background. I glance at it, deal with what needs me, add a task and leave.

**Version 1:** local tasks and GitHub Issues · queues and scheduled start · pull request follow-up · review drafts · meeting notes · Node/TypeScript, Python and Rust projects · claude.ai plan or API credits · company code allowed · WSL2 sandbox · auto-merge options.

**Later:** Jira or Linear, light theme.

**Out:** client presentations, running your apps for you (agents do start a web app to try a change), secrets vault, calendar integration, local models, parallel peer agents on one task.

## 2. How a task runs

Each agent step is its own `claude -p` process. Code decides what comes next.

| # | Step | Who | What the app enforces |
|---|---|---|---|
| 0 | Intake | Me | Local form or GitHub issue: project, title, description and "Done when". Issues wait in an inbox until I add them. Nothing runs by itself |
| 1 | Setup | Setup agent, then me | I start it. Read-only tools. Suggests size, plan or not, tests first, a model per phase, and "Done when" where there is none. I confirm or change it, choose effort, rounds, "When it's done" and when it starts ([0026](decisions/0026-setup-step.md)). In a trusted project the app starts it and confirms the suggestion itself ([0059](decisions/0059-trusted-projects.md)) |
| 2 | Prepare | App | New repository from the latest base branch, or from a branch of mine, the toolchains the project pins, setup command, baseline check run. Already failing: ask me, or on a branch of mine warn and tell the agents ([0042](decisions/0042-a-task-can-start-from-your-branch.md)) |
| 3 | Plan | Planner. Always for Normal and Critical tasks, unless you said none ([0061](decisions/0061-design-is-planned-and-reviewed.md)) | Changes nothing: it may run commands, and the folder is put back. Returns structured data: steps, interfaces, risky areas, task type, test approach |
| 4 | Approve | Me | As I chose for the task. On to start with for GitHub issues, Critical tasks and risky areas, and otherwise per setting (on by default). In a trusted project only where the project says so, or the planner finds a risky area. A planner's question always waits |
| 5 | Tests | Tester, for a Critical task or one that sets tests up ([0060](decisions/0060-one-agent-writes-code-and-tests.md)) | Only test files may change (`git diff`). New tests must fail. The app commits them. Where behaviour mustn't change, they must pass instead |
| 6 | Implement | Implementer | Writes the tests with the change, unless a tester did. May install what it adds, through the project's setup command ([0057](decisions/0057-the-implementer-installs-what-it-adds.md)). After each round: restore a tester's test files, run all checks, and prove its own tests ([0060](decisions/0060-one-agent-writes-code-and-tests.md)). Failures go into the next round. Max 3 rounds |
| 7 | Review | Reviewer, its own session | Changes nothing: it may run commands, and the folder is put back. Verdict with evidence for each "Done when" item, findings by severity, design included ([0061](decisions/0061-design-is-planned-and-reviewed.md)). Blocking findings use a round, those about a tester's tests going to it first. Small ones in code are fixed once, without a round; the rest go in the PR text ([0058](decisions/0058-review-findings-go-to-whoever-can-fix-them.md)) |
| 8 | PR | App | Push, open PR with "Closes #n", watch CI. A CI failure uses a round, with the log. A change to `.github/` is pushed only after I allow it, one in my own commits included |
| 9 | Finish | Me or GitHub | Section 5. Task folder removed after merge |

- **What one step hands the next.** The plan names the files and lines that matter, which the app puts into the later prompts, and each agent's report goes to the next. The reviewer gets the files, not the planner's opinion of them ([0046](decisions/0046-agents-hand-on-what-they-read.md)). Its diff names every changed file, with whole patches up to 120,000 bytes.
- **A later round** of the implementer or the reviewer goes on with its conversation where that is recent and the model is the same ([0055](decisions/0055-a-later-round-goes-on-with-the-conversation.md)).
- **Projects without tests** run either with no test gate (a warning on every task, which holds back "Merge when checks pass") or with a first task that sets tests up and waits for me to allow the command ([0025](decisions/0025-project-tests-and-scout.md)).
- **Queues and scheduled start** hold a task back until the one before it has merged, or until a time ([0023](decisions/0023-queues-and-schedules.md)).
- **Changes to an open PR** go through steps 6 to 8 again. With **Tests need to change too**, the tester goes first, and its tests may pass or fail at the start ([0033](decisions/0033-tests-in-change-requests.md)). Without it, a change that only touched tests stops at *Needs you*.
- **Task types.** Tests-first suits features and bug fixes. For refactors, styling, docs and dependency updates no new tests are asked for, unless the planner says so. Existing tests must keep passing.
- **Rust.** Files in a `tests/` folder, files named `tests.rs` and files ending in `_test.rs` or `_tests.rs` are test files; where a task has a tester, only it changes them. Unit tests often live inside source files (`#[cfg(test)] mod tests { ... }`). They count as tests, and the reviewer proves them, as the app can't run them against the old code.
- **Flaky tests.** A failing check is run once more before it costs a round.
- **Disputed test.** An implementer can report that a tester's test is wrong. The tester looks again, and if the two still disagree the task needs me.
- **Request changes** on a task that kept its branch works on that branch again, on top of what I committed to it.
- **Take over** ends a task that isn't going and puts its unfinished work on a branch in my repository, to finish by hand ([0054](decisions/0054-you-can-take-a-task-over.md)). Once I have finished it, the app can check and review it and finish it the way the task says ([0067](decisions/0067-work-taken-over-can-come-back.md)).
- **States** are defined in `state.rs`.

### Models and effort by task size

The usual choice. Setup suggests a model for each phase, going by this, and I can change them per task. Setup itself runs on Sonnet. A model I set for a step in Settings replaces the usual one and the suggestion ([0053](decisions/0053-models-you-always-use.md)).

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

Six agents are no step of a task. The **memory** agent (Sonnet) rewrites a project's notes by itself. The others run once and on request: the **scout** (Haiku) suggests a project's check commands, the **notes** agent (Haiku) words a meeting note ([section 7](#7-meeting-notes)), the **review** agent (Opus, high effort) drafts your review of a teammate's pull request ([section 6](#6-reviews-you-owe)), the **chat** agent (the model and effort you choose) talks with you about a project and proposes tasks ([0063](decisions/0063-chats-that-end-in-tasks.md)), and the **new-project** agent (yours to choose too) turns an idea into a project's rules and first tasks ([0064](decisions/0064-new-projects-from-an-idea.md)).

## 3. Code layout

```
crates/engine/      all logic, no UI
  state.rs          pure function: (state, event) -> next state
  pipeline.rs       the steps above and their checks; pipeline/ has a file for each
  update.rs         merges into an open pull request what its base and branch got since
  bench.rs          measures the reviewer on changes whose mistakes are known
  publish.rs        keeps the branch, or opens the pull request and follows it
  takeover.rs       brings the unfinished work of a task to your repository
  handoff.rs        writes a task out as one message to paste into Claude Code
  lookover.rs       the copy of a change that is read in VS Code, and the edits sent back
  worker.rs         runs tasks (two at once unless set), waits out limits, passes on stop and pause
  commands.rs       what a person can do to a task; changes the database only
  actions.rs        the app's buttons, turned into commands
  overview.rs detail.rs tabs.rs   what the app shows: the list, and one task's card and tabs
                    (detail/: card, buttons, timeline)
  marks.rs          which parts of a task's page changed, for the "New" label
  notices.rs        what the tray and notifications say
  queue.rs          which queued or scheduled task starts next
  newtask.rs comments.rs inbox.rs   new tasks, pull request comments, issues
  projects.rs       adding, changing and removing projects; the scout (projects/)
  reviews.rs        drafts of reviews of teammates' pull requests
  chat.rs           chats about a project, and the tasks they propose
  activity.rs       what a running agent is doing, from its log
  memory.rs         the notes kept about each project, from one task to the next
  today.rs          what waits for you, across projects
  notes.rs          meeting notes: the facts, the files and when they are due (notes/)
  errand.rs         one agent run outside any task (scout, notes, review)
  newproject.rs     a new project from an idea
  rules.rs skills.rs  rules and skills kept in the app, and the project's own skills
  format.rs         the project's formatter, run on what agents write
  screen.rs         using a project's app on screen
  envfile.rs tools.rs  the test env file, and the toolchains a project asks for
  stats.rs          what each agent run used
  runtime.rs        puts the engine together for the app and the command line
  github.rs         everything that reaches GitHub, through `gh` and `git`; tests fake it (github/)
  billing.rs settings.rs system.rs   what pays, the app's settings, the system check
  claude.rs         runs Claude and checks each run; agent.rs is the interface tests fake
  sandbox.rs        the only way to reach task files (bigpace-task, bigpace-git)
  lookup.rs         the documentation tools the app serves to agents
  mcp.rs            connected servers, and how tools are served to agents
  reading.rs        the files one agent hands to the next
  diff.rs           the diff a reviewer is shown
  install.rs        the tool that installs what an implementer adds
  guidelines.rs     the project's instructions, read as Claude Code reads them
  prompts.rs        what each agent is told, and the shape of its answer (prompts/)
  checks.rs ci.rs protect.rs git.rs models.rs process.rs task.rs
  store.rs          the database; store/ has a file for each kind of thing kept
crates/cli/         `bigpace`: drives the engine without screens, a file for each command group
scripts/sandbox/    builds and checks the WSL2 distribution
src-tauri/          thin shell: commands, tray, notifications; package.json is at the root
ui/                 React + TypeScript
  src/app/          the frame around every page, and what connects them
  src/<page>/       today, tasks, chat, projects, notes, settings, newTask, firstRun
  src/shared/       parts and hooks that more than one page uses
  src/api/ styles/  what is sent to Rust, and the look: a file for each page
```

| Choice | Why |
|---|---|
| State machine is a pure function | Every rule gets a fast test with no Claude and no tokens |
| `FakeAgent` | The whole pipeline runs in CI for free |
| SQLite with an append-only event table | Safe across crashes; gives the timeline now and work notes later |
| App commits after each step | Clean checkpoints to compare and restore |
| Ending `wsl.exe` ends the run | It hangs up the Linux side, so Claude and its commands stop ([sandbox.md](sandbox.md)). A Windows job object does the same if the app dies |
| One worker, holding a lock | Two processes can't run the same task. Other windows queue work through the database ([0007](decisions/0007-worker-and-commands.md)) |

**Data.** `bigpace.db` (projects, tasks, settings and review drafts) and `logs\` (agent runs, and `app.log` for errors the app meets) live in `%USERPROFILE%\.bigpace\` on Windows, and meeting notes in `Documents\dev-notes\` unless another folder is chosen. Task repositories, one per task, live inside the sandbox.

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
  --settings <opens this task's folders>   planner, tester, implementer, reviewer, chat
  --permission-mode auto                   planner, tester, implementer, reviewer, chat
  --json-schema <schema>                   every role
  --resume <session-id>                    when continuing
  --input-format stream-json               where the app serves tools
  --allowedTools <search and served tools> where the app serves tools
```

| Role | Tools |
|---|---|
| Setup, scout, review, memory, new-project | `Read,Grep,Glob` |
| Planner, reviewer, chat | `Read,Grep,Glob,Bash` ([0056](decisions/0056-the-planner-and-the-reviewer-run-commands.md)) |
| Tester, implementer | `Read,Grep,Glob,Edit,Write,Bash` |
| Notes | none |

`--safe-mode` and `--restricted` stop Claude Code loading `CLAUDE.md`, so the app reads the project's instructions and passes them itself: the files Claude Code would read, out of the base commit ([0044](decisions/0044-instructions-are-read-as-claude-code-reads-them.md)).

**Formatting** is code's job: where the untouched code passes the project's formatter check, the app runs the formatter after the tester and the implementer ([0052](decisions/0052-the-app-formats-what-agents-write.md)).

**Skills.** The project's `.claude/skills` and `.claude/commands` are listed in the instructions, and the app serves a tool that opens one, from the same commit ([0051](decisions/0051-the-app-serves-the-projects-skills.md)).

**The person's own instructions**, for all projects and for one, are kept by the app and passed the same way. Only the person adds to them ([0050](decisions/0050-your-own-instructions.md)).

**Rules and skills** the person keeps in the app go to the steps and projects each is for: one read always is part of the instructions, the others are listed and opened like a project's skills ([0070](decisions/0070-rules-and-skills-are-kept-in-the-app.md)).

**Notes about a project** are the app's: a Sonnet run with read-only tools rewrites them after a task ends, never from text others wrote, and every agent is given them ([0062](decisions/0062-the-app-keeps-notes-about-a-project.md)).

**Trusted projects.** Their agents' commands may reach the sites they name, checked by auto mode. No flag above changes: `bigpace-task` mounts a second managed settings file for those runs ([0059](decisions/0059-trusted-projects.md)).

**Dependencies.** The implementer's commands have no network unless the project is trusted. Where the project has a setup command, the app serves a tool that runs it, with package registries only ([0057](decisions/0057-the-implementer-installs-what-it-adds.md)).

**Looking things up** is off unless a project turns it on. Then planner, tester, implementer, reviewer, review and chat also get `WebSearch` and three documentation tools. The app serves those itself over the run's own input, so nothing in the sandbox needs network and no flag above changes. Only sites listed in Settings can be read ([0045](decisions/0045-the-app-looks-things-up-for-agents.md)). After planning, the app also asks Context7 itself about the libraries the planner names, and gives the answers to the tester, the implementer and the reviewer ([0071](decisions/0071-the-app-looks-up-the-documentation-a-plan-needs.md)).

**Connected servers** are remote MCP servers the person added in Settings. The app is their client and serves the ticked tools of those a project turns on the same way, never one the server says changes something, and none to the review of a teammate's pull request ([0048](decisions/0048-connected-servers.md)).

**Screens.** The implementer can take a picture of a page its change shows on with `screenshot`, inside its command sandbox, and open it with Read ([0049](decisions/0049-agents-look-at-screens.md)). Where the project says how its app starts, the implementer and the reviewer drive it with `browse`, and the reviewer's pictures are shown next to the "Done when" items ([0072](decisions/0072-agents-use-the-app-like-a-person.md)).

### What the engine checks on every run

| From | Rule | If not |
|---|---|---|
| Start event | `apiKeySource` is `none` on the plan, `ANTHROPIC_API_KEY` on API credits; tools match the role; the sandbox is on; no MCP servers, or only the ones the app itself serves to this run | Kill, task *Blocked* |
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
- Pause, a question, a limit and a failed run keep the session. A resumed run that fails starts fresh next time. Stop and every other step change drop it.
- A later round of the implementer or reviewer continues its last finished session, if the model is the same and it ended under 50 minutes ago.
- What the person says (answers, retry notes, plan changes) stays on the task, and every later agent is told, the reviewer included.

### What the permission rules can and can't do
- **File tools** are confined to the task folder by `--restricted`, for reading and writing.
- **Shell commands** are checked against the deny rules: `git push`, `gh`, `.env` and other secret files, and named folders such as `~/.ssh` and the app's database and settings.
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
| Merge when checks pass | `gh pr merge --auto` where the repo allows it and has required checks; otherwise the app merges once CI passes. Not where the checks can't be relied on: no tests, a missed test, checks that already failed on my own branch, or a change to how checks run ([0040](decisions/0040-what-you-chose-is-what-happens.md)). A risky path holds it back only where the app confirmed the setup ([0059](decisions/0059-trusted-projects.md)) |
| Merge into `dev/<me>` | PR targets that branch; the app merges once checks pass, whatever the task's warnings ([0075](decisions/0075-warnings-do-not-hold-the-integration-branch.md)) |
| Keep branch, no PR | Always available |

- The app pushes from Windows with my `git` and `gh` logins. It never forces a push.
- When the app merges, into the base or into `dev/<me>`, it merges only the commit it pushed after review, only if the PR still targets that branch, and never over a reviewer's request for changes. It has to be running.
- Text that agents or issues wrote can't mention anyone or close an issue: such references are shown as code.
- A PR task starts from GitHub's copy of the base branch, not the local one. One that starts from a branch of mine takes that branch as it is on this PC, and never writes to it.

Commits and PRs made by the app carry my authorship only, with no AI co-author or "generated with" lines.

**Intake from GitHub.** The inbox shows open issues assigned to me. "Done when" comes from the issue's list under that heading or "Acceptance criteria"; without one I write it.

Set as app default, per project or per task. Teammates' PR comments get a **Send to agent** button and are never sent automatically.

### Following an open pull request

The worker looks about once a minute. While CI runs, a failure costs a round. A pull request that waits for you is labelled with what stands out, most pressing first: conflicts, failing CI, commits somebody else pushed, changes requested, new comments, approved ([0032](decisions/0032-following-and-updating-pull-requests.md)).

**Update** (`update.rs`) merges, inside the sandbox, what the PR branch and then the base branch have got since. It never rebases or force-pushes. A clean merge is checked and reviewed like any change. Conflicts go to the implementer and end as one merge commit; a conflict in a test file is left to you. If somebody pushed to the branch, the app doesn't push over it: it asks for an Update.

GitHub's free plan has no protected branches or required reviewers on private repos.

## 6. Reviews you owe

Open PRs in my projects that request my review are listed on the Today page, under **Reviews for you** ([0034](decisions/0034-review-drafts.md)).

| | |
|---|---|
| Reading | The PR's commits are fetched and copied into a sandbox folder. Nothing of them is run |
| Agent | Read-only tools. Title, description and diff are passed as a quote |
| Instructions | The project's instructions as they were where the PR left the base branch, never the PR's own. Also my instructions, the rules for review and the notes about the project |
| Result | Summary, findings by file, questions. Kept in the database, marked when the PR has changed |
| Posting | None. I copy what I agree with |

## 7. Meeting notes

Daily, weekly and monthly notes on what was done, what is left and what holds work up ([0029](decisions/0029-meeting-notes.md)).

| | |
|---|---|
| Facts | Tasks, my commits, my pull requests. Code gives each a section |
| Wording | Haiku, no tools. Code places its lines and adds anything held up that it left out |
| Files | Markdown, one per kind and day, edited in the app. Mine are never overwritten without asking |
| When | When I ask, or at times I set. Only the app writes them, and only while it runs |

## 8. What's next

Built in order: a sandbox, one task from the command line, waiting and resume, GitHub, then the desktop app. Now: about five real tasks and tuning models, rounds and the parallel limit, then daily use on company repositories.

**Ideas, not decided:**
- Recurring tasks, such as weekly dependency updates (put off).
- Jira or Linear. A light theme.
- **Open in terminal** (resume an agent's session in its task folder): waits for my decision, as it opens a new way into task files.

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
- [ ] The app merging into `main` by itself, on a real repository
- [ ] A real agent resolving a merge conflict, and a real review draft (tested with stand-ins only)
- [ ] Review requests, review decisions and others' pushes against real GitHub (the parsing is tested on made-up answers)
