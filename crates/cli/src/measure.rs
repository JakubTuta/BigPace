//! What the agents cost and how well they review: `stats` and `bench`.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Result, ensure};
use bigpace_engine::bench::{self, Bench};
use bigpace_engine::claude::ClaudeCli;
use bigpace_engine::github::Gh;
use bigpace_engine::process::Cancel;
use bigpace_engine::runtime;
use bigpace_engine::stats::{self, Run, Total};
use bigpace_engine::store::{self, Store};
use bigpace_engine::task::Effort;
use clap::Subcommand;

use super::label;

#[derive(Subcommand)]
pub(super) enum BenchCommand {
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

pub(super) fn stats_report(store: &Store) -> Result<()> {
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

pub(super) fn review_bench(data: &Path, command: BenchCommand) -> Result<()> {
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
