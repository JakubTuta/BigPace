//! `devagent`: drives the engine from the command line.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand, ValueEnum};

use devagent_engine::checks;
use devagent_engine::claude::ClaudeCli;
use devagent_engine::commands;
use devagent_engine::pipeline::Engine;
use devagent_engine::process::{Cancel, end_children_with_this_process};
use devagent_engine::sandbox::{Sandbox, WslSandbox};
use devagent_engine::state::{Need, State};
use devagent_engine::store::{self, Request, Store};
use devagent_engine::task::{Check, Project, Size, Task};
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
        /// Don't ask for confirmation
        #[arg(long)]
        yes: bool,
    },
    List,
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
        #[arg(long)]
        title: String,
        #[arg(long, default_value = "")]
        description: String,
        /// What must be true when the task is finished; repeatable
        #[arg(long = "done-when", required = true)]
        done_when: Vec<String>,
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
        Top::Work { watch, parallel } => {
            if !drive(&store, &data, parallel.into(), watch)? {
                bail!("Dev Agent is already working in another window");
            }
            list(&store)
        }
    }
}

/// Runs the engine on one task, on the worker's thread for it.
fn advance(data: &Path, id: u64, cancel: Cancel) -> Result<()> {
    let store = Store::open(&data.join("devagent.db"))?;
    let sandbox = WslSandbox {
        temp: data.join("temp"),
        cancel: cancel.clone(),
    };
    let agent = ClaudeCli { cancel };
    let progress = |text: &str| println!("[{id}] {text}");
    let engine = Engine {
        store: &store,
        sandbox: &sandbox,
        agent: &agent,
        logs: data.join("logs"),
        progress: &progress,
    };
    engine.advance(id)?;
    Ok(())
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
        advance: &|id, cancel| advance(data, id, cancel),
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
            let project = Project {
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
    for check in &project.checks.others {
        println!("  {}: {}", check.name, check.command);
    }
}

fn task(store: &Store, sandbox: &WslSandbox, data: &Path, command: TaskCommand) -> Result<()> {
    match command {
        TaskCommand::Add {
            project,
            title,
            description,
            done_when,
            size,
            no_plan_first,
        } => {
            store.project(&project)?;
            let size = match size {
                SizeArg::Small => Size::Small,
                SizeArg::Normal => Size::Normal,
                SizeArg::Critical => Size::Critical,
            };
            let task = store.add_task(|id| {
                let mut task = Task::new(id, project, title, done_when, size);
                task.description = description;
                task.plan_first = !no_plan_first;
                task
            })?;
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
                if task.state == State::PlanReady || task.state == State::Done {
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
            sandbox.remove(&task.key())?;
            store.delete_task(id)?;
            println!("Removed task {id}.");
        }
    }
    Ok(())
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
        State::NeedsYou { need, .. } => {
            if let Some(detail) = need.detail() {
                println!("\n{detail}");
            }
            if matches!(need, Need::Question { .. }) {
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
