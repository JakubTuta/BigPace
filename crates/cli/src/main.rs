//! `devagent`: drives the engine from the command line.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand, ValueEnum};

use devagent_engine::checks;
use devagent_engine::claude::ClaudeCli;
use devagent_engine::pipeline::Engine;
use devagent_engine::sandbox::{Sandbox, WslSandbox};
use devagent_engine::state::{Need, State};
use devagent_engine::store::{self, Store};
use devagent_engine::task::{Check, Project, Size, Task};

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
    /// Work on a task until it is done or needs you; also retries a stuck one
    Run {
        id: u64,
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
    };
    match cli.command {
        Top::Doctor => doctor(),
        Top::Project(command) => project(&store, command),
        Top::Task(command) => task(&store, &sandbox, &data, command),
    }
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
    let progress = |text: &str| println!("  {text}");
    let engine = Engine {
        store,
        sandbox,
        agent: &ClaudeCli,
        logs: data.join("logs"),
        progress: &progress,
    };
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
            let task = store.add_task(|id| Task {
                id,
                project,
                branch: Task::branch_name(id, &title),
                title,
                description,
                done_when,
                size: match size {
                    SizeArg::Small => Size::Small,
                    SizeArg::Normal => Size::Normal,
                    SizeArg::Critical => Size::Critical,
                },
                plan_first: !no_plan_first,
                max_rounds: 3,
                state: State::New,
                base_commit: None,
                tests_commit: None,
                plan: None,
                feedback: None,
                review: None,
                check_report: None,
                warnings: Vec::new(),
            })?;
            println!(
                "Added task {0}. Start it with: devagent task run {0}",
                task.id
            );
        }
        TaskCommand::List => {
            for task in store.tasks()? {
                println!(
                    "{:>4}  {:<40}  {}  [{}]",
                    task.id,
                    task.title,
                    task.state.label(task.max_rounds),
                    task.project
                );
            }
        }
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
        TaskCommand::Run { id } => {
            let _lock = store::lock(data)?;
            report(store, &engine.run(id)?)?;
        }
        TaskCommand::Approve { id } => {
            let _lock = store::lock(data)?;
            report(store, &engine.approve(id)?)?;
        }
        TaskCommand::Changes { id, comment } => {
            let _lock = store::lock(data)?;
            report(store, &engine.request_changes(id, &comment)?)?;
        }
        TaskCommand::Remove { id } => {
            let _lock = store::lock(data)?;
            let task = store.task(id)?;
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
    println!("\n{}", task.state.label(task.max_rounds));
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
            if let Need::UsageLimit { resets_at } = need {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)?
                    .as_secs();
                println!(
                    "\nThe limit resets in {} minutes.",
                    resets_at.saturating_sub(now) / 60
                );
            }
            println!("\nTry again with: devagent task run {id}");
        }
        _ => {}
    }
    Ok(())
}
