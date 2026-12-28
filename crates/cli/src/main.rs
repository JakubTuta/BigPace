//! `bigpace`: drives the engine from the command line.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand, ValueEnum};

use bigpace_engine::actions;
use bigpace_engine::bench::{self, Bench};
use bigpace_engine::billing::Billing;
use bigpace_engine::chat::{self, Turn};
use bigpace_engine::claude::ClaudeCli;
use bigpace_engine::commands;
use bigpace_engine::github::{self, Gh};
use bigpace_engine::handoff;
use bigpace_engine::inbox;
use bigpace_engine::lookover;
use bigpace_engine::memory;
use bigpace_engine::newtask::{self, NewTask};
use bigpace_engine::process::Cancel;
use bigpace_engine::projects::{self, NewProject};
use bigpace_engine::publish;
use bigpace_engine::reviews;
use bigpace_engine::runtime;
use bigpace_engine::sandbox::{Sandbox, WslSandbox};
use bigpace_engine::screen;
use bigpace_engine::settings::{self, Settings};
use bigpace_engine::state::{Need, State};
use bigpace_engine::stats::{self, Run, Total};
use bigpace_engine::store::{self, Request, Store};
use bigpace_engine::takeover;
use bigpace_engine::task::{Check, Effort, Finish, Gate, Model, Project, Task};
use bigpace_engine::today;
use bigpace_engine::tools;
use bigpace_engine::worker;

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
    /// Chat about a project. An agent reads its code, runs commands and looks things up;
    /// nothing changes
    Ask {
        project: String,
        #[arg(required_unless_present_any = ["list", "delete"])]
        question: Option<String>,
        /// Go on with an earlier chat, by its number
        #[arg(long, value_name = "NUMBER", conflicts_with_all = ["list", "delete"])]
        chat: Option<u64>,
        /// The model that answers; the chat's, or Opus
        #[arg(long, value_enum)]
        model: Option<ModelArg>,
        /// How long it thinks; the chat's, or medium
        #[arg(long, value_enum)]
        effort: Option<EffortArg>,
        /// Show the chats about the project
        #[arg(long, conflicts_with = "question")]
        list: bool,
        /// Forget a chat, by its number
        #[arg(long, value_name = "NUMBER", conflicts_with_all = ["question", "list"])]
        delete: Option<u64>,
    },
    /// Show or change what you tell agents: in every project, or with --project in one
    Instructions {
        #[arg(long)]
        project: Option<String>,
        /// Add a line to them
        #[arg(long, value_name = "TEXT", conflicts_with = "file")]
        add: Option<String>,
        /// Replace them with what is in this file
        #[arg(long)]
        file: Option<PathBuf>,
    },
    /// What waits for you: tasks, your pull requests, reviews and new issues, in all projects
    Today,
    /// Open GitHub issues assigned to you that aren't tasks yet
    Inbox {
        #[arg(long)]
        project: Option<String>,
    },
    /// Teammates' pull requests that wait for your review
    Reviews,
    /// Have an agent draft a review of a pull request, for you to read. Nothing is posted
    Review {
        project: String,
        number: u64,
        /// Show the last draft instead of making one
        #[arg(long)]
        saved: bool,
    },
    /// What the agent runs took: rounds, time, tokens and plan usage
    Stats,
    /// Measure the reviewer on changes whose mistakes are known
    #[command(subcommand)]
    Bench(BenchCommand),
    /// Work on every queued task, waiting out usage limits
    Work {
        /// Keep running when there is nothing to do, and pick up new work
        #[arg(long)]
        watch: bool,
        /// Tasks at once; the app's setting (2 unless changed) if not given
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=4))]
        parallel: Option<u8>,
    },
}

#[derive(Subcommand)]
enum BenchCommand {
    /// Review the cases in the bench folder, all of them unless some are named
    Review {
        cases: Vec<String>,
        /// What to file the reviews under, such as before or after
        #[arg(long)]
        label: String,
        /// Points of the 5-hour window the bench may use in all
        #[arg(long, default_value_t = 25.0)]
        budget: f64,
    },
    /// Show what the reviews so far came to
    Report {
        /// Every finding in full, next to the mistakes each change is known to have
        #[arg(long)]
        full: bool,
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
    /// Trust a project: its tasks run without confirmations, and their commands may reach the
    /// internet
    Trust {
        name: String,
        /// Stop that again
        #[arg(long)]
        off: bool,
    },
    /// Show the notes the app keeps about a project, which its agents read
    Notes {
        name: String,
        /// Empty them
        #[arg(long)]
        clear: bool,
    },
    /// Let a project's agents search the web and read documentation; their questions leave
    /// this PC
    Lookup {
        name: String,
        /// Stop that again
        #[arg(long)]
        off: bool,
    },
    /// Ways to stop a mistake that happened again although the notes warned of it
    Suggestions {
        name: String,
        /// Do this one: add its rule, or the task that makes its check
        #[arg(long, value_name = "NUMBER", conflicts_with = "dismiss")]
        add: Option<u64>,
        /// Drop this one, so that it isn't suggested again
        #[arg(long, value_name = "NUMBER")]
        dismiss: Option<u64>,
    },
    /// How agents use the project's app on screen: the command that starts it, and where it then
    /// answers
    Screen {
        name: String,
        #[arg(long, requires = "address")]
        start: Option<String>,
        /// On this machine, such as http://localhost:3000
        #[arg(long, requires = "start")]
        address: Option<String>,
        /// Stop agents using it
        #[arg(long, conflicts_with = "start")]
        off: bool,
        /// Start it now in the sandbox and save a picture of it here
        #[arg(long = "try", value_name = "PICTURE")]
        picture: Option<PathBuf>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum FinishArg {
    /// Open a pull request that you merge
    Pr,
    /// Merged once the checks pass, by GitHub or else by the app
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
enum ModelArg {
    Haiku,
    Sonnet,
    Opus,
    Fable,
}

impl From<ModelArg> for Model {
    fn from(arg: ModelArg) -> Self {
        match arg {
            ModelArg::Haiku => Model::Haiku,
            ModelArg::Sonnet => Model::Sonnet,
            ModelArg::Opus => Model::Opus,
            ModelArg::Fable => Model::Fable,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum EffortArg {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl From<EffortArg> for Effort {
    fn from(arg: EffortArg) -> Self {
        match arg {
            EffortArg::Low => Effort::Low,
            EffortArg::Medium => Effort::Medium,
            EffortArg::High => Effort::High,
            EffortArg::Xhigh => Effort::Xhigh,
            EffortArg::Max => Effort::Max,
        }
    }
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
        /// Start from the last commit of this branch of yours, which is never changed; the
        /// project's base branch if not given
        #[arg(long, value_name = "BRANCH")]
        from: Option<String>,
    },
    List,
    Show {
        id: u64,
    },
    /// Set up a new task, start a confirmed one, or try a stuck, paused or stopped one again
    #[command(visible_aliases = ["resume", "retry"])]
    Run {
        id: u64,
        /// Passed on to the next agent
        #[arg(long)]
        note: Option<String>,
        /// Tell the project's later tasks the note too
        #[arg(long, requires = "note")]
        remember: bool,
    },
    /// Confirm a setup as suggested, or approve a plan, and continue
    Approve {
        id: u64,
    },
    /// Go on without new tests, where the tester wrote none
    SkipTests {
        id: u64,
    },
    /// Bring an open pull request up to date with its base branch
    Update {
        id: u64,
    },
    /// Ask for a different plan, or for a change to an open pull request
    Changes {
        id: u64,
        comment: String,
        /// The tests have to change too: where a task has a tester, it goes first
        #[arg(long)]
        tests: bool,
        /// Tell the project's later tasks this too
        #[arg(long)]
        remember: bool,
    },
    /// Answer an agent's question and continue
    Answer {
        id: u64,
        text: String,
        /// Tell the project's later tasks this too
        #[arg(long)]
        remember: bool,
    },
    /// Interrupt a task, keeping the agent's conversation
    Pause {
        id: u64,
    },
    /// Stop a task; its work so far is kept
    Stop {
        id: u64,
    },
    /// Put a task's unfinished work on a branch in your repository, and end the task
    TakeOver {
        id: u64,
    },
    /// Print a task as one message to paste into Claude Code, taking its unfinished work over
    HandOff {
        id: u64,
    },
    /// Make a copy of a task's branch with its changes not committed, to read in your editor
    Look {
        id: u64,
    },
    /// Send what you edited in that copy to the agents, as a change request
    SendEdits {
        id: u64,
        /// Anything to say with them
        comment: Option<String>,
    },
    /// Check and review a taken-over task you have finished and committed, then finish it
    CheckBack {
        id: u64,
    },
    /// Forget a task and delete its sandbox folder; a finished branch is kept
    Remove {
        id: u64,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let data = store::data_folder()?;
    let store = Store::open(&store::database(&data))?;
    let sandbox = WslSandbox {
        temp: data.join("temp"),
        cancel: Cancel::default(),
    };
    match cli.command {
        Top::Doctor => doctor(&store),
        Top::Project(command) => project(&store, command),
        Top::Task(command) => task(&store, &sandbox, &data, command),
        Top::Ask {
            project,
            question,
            chat,
            model,
            effort,
            list,
            delete,
        } => match question {
            Some(text) => {
                let (model, effort) = (model.map(Model::from), effort.map(Effort::from));
                ask(&store, &data, &project, chat, model, effort, text)
            }
            None => chats(&store, &sandbox, &data, &project, list, delete),
        },
        Top::Instructions { project, add, file } => instructions(&store, project, add, file),
        Top::Today => what_waits(&store),
        Top::Inbox { project } => inbox(&store, project),
        Top::Reviews => waiting_reviews(&store),
        Top::Review {
            project,
            number,
            saved,
        } => review(&store, &data, &project, number, saved),
        Top::Stats => stats_report(&store),
        Top::Bench(command) => review_bench(&data, command),
        Top::Work { watch, parallel } => {
            if !drive(&data, parallel.map(Into::into), watch)? {
                bail!("Big Pace is already working in another window");
            }
            list(&store)
        }
    }
}

/// Works on everything that is queued, unless another process already does.
fn drive(data: &Path, parallel: Option<usize>, watch: bool) -> Result<bool> {
    let say = |text: &str| println!("{text}");
    let progress = |id: u64, text: &str| println!("[{id}] {text}");
    runtime::drive(data, parallel, watch, &say, &say, &progress)
}

/// Continues a task that was just queued, and says where it ended up.
fn follow(store: &Store, data: &Path, id: u64) -> Result<()> {
    if drive(data, None, false)? {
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
            stats::rounds(&runs, task.polished),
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
        "\n{:<12}  {:<7}  {:<6}  {:>4}  {:>9}  {:>7}  {:>7}  {:>9}",
        "role", "model", "effort", "runs", "no answer", "minutes", "output", "API price"
    );
    let mut kinds: BTreeMap<(&str, &str, &str), Vec<&Run>> = BTreeMap::new();
    for run in &all {
        let effort = run.effort.map_or("-", Effort::name);
        let kind = (run.role.as_str(), run.model.as_str(), effort);
        kinds.entry(kind).or_default().push(run);
    }
    for ((role, model, effort), runs) in kinds {
        let total = Total::of(runs);
        println!(
            "{role:<12}  {model:<7}  {effort:<6}  {:>4}  {:>9}  {:>7.1}  {:>6.1}k  {:>9.2}",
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

fn review_bench(data: &Path, command: BenchCommand) -> Result<()> {
    // a folder and a store of its own: cases say what is in the code, and no notes of yours may
    // give the answers away
    let folder = data.join("bench");
    match command {
        BenchCommand::Review {
            cases,
            label,
            budget,
        } => {
            let lock = store::try_lock(&folder)?;
            ensure!(lock.is_some(), "the bench is already running");
            let store = Store::open(&store::database(&folder))?;
            let sandbox = runtime::sandbox(&folder);
            let agent = ClaudeCli {
                cancel: Cancel::default(),
            };
            let done = Bench {
                folder: &folder,
                store: &store,
                sandbox: &sandbox,
                agent: &agent,
                forge: &Gh,
                say: &|line| println!("{line}"),
            }
            .run(&cases, &label, budget)?;
            println!(
                "{} reviews done. {:.0} points of the 5-hour window used in all.",
                done.len(),
                bench::used(&bench::outcomes(&folder)?)
            );
        }
        BenchCommand::Report { full } => bench_report(&folder, full)?,
    }
    Ok(())
}

fn bench_report(folder: &Path, full: bool) -> Result<()> {
    let cases = bench::cases(folder)?;
    let outcomes = bench::outcomes(folder)?;
    ensure!(!outcomes.is_empty(), "no case has been reviewed yet");
    println!(
        "{:<10}  {:<14}  {:>5}  {:>8}  {:>5}  {:>7}  {:>6}",
        "label", "case", "known", "blocking", "other", "minutes", "5-hour"
    );
    for outcome in &outcomes {
        let case = cases.iter().find(|case| case.name == outcome.case);
        let findings = &outcome.review.findings;
        println!(
            "{:<10}  {:<14}  {:>5}  {:>8}  {:>5}  {:>7.1}  {:>5.0}%",
            outcome.label,
            outcome.case,
            case.map_or(0, |case| case.mistakes.len()),
            outcome.blocking(),
            findings.iter().filter(|finding| !finding.blocking).count(),
            outcome.seconds / 60.0,
            outcome.points
        );
        if !full {
            continue;
        }
        for mistake in case.iter().flat_map(|case| &case.mistakes) {
            println!("    known:    {mistake}");
        }
        for (number, verdict) in outcome.review.done_when.iter().enumerate() {
            if !verdict.met {
                println!(
                    "    BLOCKING: item {} not done: {}",
                    number + 1,
                    verdict.evidence
                );
            }
        }
        for finding in findings {
            let kind = match finding.blocking {
                true => "BLOCKING:",
                false => "other:   ",
            };
            println!("    {kind} {} {}", finding.file, finding.description);
        }
    }
    Ok(())
}

fn label(store: &Store, task: &Task) -> Result<String> {
    let mut label = task.state.label(task.max_rounds);
    if task.state == State::PrOpen
        && let Some(alert) = task.pr.as_ref().and_then(|pr| pr.alert.as_ref())
    {
        label = format!("{label}: {}", alert.title());
    }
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

fn what_waits(store: &Store) -> Result<()> {
    let ask = today::Ask {
        pulls: &github::my_open_pulls,
        reviews: &github::review_requests,
        issues: &github::assigned_issues,
    };
    let found = today::today(store, worker::now(), &ask)?;
    let part = |heading: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            println!("{heading}");
            for line in lines {
                println!("  {line}");
            }
        }
    };
    let needs = found.needs.iter();
    part(
        "Needs you",
        needs
            .map(|row| {
                format!(
                    "#{}  {}  {}  ({})",
                    row.id, row.project, row.title, row.short
                )
            })
            .collect(),
    );
    let pulls = found.pulls.iter();
    part(
        "Your pull requests",
        pulls
            .map(|pull| {
                let mut said = pull.held.clone();
                if pull.draft {
                    said.insert(0, "draft".into());
                }
                let said = match said.is_empty() {
                    true => String::new(),
                    false => format!("  ({})", said.join(", ")),
                };
                let task = pull
                    .task
                    .map(|id| format!("  task {id}"))
                    .unwrap_or_default();
                format!(
                    "{}  #{}  {}{said}{task}",
                    pull.project, pull.number, pull.title
                )
            })
            .collect(),
    );
    let reviews = found.reviews.iter();
    part(
        "Reviews for you",
        reviews
            .map(|one| {
                format!(
                    "{}  #{}  {}  by {}",
                    one.project, one.number, one.title, one.author
                )
            })
            .collect(),
    );
    let issues = found.issues.iter();
    part(
        "New issues",
        issues
            .map(|issue| format!("{}  #{}  {}", issue.project, issue.number, issue.title))
            .collect(),
    );
    let quiet = found.needs.is_empty()
        && found.pulls.is_empty()
        && found.reviews.is_empty()
        && found.issues.is_empty();
    if quiet && found.problems.is_empty() {
        println!("Nothing waits for you.");
    }
    ensure!(found.problems.is_empty(), "{}", found.problems.join("\n"));
    Ok(())
}

fn inbox(store: &Store, only: Option<String>) -> Result<()> {
    let found = inbox::list(store, only.as_deref(), &github::assigned_issues)?;
    for issue in &found.issues {
        println!("{}  #{}  {}", issue.project, issue.number, issue.title);
    }
    if !found.issues.is_empty() {
        println!("\nMake a task: bigpace task add --project <name> --issue <number>");
    } else if found.problems.is_empty() {
        println!("No new issues are assigned to you.");
    }
    ensure!(found.problems.is_empty(), "{}", found.problems.join("\n"));
    Ok(())
}

fn waiting_reviews(store: &Store) -> Result<()> {
    let found = reviews::list(store, &github::review_requests)?;
    for one in &found.waiting {
        let draft = match (one.drafted, one.stale) {
            (false, _) => "",
            (true, false) => "  (drafted)",
            (true, true) => "  (drafted, changed since)",
        };
        println!(
            "{}  #{}  {}  by {}{draft}",
            one.project, one.number, one.title, one.author
        );
    }
    if !found.waiting.is_empty() {
        println!("\nDraft a review: bigpace review <project> <number>");
    } else if found.problems.is_empty() {
        println!("No pull request waits for your review.");
    }
    ensure!(found.problems.is_empty(), "{}", found.problems.join("\n"));
    Ok(())
}

fn review(store: &Store, data: &Path, project: &str, number: u64, saved: bool) -> Result<()> {
    let draft = if saved {
        store
            .review(project, number)?
            .context("no review of that pull request has been drafted")?
    } else {
        let sandbox = runtime::sandbox(data);
        let agent = ClaudeCli {
            cancel: Cancel::default(),
        };
        let outside = reviews::Outside {
            sandbox: &sandbox,
            agent: &agent,
            forge: &Gh,
        };
        let logs = data.join("logs");
        reviews::draft(store, &outside, project, number, &logs, worker::now())?
    };
    println!("{}  {}\n\n{}", draft.title, draft.url, draft.text());
    Ok(())
}

fn ask(
    store: &Store,
    data: &Path,
    project: &str,
    earlier: Option<u64>,
    model: Option<Model>,
    effort: Option<Effort>,
    text: String,
) -> Result<()> {
    let before = earlier.map(|id| store.chat(id)).transpose()?;
    if let Some(before) = &before {
        ensure!(
            before.project == project,
            "chat {} is about {}",
            before.id,
            before.project
        );
    }
    let message = chat::Message {
        chat: earlier,
        project: project.into(),
        model: model
            .or(before.as_ref().map(|chat| chat.model))
            .unwrap_or(Model::Opus),
        effort: effort
            .or(before.as_ref().map(|chat| chat.effort))
            .unwrap_or(Effort::Medium),
        text,
    };
    let logs = data.join("logs");
    let pending = chat::begin(store, &logs, message, worker::now())?;
    let id = pending.id;
    let cancel = Cancel::default();
    let sandbox = runtime::sandbox(data);
    let agent = ClaudeCli {
        cancel: cancel.clone(),
    };
    chat::answer(
        store,
        &sandbox,
        &agent,
        pending,
        &logs,
        &cancel,
        worker::now(),
    )?;
    match store.chat(id)?.turns.last() {
        Some(Turn::Agent { answer, tasks, .. }) => {
            println!("{answer}\n");
            for task in tasks {
                println!("Proposed task: {}\n  {}", task.title, task.description);
                for item in &task.done_when {
                    println!("  - {item}");
                }
            }
            println!("Go on with: bigpace ask {project} --chat {id} \"...\"");
        }
        Some(Turn::Failed { why }) => bail!("{why}"),
        _ => bail!("no answer was kept"),
    }
    Ok(())
}

fn chats(
    store: &Store,
    sandbox: &dyn Sandbox,
    data: &Path,
    project: &str,
    list: bool,
    delete: Option<u64>,
) -> Result<()> {
    // an unknown name is a mistake, not a project without chats
    store.project(project)?;
    let logs = data.join("logs");
    if let Some(id) = delete {
        ensure!(
            store.chat(id)?.project == project,
            "{project} has no chat {id}"
        );
        chat::delete(store, sandbox, &logs, id)?;
        println!("Forgotten.");
        return Ok(());
    }
    ensure!(list, "ask a question");
    let rows = chat::rows(store, &logs, worker::now())?;
    let about: Vec<_> = rows.iter().filter(|row| row.project == project).collect();
    if about.is_empty() {
        println!("There is no chat about {project}.");
    }
    for row in about {
        println!("#{}  {}  ({})", row.id, row.title, row.time);
    }
    Ok(())
}

fn doctor(store: &Store) -> Result<()> {
    let billing = store.settings()?.billing;
    ClaudeCli::check_login(billing)?;
    println!(
        "Claude in the sandbox {}.",
        match billing {
            Billing::Plan => "is signed in with your claude.ai plan",
            Billing::Credits => "uses your saved API key",
        }
    );
    let mut command = bigpace_engine::sandbox::wsl("bigpace-git");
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
            let found = projects::inspect(&path)?;
            let name = match name {
                Some(name) => name,
                None => projects::in_folder(store, &found.repo)?.map_or(found.name, |p| p.name),
            };
            // added before: what was chosen then stays, unless it is said otherwise now
            let before = projects::existing(store, &name, &found.repo)?;
            let mut checks = before.as_ref().map_or(found.checks, |p| p.checks.clone());
            if setup.is_some() {
                checks.setup = setup;
            }
            if let Some(test) = test {
                checks.test = test;
            }
            if !extra.is_empty() {
                checks.others = extra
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
            let gate = before.as_ref().map(|p| p.gate).unwrap_or_default();
            ensure!(
                !checks.test.is_empty() || gate != Gate::Tests,
                "no test command found: give one with --test"
            );
            let chosen = before.as_ref();
            let mut project = projects::build(
                NewProject {
                    repo: found.repo,
                    name,
                    base: base
                        .or_else(|| chosen.map(|p| p.base.clone()))
                        .unwrap_or(found.base),
                    checks,
                    finish: when_done
                        .map(Finish::from)
                        .or_else(|| chosen.and_then(|p| p.finish)),
                    dev_branch: dev_branch.or_else(|| chosen.and_then(|p| p.dev_branch.clone())),
                    gate,
                },
                &github::login,
            )?;
            if let Some(before) = chosen {
                project = projects::keeping(project, before);
            }
            print_project(&project, &store.settings()?);
            println!(
                "These commands run inside the sandbox. Commits are authored as {} <{}>.",
                project.author_name, project.author_email
            );
            let (question, done) = match before {
                Some(_) => ("Change this project? [y/N] ", "Changed"),
                None => ("Add this project? [y/N] ", "Added"),
            };
            if !yes && !confirmed(question)? {
                bail!("nothing was saved");
            }
            store.save_project(&project)?;
            println!("{done} {}.", project.name);
        }
        ProjectCommand::List => {
            let settings = store.settings()?;
            for project in store.projects()? {
                print_project(&project, &settings);
            }
        }
        ProjectCommand::Trust { name, off } => {
            projects::change_trusted(store, &name, !off)?;
            if off {
                println!("Tasks in {name} wait for you again, and their commands are offline.");
            } else {
                println!(
                    "Tasks in {name} run by themselves. Their commands can reach the internet, \
                     each call checked, and agents can look things up."
                );
            }
        }
        ProjectCommand::Notes { name, clear } => {
            store.project(&name)?;
            if clear {
                memory::change(store, &name, "", worker::now())?;
                println!("The notes about {name} are empty. The next task that ends adds to them.");
            } else {
                match store.notes_of(&name)? {
                    Some(notes) => println!("{notes}"),
                    None => println!("Nothing is kept about {name} yet."),
                }
            }
        }
        ProjectCommand::Suggestions { name, add, dismiss } => {
            store.project(&name)?;
            if let Some(id) = add {
                println!("{}.", memory::accept(store, &name, id)?);
            } else if let Some(id) = dismiss {
                memory::dismiss(store, &name, id)?;
                println!("Dismissed.");
            } else {
                let waiting = memory::suggestions(store, &name)?;
                if waiting.is_empty() {
                    println!("Nothing is suggested for {name}.");
                }
                for one in waiting {
                    let kind = match one.kind {
                        memory::Kind::Check => "a check, as a task",
                        memory::Kind::Rule => "a rule",
                    };
                    println!("{}. {} ({kind})", one.id, one.title);
                    println!("   Again: {}", one.mistake);
                    println!("   {}\n", one.text.replace('\n', "\n   "));
                }
            }
        }
        ProjectCommand::Screen {
            name,
            start,
            address,
            off,
            picture,
        } => {
            if let (Some(start), Some(address)) = (&start, &address) {
                projects::change_screen(store, &name, start, address)?;
            } else if off {
                projects::change_screen(store, &name, "", "")?;
            }
            let project = store.project(&name)?;
            let Some(screen) = &project.screen else {
                println!("Agents in {name} don't use its app on screen.");
                return Ok(());
            };
            println!("Agents start it with: {}", screen.start);
            println!("and use it at: {}", screen.address);
            if let Some(file) = picture {
                let sandbox = runtime::sandbox(&store::data_folder()?);
                let tried = screen::try_out(&sandbox, &project, screen)?;
                let Some(bytes) = tried.picture else {
                    bail!("it didn't start:\n{}", tried.output);
                };
                std::fs::write(&file, bytes)?;
                println!("Worked in {} s: {}", tried.seconds, file.display());
            }
        }
        ProjectCommand::Lookup { name, off } => {
            projects::change_lookup(store, &name, !off)?;
            if off {
                println!("Agents in {name} can no longer look things up.");
            } else {
                println!(
                    "Agents in {name} can search the web and read documentation. Their questions \
                     leave this PC."
                );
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

fn print_project(project: &Project, app: &Settings) {
    println!(
        "{} ({}, from {})",
        project.name,
        project.repo.display(),
        project.base
    );
    if project.trusted {
        println!("  trusted: tasks run by themselves, and their commands reach the internet");
    }
    if project.lookup {
        println!("  agents can look things up");
    }
    if let Some(screen) = &project.screen {
        println!("  on screen: {} at {}", screen.start, screen.address);
    }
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
    let finish = match settings::defaults(project, app).finish {
        Finish::PullRequest => "open a pull request, you merge".to_string(),
        Finish::AutoMerge => "merge when checks pass".to_string(),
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
            from,
        } => {
            let found = store.project(&project)?;
            let finish = when_done.map(Finish::from);
            ensure!(
                found.github.is_some() || !finish.is_some_and(Finish::opens_pr),
                "pull requests need an origin on GitHub: add the project again once it has one"
            );
            let issue = match issue {
                Some(number) => Some(inbox::read(store, &found, number, &github::issue)?),
                None => None,
            };
            if let Some(issue) = &issue
                && done_when.is_empty()
            {
                done_when = github::done_when(&issue.body);
            }
            let title = title
                .or_else(|| issue.as_ref().map(|i| i.title.clone()))
                .context("give the task a --title")?;
            // your own words stay outside the quoted issue
            let (description, note) = match &issue {
                Some(issue) => (issue.body.clone(), description),
                None => (description, String::new()),
            };
            let task = newtask::create(
                store,
                NewTask {
                    project,
                    title,
                    description,
                    done_when,
                    issue: issue.map(|issue| issue.number),
                    note,
                    copy_of: None,
                    from_branch: from,
                    finish,
                },
            )?;
            if task.issue.is_some() {
                println!("{}", task.title);
                for item in &task.done_when {
                    println!("Done when: {item}");
                }
            }
            match task.state {
                State::SettingUp => println!(
                    "Added task {0}. Its project is trusted: work it with: bigpace task run {0}",
                    task.id
                ),
                _ => println!(
                    "Added task {0}. Set it up with: bigpace task run {0}",
                    task.id
                ),
            }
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
            if let Some(branch) = &task.from_branch {
                println!("Starts from your branch {branch}");
            }
            println!("\nHistory:");
            for entry in store.history(id)? {
                println!("  {}  {}", entry.at, entry.text);
            }
            report(store, &task)?;
        }
        TaskCommand::Run { id, note, remember } => {
            // a task that is already queued or running needs no change, only a worker
            if !store.task(id)?.state.is_running() {
                let task = store.task(id)?;
                if matches!(
                    task.state,
                    State::SetupReady
                        | State::PlanReady
                        | State::PrOpen
                        | State::Done
                        | State::Merged
                ) {
                    return report(store, &task);
                }
                let lesson = lesson(store, id, note.as_deref().filter(|_| remember))?;
                commands::start(store, id, note)?;
                keep(store, lesson)?;
            }
            follow(store, data, id)?;
        }
        TaskCommand::Approve { id } => {
            if store.task(id)?.state == State::SetupReady {
                // as suggested; the app is where the suggestion is changed
                newtask::confirm(store, id, newtask::as_suggested(store, id)?)?;
            } else {
                commands::approve(store, id)?;
            }
            follow(store, data, id)?;
        }
        TaskCommand::SkipTests { id } => {
            commands::skip_tests(store, id)?;
            follow(store, data, id)?;
        }
        TaskCommand::Update { id } => {
            commands::update(store, id)?;
            publish::disarm(store, &Gh, id)?;
            follow(store, data, id)?;
        }
        TaskCommand::Changes {
            id,
            comment,
            tests,
            remember,
        } => {
            let lesson = lesson(store, id, remember.then_some(comment.as_str()))?;
            commands::request_changes(store, id, &comment, tests)?;
            keep(store, lesson)?;
            publish::disarm(store, &Gh, id)?;
            follow(store, data, id)?;
        }
        TaskCommand::Answer { id, text, remember } => {
            let lesson = lesson(store, id, remember.then_some(text.as_str()))?;
            commands::answer(store, id, &text)?;
            keep(store, lesson)?;
            follow(store, data, id)?;
        }
        TaskCommand::Pause { id } => interrupt(store, data, id, Request::Pause)?,
        TaskCommand::Stop { id } => interrupt(store, data, id, Request::Stop)?,
        TaskCommand::TakeOver { id } => {
            println!("{}", takeover::take_over(store, sandbox, &Gh, id)?);
            println!("Go on with it:  git switch {}", store.task(id)?.branch);
        }
        TaskCommand::HandOff { id } => {
            let handoff = handoff::of_task(store, sandbox, &Gh, id)?;
            println!("{}", handoff.text);
            eprintln!("{}", handoff.said);
        }
        TaskCommand::Look { id } => {
            println!("{}", lookover::open(data, store, id)?.display());
        }
        TaskCommand::SendEdits { id, comment } => {
            lookover::send(data, store, id, comment.as_deref().unwrap_or_default())?;
            follow(store, data, id)?;
        }
        TaskCommand::CheckBack { id } => {
            commands::check_back(store, id)?;
            follow(store, data, id)?;
        }
        TaskCommand::Remove { id } => {
            let lock = store::try_lock(data)?;
            let task = store.task(id)?;
            ensure!(
                lock.is_some() || !task.state.is_running(),
                "the worker is on this task: stop it first with bigpace task stop {id}"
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

/// What to remember of `text`, asked before it is acted on.
fn lesson(store: &Store, id: u64, text: Option<&str>) -> Result<Option<(String, String)>> {
    text.map(|text| actions::lesson(store, id, text))
        .transpose()
}

fn keep(store: &Store, lesson: Option<(String, String)>) -> Result<()> {
    if let Some((project, said)) = lesson {
        projects::remember(store, &project, &said)?;
        println!("Remembered for {project}.");
    }
    Ok(())
}

fn instructions(
    store: &Store,
    project: Option<String>,
    add: Option<String>,
    file: Option<PathBuf>,
) -> Result<()> {
    let kept = match &project {
        Some(name) => store.project(name)?.instructions,
        None => store.settings()?.instructions,
    };
    let new = match (add, file) {
        (Some(line), _) => format!("{kept}\n- {line}"),
        (None, Some(path)) => fs::read_to_string(&path)
            .with_context(|| format!("could not read {}", path.display()))?,
        (None, None) => {
            match kept.is_empty() {
                true => println!("Nothing yet."),
                false => println!("{kept}"),
            }
            return Ok(());
        }
    };
    match &project {
        Some(name) => projects::change_instructions(store, name, &new)?,
        None => {
            let mut settings = store.settings()?;
            settings.instructions = settings::instructions(&new)?;
            store.save_settings(&settings)?;
        }
    }
    println!("Saved.");
    Ok(())
}

/// What the user needs to know about where a task is now.
fn report(store: &Store, task: &Task) -> Result<()> {
    let id = task.id;
    println!("\nTask {id}: {}", label(store, task)?);
    match &task.state {
        State::SetupReady => {
            let form = newtask::setup_form(store, id)?;
            if let Some(setup) = &task.setup {
                println!("\n{}", setup.reason);
            }
            println!("\nSize: {:?}", form.size);
            let plan = match (form.plan, form.approve_plan) {
                (false, _) => "no plan step",
                (true, true) => "written, and you approve it",
                (true, false) => "written, no approval",
            };
            println!("Plan: {plan}");
            println!("Rounds: up to {}", form.max_rounds);
            let (models, efforts) = (form.models, form.efforts);
            let with = |model: Model, effort: Effort| format!("{} {}", model.name(), effort.name());
            println!(
                "Models and effort: planner {}, tester {}, implementer {} (last round {}), \
                 reviewer {}",
                with(models.planner, efforts.planner),
                with(models.tester, efforts.tester),
                with(models.implementer, efforts.implementer),
                with(models.last_round, efforts.last_round),
                with(models.reviewer, efforts.reviewer)
            );
            for item in &form.done_when {
                println!("Done when: {item}");
            }
            println!("\nStart it:  bigpace task approve {id}");
        }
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
            println!("\nContinue:  bigpace task approve {id}");
            println!("Change it: bigpace task changes {id} \"what to change\"");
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
                    println!("It is yours to merge. `bigpace work` notices when you have.");
                } else {
                    println!("It continues while `bigpace work` is running.");
                }
                println!("For changes: bigpace task changes {id} \"what to change\"");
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
                println!("Allow the push:  bigpace task approve {id}");
                println!("Or stop:         bigpace task stop {id}");
            } else if matches!(need, Need::Question { .. }) {
                println!("\nAnswer with: bigpace task answer {id} \"...\"");
            } else {
                println!("\nTry again with: bigpace task run {id} [--note \"...\"]");
                if matches!(need, Need::NoTestsWritten { .. }) {
                    println!("Or go on without them: bigpace task skip-tests {id}");
                }
            }
            if task.state.can_be_taken_over() {
                println!("Or finish it yourself: bigpace task take-over {id}");
            }
        }
        State::Paused { .. } | State::Stopped { .. } => {
            println!("Continue with: bigpace task run {id}");
        }
        State::TakenOver { .. } => {
            println!("\nYours to finish:  git switch {}", task.branch);
        }
        State::Waiting { .. } => {
            println!("It continues while `bigpace work` is running.");
        }
        _ => {}
    }
    Ok(())
}
