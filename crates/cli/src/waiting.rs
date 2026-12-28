//! What waits for the person: `today`, `inbox`, `reviews` and `review`.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use bigpace_engine::claude::ClaudeCli;
use bigpace_engine::github::{self, Gh};
use bigpace_engine::inbox;
use bigpace_engine::process::Cancel;
use bigpace_engine::reviews;
use bigpace_engine::runtime;
use bigpace_engine::store::{self, Store};
use bigpace_engine::today;
use bigpace_engine::worker;

pub(super) fn what_waits(store: &Store) -> Result<()> {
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

pub(super) fn inbox(store: &Store, only: Option<String>) -> Result<()> {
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

pub(super) fn waiting_reviews(store: &Store) -> Result<()> {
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

pub(super) fn review(
    store: &Store,
    data: &Path,
    project: &str,
    number: u64,
    saved: bool,
) -> Result<()> {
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
        let logs = store::logs(data);
        reviews::draft(store, &outside, project, number, &logs, worker::now())?
    };
    println!("{}  {}\n\n{}", draft.title, draft.url, draft.text());
    Ok(())
}
