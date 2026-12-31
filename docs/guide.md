# Guide

How to use the app. To install it, see the [README](../README.md).

## Today

The app opens on **Today**: what waits for you, across all your projects.

| Part | What is in it | Choosing one |
|---|---|---|
| Needs you | Tasks that wait for you | Opens the task on the Tasks page |
| Your pull requests | Every open pull request of yours, also ones Big Pace didn't open, and what holds each up | Opens its task, or GitHub |
| Reviews for you | Pull requests that ask for your review | Opens it beside the list |
| New issues | Open issues assigned to you that aren't tasks yet | Fills in New task |

GitHub is read every five minutes and when you come back to the window. The command line shows the same with `bigpace today`.

## Projects

A project is a git repository on your computer. On **Projects**, **Add project** takes its folder and shows the commands it found to set it up, test it and check it. You confirm them. **Run once** tries one in the sandbox.

- **No test command?** Either the first task sets tests up and asks you to allow the command before it is used, or tasks run with no test gate. Those carry a warning: **Merge when checks pass** leaves the merge to you, but **Merge into my integration branch** still merges them.
- **Not sure of the commands?** **Ask scout** has an agent read the project and suggest them. You still confirm.
- **Branches:** which branch tasks start from, and your integration branch if you use one.
- **Risky paths:** a change there is pointed out to you. It holds back **Merge when checks pass** only where the app confirmed the setup itself, as in a [trusted project](#trusted-projects).
- **Only for this project:** what happens when a task is done, plan approval and fix rounds, where they differ from Settings.
- **Test environment file:** if tests read a file git ignores, such as `.env.test`, name it here. Each task gets a copy that is never committed. Agents can read it, so **test values only, never real secrets**.
- **Remove project** leaves the folder and its branches alone.

A repository that gets a GitHub remote later is noticed when you open this page.

### Trying changes on screen

For a web app, fill in **Start the app** and **Address** under **Try it on screen** on the project's page, such as `npm run dev` and `http://localhost:5173`. Then:

- the agent writing a change starts the app in the sandbox, uses it and looks at it,
- the reviewer tries each **Done when** item that shows on a screen, and its pictures appear next to that item on the task's page.

**Try it** starts the app once, on a fresh copy of the base branch, and shows you the picture. Use it before a task depends on the command. **Ask scout** can suggest both fields.

- The sandbox has no internet, so web fonts and pictures from elsewhere are missing.
- It has no Unix sockets either. Nuxt's dev server needs them, so start such an app built: `npm run build && node .output/server/index.mjs`.
- Tasks of such a project use more of your limit. Web pages only.
- After updating the app, rebuild the sandbox once: `bash scripts/sandbox/provision.sh`. From the command line: `bigpace project screen <project>`.

## New project

**New project**, on the Projects page, starts one from an idea.

1. Say what it should be, name it, and choose what to **start from**: your own starting point, written once under Settings, or one of your projects. Choose the model and effort that plan it, and whether to make a private GitHub repository.
2. The agent asks at most three questions, only where the answer changes the plan. Pick a suggested answer or write your own.
3. Read the plan: the tools, the setup and test commands, the `CLAUDE.md` and the first tasks. Change what you like, then choose what happens when a task is done.

**Create project** makes the folder, a first commit under your name, the repository and the tasks, in a queue. Nothing exists before that. The first task sets up the app with its tests, using the commands you just read; you are asked again only if the agent proposes others.

**Trust** is ticked to begin with, as the project is new and yours: see [trusted projects](#trusted-projects). Untick it to confirm each task yourself.

With **Open a PR, I merge it**, each task waits for you to merge the one before. With **Keep the branch**, each starts from the one before.

## Your project's instructions

Agents follow what your repository already tells coding agents. Big Pace reads it by the same rules as Claude Code:

| File | When it is read |
|---|---|
| `CLAUDE.md`, `.claude/CLAUDE.md`, `CLAUDE.local.md` | Always |
| `AGENTS.md`, `.claude/AGENTS.md` | When none of the files above is at the top of the repository. To have both, write `@AGENTS.md` in `CLAUDE.md` |
| Either of those in a subfolder | Under the same rule, and marked as being for that folder |
| `.claude/rules/*.md` | Always, marked with the rule's `paths` if it has them |
| A file that one of these names as `@path/to/file` | Always, up to four imports deep |
| `.cursorrules`, `.cursor/rules/*.mdc`, `.github/copilot-instructions.md`, `CONTRIBUTING.md` | Only when the repository has none of the Claude or agent files at its top |

- **Commit them.** They are read from the commit a task starts from, so uncommitted edits don't count, and a task can't change the rules it works under. A review draft reads them from where the pull request left its base branch.
- **Skills and commands:** agents are told what is in `.claude/skills` and `.claude/commands`, and open the one that fits their work. A skill marked `disable-model-invocation: true` is left to you.
- **Only the repository.** Your own `~/.claude/CLAUDE.md`, your own skills and imports from outside the repository aren't read. Hooks, subagents and other `.claude/` settings are never used.
- **Large repositories:** instructions for subfolders and paths are included up to about 60,000 characters. Agents are given the names of the rest.
- Files in `node_modules`, `vendor` and `third_party` are skipped.

## Your own instructions

What you want of agents, without committing it anywhere:

- **For every project:** **Settings > Your instructions**.
- **For one project:** **Your instructions** on its page.
- **From a task:** tick **Remember this for the project** when you ask for a change or answer a question, and what you typed is added to the project's list.

Agents follow them along with the repository's files. Where they disagree, your project's list goes first, then the repository, then your list for every project. Nothing is remembered unless you tick it. From the command line: `bigpace instructions`, and `--remember` on `task changes`, `task answer` and `task run --note`.

## Rules and skills

**Settings > Rules and skills** holds more that agents are told, each entry for the steps and projects you choose:

- **When:** **Always** puts it in the instructions of those steps. **When it fits** lists it by name and description, and an agent opens it if its work calls for it.
- **For:** planning, writing (the tests and the code), review, chat, and the message of **Copy for Claude Code**.
- **Projects:** all of them, or the ones you tick.

**Write one**, read a skill from a folder or a GitHub link, or add one of the suggestions. You see the text before it is saved, and the app keeps its own copy, so a later change by its author doesn't reach your agents. A skill's Markdown and data files come with it; scripts don't.

Every rule that is always read costs every run, so together they can hold 8,000 characters. An entry with a switch off is kept and not read. You don't need a rule for documentation: see [Looking things up](#looking-things-up).

## What agents remember

The app keeps notes about each project: how the code is laid out, its conventions and traps, and what agents got wrong before. Every agent of the project reads them.

- A project gets its first notes from its code. After that, a short run rewrites them whenever a task ends, from what happened: failed checks, review findings, what you told the agents, and what you committed to the pull request yourself.
- What others wrote, in an issue or a comment, is not read for them. A task from somebody else's issue teaches only from your own words and commits.
- You never have to touch them. **What agents remember** on a project's page shows them, and you can edit or empty them there, or with `bigpace project notes <project>`.

They are kept by the app, not in your repository, and are at most 6,000 characters. Your own instructions and the repository's count for more.

### When a mistake happens again

A note is advice, and an agent can read it and make the mistake anyway. When that happens, the run that rewrites the notes suggests one of two things, under **Suggested** at the top of the project's page:

- **A check**, where a tool can catch the mistake, such as a lint rule whose message says what to do instead. **Add as a task** makes a task of it, which goes through the usual steps. On a trusted project it starts right away, so the button says **Add and start**.
- **A rule**, where no tool can. **Add rule** puts it in [Rules and skills](#rules-and-skills), always read by that project's agents.

Nothing is added by itself. **Dismiss** drops a suggestion, and it isn't suggested again. From the command line: `bigpace project suggestions <project>`.

## Formatting

Where your project has a formatter and the code already passes it, Big Pace runs it on what agents write, before the checks. It finds `cargo fmt`, Prettier, Biome, Ruff, Black, `format` scripts and your own check named `format`. A task's **Timeline** says which it uses, or why it formats nothing.

## Chat

The **Chat** page is where you talk about a project: how something works, how you might build it, what to do next. The agent reads the code of the branch tasks start from, runs commands, and looks things up and uses connected tools where the project allows that. It changes nothing.

- **New chat**, pick the project, the **model** and the **effort**, and write. You can change model and effort between messages. A new chat starts with what you chose last.
- While it answers, a line says what it is doing, and **Stop** ends it. You can do other things meanwhile.
- A follow-up goes on with the same conversation, on the newest code.
- When you agree on work, the answer ends with **proposed tasks**. **Start** makes one and sets it up: a [trusted](#trusted-projects) project's runs straight through, others wait for you to check the setup. **Edit** opens New task filled in. **Start all in order** puts them in a queue, where each waits for the one before and builds on its work: in a project that keeps branches, it starts from that one's branch, so merging the last branch brings in them all.

It uses your plan like any agent, and Opus, Fable or a high effort use more of it. The project's setup command installs what it needs, for the first message and again when the code has moved on. **Delete** forgets a chat; tasks made in it stay. From the command line: `bigpace ask`.

## Trusted projects

Turn on **Trust this project** on a project's page, or run `bigpace project trust <project>`, for a project whose code, issues and teammates you trust. Then:

- A task starts when you add it (**Create and start**). The app confirms the setup as suggested, and the **Timeline** says so.
- Agents' commands can reach the internet. An agent names the sites with the command, and both are checked before it runs.
- Looking things up is turned on.

It still waits for you where you would want to look: a Critical task, one of your risky areas, an issue somebody else wrote, a question, a failure, a change to `.github/`, and a plan where the project is set to have its plans approved.

Agents still work only in the sandbox. They can't see your Windows files, your logins or other projects, and they never push. But **code from a trusted project can leave your PC** through a command. The app's own checks stay offline.

## Looking things up

Turn on **Let agents look things up** on a project's page, or run `bigpace project lookup <project>`. The agents that plan, test, implement and review its tasks, the one that drafts reviews and the one you [chat](#chat) with can then:

- search the web,
- get a library's current documentation from [Context7](https://context7.com),
- read pages of the sites listed under **Settings > Documentation**.

On such a project Big Pace also looks documentation up by itself: the planner names the libraries a change leans on, and what Context7 says about the versions you use is given to the agents that write and review it. That way it isn't left to an agent to decide whether to check.

It is off until you turn it on, because **what agents ask leaves your PC**: searches go to Anthropic, documentation questions to Context7, page addresses to the site. Think before using it on company code. A task's **Timeline** lists every search, question and page, and an answer in a chat ends with what was looked up. Commands in the sandbox stay offline unless the project is [trusted](#trusted-projects).

Context7 answers a limited number of questions a month without a key. With a free key from their site in the `CONTEXT7_API_KEY` environment variable, it answers more. Restart the app after setting it.

## Connected tools

Agents can also read from services you use, such as an issue tracker or an error monitor, through their remote MCP servers.

1. In **Settings > Connected tools**, add the server: a short name, its `https://` address and, if it needs a token, the name of the environment variable that holds it. Set the variable in Windows and restart Big Pace. The token is never saved by the app.
2. **Choose tools** and tick what agents may use. A tool the server says can change things can't be ticked.
3. On a project's page, turn the server on.

The task's Timeline shows each call. Add only servers you trust: the app can't check what a tool really does, and what it returns may hold text that others wrote. A server that asks you to sign in through the browser instead of taking a token doesn't work yet.

## Tasks

**New task** (Ctrl+N) takes a project, a title, a description and a **Done when** list.

**Start from** says where the task's work begins. The usual choice is the project's base branch. The others are your local branches, without the ones Big Pace made for tasks (`agent/...`). Your branch stays as it is, and changes you haven't committed are not included. Where the task starts from another branch than the base, its **Setup** tab names it.

| Step | What you do |
|---|---|
| **Run setup** | An agent suggests size, plan or not, whether new tests are needed, and a model for each phase. The **Setup** tab shows it, with every choice open to change: effort, fix rounds, **When it's done**, or when to start (now, in a queue, at a time, or after your usage limit resets). Normal and Critical tasks are planned by Opus unless you switch the plan off. Press **Confirm and start** when it suits you |
| **Approve plan** | Or ask for another one. A task that setup finds obvious can do without a plan |
| **Needs you** | The task says why: a question, failing tests after all rounds, a test two agents disagree about, and so on. Answer, or try again with a note on what to do differently. Where the tester wrote no tests it says why, and you can **Skip tests**: the checks and the review still run. If it had meant to write one, or the project has none, the pull request says so and **Merge when checks pass** leaves the merge to you |

While a task works:

- The agents that plan and review may run commands in the sandbox. Only the ones that write tests and code change anything.
- The implementer can install a dependency it adds. It runs the project's setup command, which reaches package registries only.
- For a Small or Normal task, one agent writes the change and its tests. The app then puts the old code back under the new tests, which must fail there, and runs changed tests as they were. What it can't prove is a warning starting with **tests:**, and **Merge when checks pass** leaves such a change to you.
- A Critical task has a tester of its own, which writes the tests first. The implementer may not change them. A test it disputes, or a review finding about a test, goes back to the tester.
- A review that passes may still name small things. Those in code are fixed once before the task ends. If that goes wrong, you get the change that passed, and the **Timeline** says so.
- A second round goes on where the first left off, so it doesn't read everything again.

If the app itself fails after an agent has answered, trying again picks up from that answer, without paying for the agent's work twice. A note given with the retry sends the agent in again.

On a task that kept its branch, **Request changes** has the agents work on that branch again, on top of anything you committed to it.

A task can be edited until it starts, paused, stopped, duplicated, and deleted once stopped. Ctrl+F searches. Right-click a row for its actions.

### Taking a task over

When a task is stuck, paused, stopped or waiting for your usage limit, and has written something, **Take over** puts its work on the task's branch in your repository, for you to finish in your editor or in Claude Code. Nothing is pushed. The task ends there.

- What wasn't committed yet goes in a commit marked **unfinished**, which lists the **Done when** items and where the task stood. The **Results** tab still shows what was failing.
- If the agent had edited tests it may not change, those edits are a second commit. Read it before you keep it.
- A merge with conflicts left is not in the branch: merge the base branch yourself. If the branch changes `.github/`, the app says so, because those files run with your repository's secrets once you push.
- The branch must not be checked out while you take it over, and a branch of that name holding commits of your own is never written over.
- To hand it back, commit your work on the branch and press **Check and review**. The checks and the review run on it, and it is finished as the task says, pull request included. What they find goes to the agents, who work on top of your commits, so switch your folder to another branch for that.
- A pull request the task had stays open. Push to it yourself; once it is merged the task says **Merged**.

### Working on a task yourself, with Claude Code

**Copy for Claude Code** puts one message on your clipboard: the task and its **Done when** items, where the work stands, what the agents found, your instructions, the project's notes and the checks. Paste it into Claude Code in VS Code or a terminal. It is on a task that needs you, is paused, stopped, waiting or taken over, on a chat's task cards, and in the New task form.

On a task with unfinished work it takes the task over first, and asks before it does. What Claude Code does then runs with your own settings, outside the sandbox. **Check and review** brings the result back.

### Reading a change in VS Code

**Open in VS Code**, on a task whose branch is kept or whose pull request is ready, opens a copy of the branch with everything the task changed left uncommitted, so VS Code's comparison view lists it. Your own folder and branches aren't touched. VS Code asks whether you trust the folder: agents wrote what is in it.

Change a line there, or write a comment where something is wrong, then press **Send my edits**. The agents make those changes, with the checks and review that follow any change. Opening the copy again shows the new state.

### A task's page

The card on top says where the task is and holds what you can do about it. It is orange when the task needs you. Below are six tabs, in the order a task goes through them: **Task**, **Setup**, **Plan**, **Results**, **Pull request** and **Timeline**. A tab says **New** when it has changed since you last looked. Setup can be changed until work starts.

### When it's done

| Choice | What happens |
|---|---|
| Open a pull request (the usual one on GitHub) | You merge |
| Merge when checks pass | Merged into the base branch once CI passes. GitHub does it where auto-merge is allowed and the branch has required checks; otherwise Big Pace does, while it is running. Size and risky areas don't stop it. It is left to you where the checks can't be relied on (no tests, a missed test, a change to how checks run), where a reviewer asked for changes, and, if the app confirmed the setup, where a risky path changed |
| Merge into my integration branch | The pull request goes into `dev/<you>`, and the app merges it once CI passes. The branch is kept up to date: before each such task, GitHub merges the base branch into it. On a conflict, or if GitHub refuses, the task starts from the branch as it is and says so. Warnings don't hold this merge back: a change with no tests, a missed test, edited check configuration or a risky path is merged too. It is left to you only where the pull request was changed on GitHub or a reviewer asked for changes. You bring that branch to `main` when you like |
| Keep the branch, no PR | The branch is in your repository |

### Queues and schedules

Tasks in a queue start one after another: once the one before has merged, or once it has a pull request if you choose that. Drag to reorder. Queued and scheduled tasks start only while the app or `bigpace work` is running.

## Your pull requests

While a pull request waits, the app looks at it about once a minute. The task then says:

| It says | Meaning |
|---|---|
| Conflicts with main | It can't be merged until the base branch is merged in |
| CI fails | A check failed on GitHub |
| New commits on GitHub | Somebody else pushed to its branch |
| Changes requested, New comments | A reviewer answered. Your own comments don't count |
| Approved | Ready for you to merge |

You get a Windows notification when this changes.

- **Update** merges into the pull request what its base branch and its branch have got since. It never rebases or force-pushes. After a merge the checks and a review run again. An agent resolves conflicts; a conflict in a test file is yours to resolve on GitHub, because agents that write code may not change tests.
- **Request changes** tells the agents what to change. Tick **Tests need to change too** if the tests should change with it.
- **Comments** from reviewers are listed in the task's **Pull request** tab. Tick the ones to act on and press **Send to agent**. Nothing is sent by itself, and agents get them as quotes.
- A CI failure during the task goes back to the implementer with the log.

## GitHub issues

**New issues**, on Today, lists open issues assigned to you. Choosing one fills in New task. The issue's text can't be edited there; add your own words in the field below it. A task from an issue, a critical one, or one that touches a risky area starts with the plan and its approval switched on. You can switch them off when you confirm the setup.

"Done when" is read from a list under a `Done when` or `Acceptance criteria` heading. Only the title and description are read, not the comments.

## Reviews for you

Today lists open pull requests in your projects that ask for your review, directly or through a team. **Draft a review** has an agent read one and write a summary, findings by file and questions. It takes a few minutes.

**Nothing is posted.** Read the draft, check it, and **Copy** what you agree with. None of the pull request's code is run. The row says **Changed** if the pull request has moved on since the draft.

## Meeting notes

**Notes** writes what was done, what is left and what holds work up, from your tasks, commits and pull requests: **Daily**, **Weekly** or **Monthly**. A note is a Markdown file in `Documents\dev-notes` that you can edit. Under **Settings > Notes** they can be written at times you set, in a folder you choose. If Windows keeps Documents in OneDrive, notes are synced there.

## Settings

| Section | What it holds |
|---|---|
| Billing | claude.ai plan or API credits, see below |
| Task defaults | Plan approval, fix rounds, when it's done, tasks at once |
| Your instructions | What you want of the agents of every project |
| Rules and skills | More for chosen steps and projects, written or read from a skill, see [above](#rules-and-skills) |
| Starting point | How you like to start a project: rules, tools and commands, read by **New project** |
| Models | Which model each role gets, by task size. Choose one to always use it for a step; you can still change it on a task |
| Risky areas | Topics that make a plan wait for you, such as payments or sign-in |
| Documentation | The sites whose pages agents can read, where a project lets them look things up |
| Connected tools | Remote MCP servers, and the tools of each that agents may use |
| Notes | When notes are written and where |
| App | Start at login |
| System check | What is installed and signed in, with the command that fixes what isn't |

**Paying with API credits.** Create a key in the [Claude Console](https://platform.claude.com), buy credits there, and save the key under **Billing**. Then choose **API credits**, or stay on the plan and tick **Switch to API credits at the plan's limit**. The key stays in the sandbox, where agents' commands can't read it.

## The window and the tray

First-run setup offers to start the app at login and to put a shortcut on your desktop; both are on unless you switch them off.

Closing the window hides it and work goes on. The tray icon shows whether a task needs you, waits for a usage limit or is running. Quit from its menu.

## Languages and tools

Where a change shows on a web page, the agent writing it can start the app inside the sandbox, take a screenshot and look at it. With [Try it on screen](#trying-changes-on-screen) filled in, it can click and type too. After updating the app, rebuild the sandbox once for this: `bash scripts/sandbox/provision.sh`.

Node 26 with npm, Python 3.12 with pip, and Rust 1.100.1 are built in. Other versions a project asks for are downloaded before its first task, then reused.

| Tool | Read from |
|---|---|
| Another Node version | `.nvmrc`, `.node-version`, `volta.node`, or `engines.node` naming one major version |
| pnpm, Yarn | `packageManager` in `package.json`, or the lock file |
| Another Python version | `.python-version`, or a `requires-python` that rules out 3.12 |
| uv, Poetry | their lock file |
| Another Rust toolchain | `rust-toolchain` or `rust-toolchain.toml` |

Check commands are suggested from the project's GitHub Actions workflows, then from `package.json`, `Cargo.toml` or `pyproject.toml`. A CI command that needs variables, a subfolder or a chain of commands is left out; add it yourself.

## Where your data is

Settings, the task database and logs are in `%USERPROFILE%\.bigpace\`. Errors the app meets are in `logs\app.log` there. Set `BIGPACE_HOME` to use another folder, but **don't keep tasks in two data folders at once**: their folders in the sandbox are named by task number and would overwrite each other.
