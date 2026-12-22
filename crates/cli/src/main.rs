//! `devagent`: drives the engine from the command line.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand, ValueEnum};

use devagent_engine::checks;
use devagent_engine::claude::ClaudeCli;
use devagent_engine::commands;
use devagent_engine::github::{self, Gh};
use devagent_engine::pipeline::Engine;
use devagent_engine::process::{Cancel, end_children_with_this_process};
use devagent_engine::publish;
use devagent_engine::sandbox::{Sandbox, WslSandbox};
use devagent_engine::state::{Need, State};
use devagent_engine::stats::{self, Run, Total};
use devagent_engine::store::{self, Request, Store};
use devagent_engine::task::{Check, Finish, Project, Size, Task};
use devagent_engine::tools;
use devagent_engine::worker::Worker;

/// Tasks worked on at once. Each one uses the same plan limits.
const PARALLEL: usize = 2;

#[derive(Parser)]
#[command(version, about = "Agents plan, test, implement and review your tasks")]
struct Cli {
    #[command(subcommand)]
    command: Top,
}

#[derive(Subcommand)]
enum Top {
    /// Check that the sandbox is ready
    Doctor,
    #[command(subcommand)]
    Project(ProjectCommand),
    #[command(subcommand)]
    Task(TaskCommand),
    /// Open GitHub issues assigned to you that aren't tasks yet
    Inbox {
        #[arg(long)]
        project: Option<String>,
    },
    /// What the agent runs took: rounds, time, tokens and plan usage
    Stats,
    /// Work on every queued task, two at a time, waiting out usage limits
    Work {
        /// Keep running when there is nothing to do, and pick up new work
        #[arg(long)]
        watch: bool,
        #[arg(long, default_value_t = PARALLEL as u8, value_parser = clap::value_parser!(u8).range(1..=4))]
        parallel: u8,
    },
}

#[derive(Subcommand)]
enum ProjectCommand {
    /// Add a git repository and confirm how it is checked
    Add {
        path: PathBuf,
        /// Defaults to the folder's name
        #[arg(long)]
        name: Option<String>,
        /// Branch tasks start from; defaults to the current one
        #[arg(long)]
        base: Option<String>,
        /// Installs dependencies; the only command with network access
        #[arg(long)]
        setup: Option<String>,
        /// Runs the tests
        #[arg(long)]
        test: Option<String>,
        /// Another check, as name=command; repeatable
        #[arg(long = "check", value_name = "NAME=COMMAND")]
        checks: Vec<String>,
        /// What new tasks do when they're done; a pull request if the project is on GitHub
        #[arg(long, value_enum)]
        when_done: Option<FinishArg>,
        /// Your integration branch for --when-done dev-branch; defaults to dev/<your login>
        #[arg(long)]
        dev_branch: Option<String>,
        /// Don't ask for confirmation
        #[arg(long)]
        yes: bool,
    },
    List,
}

#[derive(Clone, Copy, ValueEnum)]
enum FinishArg {
    /// Open a pull request that you merge
    Pr,
    /// GitHub merges once the required checks pass
    AutoMerge,
    /// Merge into your integration branch once CI passes
    DevBranch,
    /// No pull request
    KeepBranch,
}

impl From<FinishArg> for Finish {
    fn from(arg: FinishArg) -> Self {
        match arg {
            FinishArg::Pr => Finish::PullRequest,
            FinishArg::AutoMerge => Finish::AutoMerge,
            FinishArg::DevBranch => Finish::DevBranch,
            FinishArg::KeepBranch => Finish::KeepBranch,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum SizeArg {
    Small,
    Normal,
    Critical,
}

#[derive(Subcommand)]
enum TaskCommand {
    Add {
        #[arg(long)]
        project: String,
        /// Take the title and text from this GitHub issue
        #[arg(long)]
        issue: Option<u64>,
        #[arg(long, required_unless_present = "issue")]
        title: Option<String>,
        #[arg(long, default_value = "")]
        description: String,
        /// What must be true when the task is finished; repeatable. An issue's own "Done when"
        /// list is used if you give none
        #[arg(long = "done-when", required_unless_present = "issue")]
        done_when: Vec<String>,
        /// Overrides the project's choice
        #[arg(long, value_enum)]
        when_done: Option<FinishArg>,
        #[arg(long, value_enum, default_value_t = SizeArg::Normal)]
        size: SizeArg,
        /// Start on the tests without waiting for you to approve the plan
        #[arg(long)]
        no_plan_first: bool,
    },
    List,
    Show {
        id: u64,
    },
    /// Start a task, or try a stuck, paused or stopped one again
    #[command(visible_aliases = ["resume", "retry"])]
    Run {
        id: u64,
        /// Passed on to the next agent
        #[arg(long)]
        note: Option<String>,
    },
    /// Approve the plan and continue
    Approve {
        id: u64,
    },
    /// Ask for a different plan
    Changes {
        id: u64,
        comment: String,
    },
    /// Answer an agent's question and continue
    Answer {
        id: u64,
        text: String,
    },
    /// Interrupt a task, keeping the agent's conversation
    Pause {
        id: u64,
    },
    /// Stop a task; its work so far is kept
    Stop {
        id: u64,
    },
    /// Forget a task and delete its sandbox folder; a finished branch is kept
    Remove {
        id: u64,
    },
}

/// Settings, database and logs.
fn data_folder() -> Result<PathBuf> {
    // An empty variable counts as unset: as a path it would mean "the current folder".
    let set = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    if let Some(folder) = set("DEVAGENT_HOME") {
        return Ok(std::path::absolute(folder)?);
    }
    let home = set("USERPROFILE")
        .or_else(|| set("HOME"))
        .context("there is no home folder")?;
    Ok(Path::new(&home).join(".devagents"))
}

fn git_output(repo: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()?;
    ensure!(
        output.status.success(),
        "git {} failed in {}: {}",
        args.join(" "),
        repo.display(),
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let data = data_folder()?;
    let store = Store::open(&data.join("devagent.db"))?;
    let sandbox = WslSandbox {
        temp: data.join("temp"),
        cancel: Cancel::default(),
    };
    match cli.command {
        Top::Doctor => doctor(),
        Top::Project(command) => project(&store, command),
        Top::Task(command) => task(&store, &sandbox, &data, command),
        Top::Inbox { project } => inbox(&store, project),
        Top::Stats => stats_report(&store),
        Top::Work { watch, parallel } => {
            if !drive(&store, &data, parallel.into(), watch)? {
                bail!("Dev Agent is already working in another window");
            }
            list(&store)
        }
    }
}

/// Runs `work` with an engine of its own, as each thread needs.
fn with_engine<T>(
    data: &Path,
    cancel: Cancel,
    work: impl FnOnce(&Engine) -> Result<T>,
) -> Result<T> {
    let store = Store::open(&data.join("devagent.db"))?;
    let sandbox = WslSandbox {
        temp: data.join("temp"),
        cancel: cancel.clone(),
    };
    let agent = ClaudeCli { cancel };
    let progress = |id: u64, text: &str| println!("[{id}] {text}");
    work(&Engine {
        store: &store,
        sandbox: &sandbox,
        agent: &agent,
        forge: &Gh,
        logs: data.join("logs"),
        progress: &progress,
    })
}

/// Works on everything that is queued, unless another process already does.
fn drive(store: &Store, data: &Path, parallel: usize, watch: bool) -> Result<bool> {
    let Some(_lock) = store::try_lock(data)? else {
        return Ok(false);
    };
    end_children_with_this_process()?;
    Worker {
        store,
        parallel,
        watch,
        advance: &|id, cancel| with_engine(data, cancel, |engine| engine.advance(id).map(drop)),
        follow: &|all| with_engine(data, Cancel::default(), |engine| engine.watch(all)),
        say: &|text| println!("{text}"),
    }
    .run()?;
    Ok(true)
}

/// Continues a task that was just queued, and says where it ended up.
fn follow(store: &Store, data: &Path, id: u64) -> Result<()> {
    if drive(store, data, PARALLEL, false)? {
        report(store, &store.task(id)?)
    } else {
        println!("Queued. The running worker picks it up.");
        Ok(())
    }
}

fn list(store: &Store) -> Result<()> {
    for task in store.tasks()? {
        println!(
            "{:>4}  {:<40}  {}  [{}]",
            task.id,
            task.title,
            label(store, &task)?,
            task.project
        );
    }
    Ok(())
}

fn stats_report(store: &Store) -> Result<()> {
    let mut all = Vec::new();
    println!(
        "{:>4}  {:<30}  {:>6}  {:>4}  {:>7}  {:>7}  {:>9}  {:>6}",
        "task", "state", "rounds", "runs", "minutes", "output", "API price", "5-hour"
    );
    for task in store.tasks()? {
        let runs = store.runs(task.id)?;
        if runs.is_empty() {
            continue;
        }
        let total = Total::of(&runs);
        println!(
            "{:>4}  {:<30}  {:>6}  {:>4}  {:>7.1}  {:>6.1}k  {:>9.2}  {:>5.0}%  {}",
            task.id,
            label(store, &task)?,
            stats::rounds(&runs),
            total.runs,
            total.seconds / 60.0,
            total.output_tokens as f64 / 1000.0,
            total.cost_usd,
            stats::window_points(&runs),
            task.title
        );
        all.extend(runs);
    }
    if all.is_empty() {
        println!("No agent runs recorded yet.");
        return Ok(());
    }

    println!(
        "\n{:<12}  {:<7}  {:>4}  {:>9}  {:>7}  {:>7}  {:>9}",
        "role", "model", "runs", "no answer", "minutes", "output", "API price"
    );
    let mut kinds: BTreeMap<(&str, &str), Vec<&Run>> = BTreeMap::new();
    for run in &all {
        kinds.entry((&run.role, &run.model)).or_default().push(run);
    }
    for ((role, model), runs) in kinds {
        let total = Total::of(runs);
        println!(
            "{role:<12}  {model:<7}  {:>4}  {:>9}  {:>7.1}  {:>6.1}k  {:>9.2}",
            total.runs,
            total.unanswered,
            total.seconds / 60.0,
            total.output_tokens as f64 / 1000.0,
            total.cost_usd
        );
    }
    println!(
        "\nAPI price is what the tokens would cost without your plan: for comparing, not a charge.\n\
         5-hour is how far that window moved during the task's runs, whatever else used it then."
    );
    Ok(())
}

fn label(store: &Store, task: &Task) -> Result<String> {
    let label = task.state.label(task.max_rounds);
    Ok(match task.state {
        State::Waiting { until, .. } => format!("{label} until {}", store.clock(until)?),
        _ => label,
    })
}

fn interrupt(store: &Store, data: &Path, id: u64, request: Request) -> Result<()> {
    // holding the lock while changing the task keeps a worker from starting on it meanwhile
    let lock = store::try_lock(data)?;
    if commands::interrupt(store, id, request, lock.is_none())? {
        println!("The worker is stopping the current step.");
    } else {
        println!("{}", label(store, &store.task(id)?)?);
    }
    if request == Request::Stop {
        publish::disarm(store, &Gh, id)?;
    }
    Ok(())
}

fn inbox(store: &Store, only: Option<String>) -> Result<()> {
    let projects = match only {
        Some(name) => vec![store.project(&name)?],
        None => store.projects()?,
    };
    let tasks = store.tasks()?;
    let mut empty = true;
    for project in projects {
        let Some(repo) = &project.github else {
            continue;
        };
        for issue in github::assigned_issues(repo)? {
            let taken = tasks
                .iter()
                .any(|t| t.project == project.name && t.issue == Some(issue.number));
            if !taken {
                empty = false;
                println!("{}  #{}  {}", project.name, issue.number, issue.title);
            }
        }
    }
    if empty {
        println!("No new issues are assigned to you.");
    } else {
        println!("\nMake a task: devagent task add --project <name> --issue <number>");
    }
    Ok(())
}

fn doctor() -> Result<()> {
    ClaudeCli::check_login()?;
    println!("Claude in the sandbox is signed in with your claude.ai plan.");
    let mut command = devagent_engine::sandbox::wsl("devagent-git");
    let output = command.output()?;
    ensure!(
        String::from_utf8_lossy(&output.stderr).contains("usage:"),
        "the sandbox scripts are missing: run scripts/sandbox/provision.sh"
    );
    println!("The sandbox is ready.");
    Ok(())
}

fn project(store: &Store, command: ProjectCommand) -> Result<()> {
    match command {
        ProjectCommand::Add {
            path,
            name,
            base,
            setup,
            test,
            checks: extra,
            when_done,
            dev_branch,
            yes,
        } => {
            let repo = std::path::absolute(&path)?;
            git_output(&repo, &["rev-parse", "--git-dir"])
                .context("the path is not a git repository")?;
            let name = match name {
                Some(name) => name,
                None => repo
                    .file_name()
                    .context("give the project a --name")?
                    .to_string_lossy()
                    .into_owned(),
            };
            let base = match base {
                Some(base) => base,
                None => git_output(&repo, &["branch", "--show-current"])?,
            };
            git_output(
                &repo,
                &["rev-parse", "--verify", &format!("refs/heads/{base}")],
            )
            .with_context(|| format!("there is no branch called {base}"))?;

            let mut found = checks::detect(&repo);
            if setup.is_some() {
                found.setup = setup;
            }
            if let Some(test) = test {
                found.test = test;
            }
            if !extra.is_empty() {
                found.others = extra
                    .iter()
                    .map(|text| {
                        let (name, command) = text
                            .split_once('=')
                            .context("a --check looks like name=command")?;
                        Ok(Check {
                            name: name.into(),
                            command: command.into(),
                        })
                    })
                    .collect::<Result<_>>()?;
            }
            ensure!(
                !found.test.is_empty(),
                "no test command found: give one with --test"
            );
            let github = git_output(&repo, &["remote", "get-url", "origin"])
                .ok()
                .and_then(|url| github::repo_from_url(&url));
            let finish = when_done.map(Finish::from).unwrap_or(if github.is_some() {
                Finish::PullRequest
            } else {
                Finish::KeepBranch
            });
            ensure!(
                github.is_some() || !finish.opens_pr(),
                "pull requests need an origin on GitHub"
            );
            let dev_branch = match (&github, dev_branch) {
                (None, _) => None,
                (Some(_), Some(branch)) => Some(branch),
                (Some(_), None) => Some(format!(
                    "dev/{}",
                    github::login()
                        .context("sign in to GitHub with: gh auth login")?
                        .to_lowercase()
                )),
            };
            ensure!(
                dev_branch.as_ref() != Some(&base),
                "the integration branch can't be the base branch"
            );
            let project = Project {
                github,
                finish,
                dev_branch,
                name,
                base,
                checks: found,
                author_name: git_output(&repo, &["config", "user.name"])
                    .context("set git user.name for this repository")?,
                author_email: git_output(&repo, &["config", "user.email"])
                    .context("set git user.email for this repository")?,
                repo,
            };
            print_project(&project);
            println!(
                "These commands run inside the sandbox. Commits are authored as {} <{}>.",
                project.author_name, project.author_email
            );
            if !yes && !confirmed("Add this project? [y/N] ")? {
                bail!("not added");
            }
            store.save_project(&project)?;
            println!("Added {}.", project.name);
        }
        ProjectCommand::List => {
            for project in store.projects()? {
                print_project(&project);
            }
        }
    }
    Ok(())
}

fn confirmed(question: &str) -> Result<bool> {
    print!("{question}");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer)?;
    Ok(answer.trim().eq_ignore_ascii_case("y"))
}

fn print_project(project: &Project) {
    println!(
        "{} ({}, from {})",
        project.name,
        project.repo.display(),
        project.base
    );
    if let Some(setup) = &project.checks.setup {
        println!("  setup: {setup}");
    }
    println!("  test:  {}", project.checks.test);
    let tools = tools::wanted(&|file| std::fs::read_to_string(project.repo.join(file)).ok());
    if !tools.is_empty() {
        println!("  tools: {}", tools.join(" "));
    }
    for check in &project.checks.others {
        println!("  {}: {}", check.name, check.command);
    }
    if let Some(github) = &project.github {
        println!("  GitHub: {github}");
    }
    let finish = match project.finish {
        Finish::PullRequest => "open a pull request, you merge".to_string(),
        Finish::AutoMerge => "merge when the required checks pass".to_string(),
        Finish::DevBranch => format!(
            "merge into {} once CI passes",
            project.dev_branch.as_deref().unwrap_or_default()
        ),
        Finish::KeepBranch => "keep the branch".to_string(),
    };
    println!("  when it's done: {finish}");
}

fn task(store: &Store, sandbox: &WslSandbox, data: &Path, command: TaskCommand) -> Result<()> {
    match command {
        TaskCommand::Add {
            project,
            issue,
            title,
            description,
            mut done_when,
            when_done,
            size,
            no_plan_first,
        } => {
            let settings = store.project(&project)?;
            let finish = when_done.map(Finish::from).unwrap_or(settings.finish);
            ensure!(
                settings.github.is_some() || !finish.opens_pr(),
                "pull requests need an origin on GitHub: add the project again once it has one"
            );
            let issue = match issue {
                Some(number) => Some(read_issue(store, &settings, number)?),
                None => None,
            };
            ensure!(
                issue.is_none() || !no_plan_first,
                "a task from an issue always waits for you to approve the plan"
            );
            if let Some(issue) = &issue
                && done_when.is_empty()
            {
                done_when = github::done_when(&issue.body);
                ensure!(
                    !done_when.is_empty(),
                    "the issue has no \"Done when\" list: give one with --done-when"
                );
            }
            let title = title
                .or_else(|| issue.as_ref().map(|i| i.title.clone()))
                .context("give the task a --title")?;
            let size = match size {
                SizeArg::Small => Size::Small,
                SizeArg::Normal => Size::Normal,
                SizeArg::Critical => Size::Critical,
            };
            let task = store.add_task(|id| {
                let mut task = Task::new(id, project, title, done_when, size);
                task.plan_first = !no_plan_first;
                task.finish = finish;
                match issue {
                    Some(issue) => {
                        task.issue = Some(issue.number);
                        task.description = issue.body;
                        // your own words stay outside the quoted issue
                        if !description.is_empty() {
                            task.notes.push(description);
                        }
                    }
                    None => task.description = description,
                }
                task
            })?;
            if task.issue.is_some() {
                println!("{}", task.title);
                for item in &task.done_when {
                    println!("Done when: {item}");
                }
            }
            println!(
                "Added task {0}. Start it with: devagent task run {0}",
                task.id
            );
        }
        TaskCommand::List => list(store)?,
        TaskCommand::Show { id } => {
            let task = store.task(id)?;
            println!("{}\n", task.title);
            for item in &task.done_when {
                println!("Done when: {item}");
            }
            if let Some(issue) = task.issue {
                println!("From issue {issue}");
            }
            println!("\nHistory:");
            for entry in store.history(id)? {
                println!("  {}  {}", entry.at, entry.text);
            }
            report(store, &task)?;
        }
        TaskCommand::Run { id, note } => {
            // a task that is already queued or running needs no change, only a worker
            if !store.task(id)?.state.is_running() {
                let task = store.task(id)?;
                if matches!(
                    task.state,
                    State::PlanReady | State::PrOpen | State::Done | State::Merged
                ) {
                    return report(store, &task);
                }
                commands::start(store, id, note)?;
            }
            follow(store, data, id)?;
        }
        TaskCommand::Approve { id } => {
            commands::approve(store, id)?;
            follow(store, data, id)?;
        }
        TaskCommand::Changes { id, comment } => {
            commands::request_changes(store, id, &comment)?;
            publish::disarm(store, &Gh, id)?;
            follow(store, data, id)?;
        }
        TaskCommand::Answer { id, text } => {
            commands::answer(store, id, &text)?;
            follow(store, data, id)?;
        }
        TaskCommand::Pause { id } => interrupt(store, data, id, Request::Pause)?,
        TaskCommand::Stop { id } => interrupt(store, data, id, Request::Stop)?,
        TaskCommand::Remove { id } => {
            let lock = store::try_lock(data)?;
            let task = store.task(id)?;
            ensure!(
                lock.is_some() || !task.state.is_running(),
                "the worker is on this task: stop it first with devagent task stop {id}"
            );
            publish::disarm(store, &Gh, id)?;
            sandbox.remove(&task.key())?;
            store.delete_task(id)?;
            println!("Removed task {id}.");
            if let Some(pr) = task.pr.filter(|_| task.state != State::Merged) {
                println!("Its pull request is still on GitHub: {}", pr.url);
            }
        }
    }
    Ok(())
}

fn read_issue(store: &Store, project: &Project, number: u64) -> Result<github::Issue> {
    let repo = project
        .github
        .as_deref()
        .context("this project isn't on GitHub. If it has a GitHub origin now, add it again")?;
    let taken = store
        .tasks()?
        .into_iter()
        .find(|t| t.project == project.name && t.issue == Some(number));
    if let Some(task) = taken {
        bail!("issue {number} is already task {}", task.id);
    }
    let issue = github::issue(repo, number)?;
    ensure!(issue.state == "OPEN", "issue {number} is closed");
    Ok(issue)
}

/// What the user needs to know about where a task is now.
fn report(store: &Store, task: &Task) -> Result<()> {
    let id = task.id;
    println!("\nTask {id}: {}", label(store, task)?);
    match &task.state {
        State::PlanReady => {
            let plan = task.plan.as_ref().context("there is no plan")?;
            println!("\n{}\n", plan.summary);
            for (number, step) in plan.steps.iter().enumerate() {
                println!("  {}. {step}", number + 1);
            }
            println!("\nType: {:?}", plan.task_type);
            for area in &plan.risky_areas {
                println!("Risky: {area}");
            }
            for question in &plan.questions {
                println!("Question: {question}");
            }
            println!("\nContinue:  devagent task approve {id}");
            println!("Change it: devagent task changes {id} \"what to change\"");
        }
        State::Done => {
            let project = store.project(&task.project)?;
            if let Some(review) = &task.review {
                println!("\n{}", review.summary);
                for (item, verdict) in task.done_when.iter().zip(&review.done_when) {
                    println!("  done: {item}\n        {}", verdict.evidence);
                }
                for finding in &review.findings {
                    println!("  minor: {} {}", finding.file, finding.description);
                }
            }
            for warning in &task.warnings {
                println!("Check this: {warning}");
            }
            println!("\nBranch {} is in {}.", task.branch, project.repo.display());
            println!("Look at it:  git diff {}...{}", project.base, task.branch);
        }
        State::Checking { .. } | State::PrOpen | State::Merged => {
            let pr = task.pr.as_ref().context("there is no pull request")?;
            if let Some(review) = &task.review {
                println!("\n{}", review.summary);
            }
            for warning in &task.warnings {
                println!("Check this: {warning}");
            }
            println!("\n{}", pr.url);
            if task.state != State::Merged {
                if pr.auto_merge {
                    println!("GitHub merges it once its rules are met.");
                } else if task.state == State::PrOpen {
                    println!("It is yours to merge. `devagent work` notices when you have.");
                } else {
                    println!("It continues while `devagent work` is running.");
                }
                println!("For changes: devagent task changes {id} \"what to change\"");
            }
        }
        State::NeedsYou { need, .. } => {
            if let Some(detail) = need.detail() {
                println!("\n{detail}");
            }
            if matches!(need, Need::CiFiles { .. }) {
                let project = store.project(&task.project)?;
                println!("\nThese run on GitHub with the repository's secrets once pushed.");
                println!(
                    "Look, in {}:  git diff origin/{}...{} -- .github",
                    project.repo.display(),
                    task.pr_base(&project),
                    task.branch
                );
                println!("Allow the push:  devagent task approve {id}");
                println!("Or stop:         devagent task stop {id}");
            } else if matches!(need, Need::Question { .. }) {
                println!("\nAnswer with: devagent task answer {id} \"...\"");
            } else {
                println!("\nTry again with: devagent task run {id} [--note \"...\"]");
            }
        }
        State::Paused { .. } | State::Stopped { .. } => {
            println!("Continue with: devagent task run {id}");
        }
        State::Waiting { .. } => {
            println!("It continues while `devagent work` is running.");
        }
        _ => {}
    }
    Ok(())
}
