//! What is asked about many pull requests and issues at once: what waits for the
//! person, and what they opened.

use anyhow::Result;
use serde_json::Value;

use super::Ci;
use super::Issue;
use super::gh;
use super::gh_json;
use super::verdict;

/// The login `gh` is signed in as.
pub fn login() -> Result<String> {
    Ok(gh(&["api", "user", "--jq", ".login"], "")?
        .trim()
        .to_string())
}

/// Open issues assigned to the user: the inbox.
pub fn assigned_issues(repo: &str) -> Result<Vec<Issue>> {
    let listing = gh(
        &[
            "issue",
            "list",
            "-R",
            repo,
            "--assignee",
            "@me",
            "--state",
            "open",
            "--limit",
            "50",
            "--json",
            "number,title,url",
        ],
        "",
    )?;
    Ok(serde_json::from_str(&listing)?)
}

pub fn issue(repo: &str, number: u64) -> Result<Issue> {
    let number = number.to_string();
    let issue = gh(
        &[
            "issue",
            "view",
            &number,
            "-R",
            repo,
            "--json",
            "number,title,body,url,state",
        ],
        "",
    )?;
    Ok(serde_json::from_str(&issue)?)
}

/// What a pull request says about itself.
#[derive(Debug, Clone, Default)]
pub struct PullText {
    pub title: String,
    pub body: String,
    pub url: String,
    pub state: String,
    pub author: String,
    /// The branch it goes into.
    pub base: String,
}

/// A pull request that asks for the user's review.
#[derive(Debug, Clone)]
pub struct Requested {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub head: String,
}

pub(super) fn requested(listing: &Value) -> Vec<Requested> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    listing
        .as_array()
        .into_iter()
        .flatten()
        // a draft isn't waiting for anyone yet
        .filter(|one| one["isDraft"] != true)
        .filter_map(|one| {
            Some(Requested {
                number: one["number"].as_u64()?,
                title: text(&one["title"]),
                author: text(&one["author"]["login"]),
                head: text(&one["headRefOid"]),
            })
        })
        .collect()
}

/// Open pull requests that ask for the user's review, directly or through a team.
pub fn review_requests(repo: &str) -> Result<Vec<Requested>> {
    Ok(requested(&gh_json(&[
        "pr",
        "list",
        "-R",
        repo,
        "--search",
        "review-requested:@me",
        "--state",
        "open",
        "--limit",
        "50",
        "--json",
        "number,title,author,headRefOid,isDraft",
    ])?))
}

/// A pull request the user opened, as a meeting note tells of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pull {
    pub number: u64,
    pub title: String,
    pub merged: bool,
    pub draft: bool,
    /// What stands between an open one and merging, in a few words each.
    pub held: Vec<String>,
}

pub(super) fn pulls(open: &Value, merged: &Value) -> Vec<Pull> {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let pull = |one: &Value, merged: bool, held: Vec<String>| {
        Some(Pull {
            number: one["number"].as_u64()?,
            title: one["title"].as_str().unwrap_or_default().to_string(),
            merged,
            draft: one["isDraft"] == true,
            held,
        })
    };
    let waiting = list(open).into_iter().filter_map(|one| {
        let mut held = Vec::new();
        let decision = one["reviewDecision"].as_str().unwrap_or_default();
        let asked = !list(&one["reviewRequests"]).is_empty();
        if decision == "CHANGES_REQUESTED" {
            held.push("changes were requested".to_string());
        } else if one["isDraft"] != true
            && (decision == "REVIEW_REQUIRED" || (asked && decision != "APPROVED"))
        {
            held.push("waits for a review".to_string());
        }
        if one["mergeable"] == "CONFLICTING" {
            held.push("conflicts with its base branch".to_string());
        }
        if matches!(
            verdict(&list(&one["statusCheckRollup"])),
            Ci::Failed(_) | Ci::Halted(_)
        ) {
            held.push("checks are failing".to_string());
        }
        pull(&one, false, held)
    });
    let done = list(merged)
        .into_iter()
        .filter_map(|one| pull(&one, true, Vec::new()));
    waiting.chain(done).collect()
}

fn listed_mine(repo: &str, state: &str, more: &[&str], fields: &str) -> Result<Value> {
    let mut args = vec![
        "pr", "list", "-R", repo, "--author", "@me", "--state", state, "--limit", "100",
    ];
    args.extend_from_slice(more);
    args.extend(["--json", fields]);
    gh_json(&args)
}

const OPEN_FIELDS: &str =
    "number,title,isDraft,reviewDecision,reviewRequests,mergeable,statusCheckRollup";

/// The user's open pull requests in a repository.
pub fn my_open_pulls(repo: &str) -> Result<Vec<Pull>> {
    let open = listed_mine(repo, "open", &[], OPEN_FIELDS)?;
    Ok(pulls(&open, &Value::Null))
}

/// The user's pull requests in a repository: the open ones, and those merged since `since`,
/// given as `2026-01-31T08:00:00Z`.
pub fn my_pulls(repo: &str, since: &str) -> Result<Vec<Pull>> {
    let search = format!("merged:>={since}");
    let open = listed_mine(repo, "open", &[], OPEN_FIELDS)?;
    let merged = listed_mine(repo, "merged", &["--search", &search], "number,title")?;
    Ok(pulls(&open, &merged))
}
