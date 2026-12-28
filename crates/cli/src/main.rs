//! `bigpace`: drives the engine from the command line.

mod args;
mod asking;
mod measure;
mod project;
mod tasks;
mod waiting;

use std::path::{Path, PathBuf};

use anyhow::{Result, bail, ensure};
use bigpace_engine::billing::Billing;
use bigpace_engine::claude::ClaudeCli;
use bigpace_engine::process::Cancel;
use bigpace_engine::runtime;
use bigpace_engine::sandbox::WslSandbox;
use bigpace_engine::store::{self, Store};
use bigpace_engine::task::{Effort, Model};
use clap::{Parser, Subcommand};

use self::args::EffortArg;
use self::args::FinishArg;
use self::args::ModelArg;
use self::asking::ask;
use self::asking::chats;
use self::measure::BenchCommand;
use self::measure::review_bench;
use self::measure::stats_report;
use self::project::ProjectCommand;
use self::project::instructions;
use self::project::project;
use self::tasks::TaskCommand;
use self::tasks::label;
use self::tasks::list;
use self::tasks::task;
use self::waiting::inbox;
use self::waiting::review;
use self::waiting::waiting_reviews;
use self::waiting::what_waits;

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
