# Big Pace

You describe a coding task, or pick a GitHub issue. Claude agents plan it, write tests, write the code and review it. You get a pull request, or a branch in your repository.

Big Pace is a Windows app that runs on your computer. It does the routine part and comes to you when a decision is yours.

## What a task goes through

1. **You add it:** what should change, and a **Done when** list that says how you'll know it is right.
2. **Setup:** an agent suggests how big the task is and which models to use. You confirm.
3. **Plan:** an agent writes a plan. You approve it.
4. **Work:** the code and its tests, then a review by a fresh agent. What fails goes back, up to three rounds.
5. **Finish:** the app opens the pull request and watches CI. You merge.

Whenever it can't go on, the task shows **Needs you** and says why.

It also helps with the rest of the day:

- opens on a **Today** page: what needs you, your pull requests, reviews and new issues, across projects;
- chats about a project's code, and turns what you agree on into tasks;
- starts a new project from your idea: its rules, repository and first tasks;
- tells you when your pull request has a conflict, failing CI, new comments or an approval, and brings it up to date with one button;
- drafts reviews of teammates' pull requests for you to read;
- writes notes for your daily, weekly and monthly meetings from what was done.

## What you need

- Windows 11 or 10 with WSL2 (`wsl --install`, then restart)
- [Git for Windows](https://git-scm.com/download/win), which includes Git Bash
- To build the app: [Rust](https://rustup.rs) (let it install the Microsoft C++ Build Tools when it asks) and [Node.js](https://nodejs.org) 22.12 or newer
- A claude.ai plan (Pro or Max), or API credits
- For projects on GitHub: the [GitHub CLI](https://cli.github.com/), signed in with `gh auth login`

## Install

Run these in the Big Pace folder.

1. **Build the sandbox**, where the agents will work. In Git Bash:

   ```bash
   bash scripts/sandbox/provision.sh
   ```

2. **Sign Claude Code in** inside it. In PowerShell:

   ```powershell
   wsl -d bigpace --cd "~"
   claude auth login
   exit
   ```

3. **Build the app:**

   ```powershell
   npm ci
   npm run app:build
   ```

4. **Start** `target\release\Big Pace.exe`. It checks what is missing, shows the command that fixes it, and helps you add your first project.

## Your first task

1. On **Projects**, add the folder of a git repository, or make a **New project** from an idea. For one you add, check the test commands it found; **Run once** tries each one.
2. Press **New task** (Ctrl+N). Give it a title, a description and a "Done when" list. Start with something small.
3. Press **Run setup** on the task, look at the suggestion and confirm it.
4. Read the plan and press **Approve plan**.
5. Carry on with your day. Windows tells you when the task needs you. Closing the window keeps the work going in the tray.

## What it costs

- **With a claude.ai plan:** no extra money. Agents use your plan's limits, shown at the top of the window, and wait for the reset when you reach one. A normal task takes 5 to 9 agent runs. Meeting notes and review drafts count too.
- **With API credits:** every run is paid for. The app shows what was spent today and this month, as Claude estimates it. It sets no limit of its own: set one in the [Claude Console](https://platform.claude.com).

## Before you use it on a shared repository

- **CI runs on the agents' code before you have read it**, with whatever secrets your workflows give pull requests. The app stops to ask only when a change edits `.github/`.
- Check that your company allows its code to be given to Claude.
- Agents and your project's commands run only in the sandbox: no access to your Windows files, and no network except to install dependencies, unless you mark a project as trusted. Nothing is merged into your main branch unless you chose that.

## Limits

- Work happens only while the app (open or in the tray) or `bigpace work` is running.
- Tests can use Node, Python and Rust tools, but no databases, Docker or system packages.
- No private package registries, git submodules or Git LFS.
- It is young. Resolving a conflict, review drafts, auto-merge and waiting out a usage limit have been tried only against stand-ins, not against real Claude or GitHub.

## More

- [Guide](docs/guide.md): projects, tasks, pull requests, reviews, queues, notes and settings
- [Command line](docs/cli.md): working from a terminal
- [Working on Big Pace](docs/development.md): building and testing
- [How it works](docs/architecture.md), the [sandbox](docs/sandbox.md) and the [decisions](docs/decisions/)
