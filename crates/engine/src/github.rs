//! Everything that reaches GitHub. It runs on Windows with the user's own `git` and `gh` logins;
//! nothing here is available to agents.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::process::{self, Cancel, Finished, capture};

const LIMIT: Duration = Duration::from_secs(5 * 60);
/// The end of a failing CI log that is passed to the implementer.
const LOG_KEPT: usize = 8000;

#[derive(Debug, Clone, Deserialize)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub body: String,
    pub url: String,
    #[serde(default)]
    pub state: String,
}

/// Something somebody wrote on a pull request: in the conversation, with a review, or on a
/// line of code.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Comment {
    /// Tells it from the pull request's other comments.
    pub id: String,
    pub author: String,
    pub body: String,
    /// The file and line, for one on the code.
    pub place: Option<String>,
    /// When it was written, as `2026-01-31T08:00:00Z`.
    pub at: String,
    /// Written by whoever opened the pull request: the person themself.
    pub own: bool,
}

/// What the reviews of a pull request come to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    ChangesRequested,
    Approved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrState {
    Open,
    Merged,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ci {
    /// No check has reported.
    None,
    Pending,
    Passed,
    /// With what can be shown of why.
    Failed(String),
    /// Cancelled, or waiting for someone to allow it.
    Halted(String),
}

#[derive(Debug, Clone)]
pub struct PrStatus {
    pub state: PrState,
    /// The newest commit on the pull request, and the branch it goes into.
    pub head: String,
    pub base: String,
    /// None while GitHub is still working it out.
    pub conflicting: Option<bool>,
    pub ci: Ci,
    /// The GitHub Actions jobs that failed, to read their logs.
    pub failed_jobs: Vec<String>,
    pub review: Option<Decision>,
}

/// What became of merging one branch into another on GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchUpdate {
    /// The branch now has all the other one has, whether or not anything had to be merged.
    Current,
    /// The two conflict, and nothing was changed.
    Conflict,
}

pub struct NewPr<'a> {
    pub head: &'a str,
    pub base: &'a str,
    pub title: &'a str,
    pub body: &'a str,
}

/// `repo` is "owner/name"; `local` is the user's repository on this PC.
pub trait Forge {
    /// Brings origin's branch up to date and returns the local ref that now holds it.
    fn fetch(&self, local: &Path, branch: &str) -> Result<String>;
    /// Makes `branch` on origin from `from`, unless it is already there.
    fn ensure_branch(&self, local: &Path, branch: &str, from: &str) -> Result<()>;
    /// Merges `head` into `base`, both on GitHub. An error is any refusal but a conflict.
    fn merge_branch(&self, repo: &str, base: &str, head: &str) -> Result<BranchUpdate>;
    /// Pushes a local branch. Never forced.
    fn push(&self, local: &Path, branch: &str) -> Result<()>;
    /// The open pull request from this branch, as number and address.
    fn find_pr(&self, repo: &str, head: &str) -> Result<Option<(u64, String)>>;
    fn open_pr(&self, repo: &str, pr: &NewPr) -> Result<(u64, String)>;
    fn describe_pr(&self, repo: &str, number: u64, body: &str) -> Result<()>;
    fn pr(&self, repo: &str, number: u64) -> Result<PrStatus>;
    /// The end of what failed jobs printed; nothing where it can't be read.
    fn job_logs(&self, repo: &str, jobs: &[String]) -> String;
    /// What people have written on the pull request, oldest first.
    fn comments(&self, repo: &str, number: u64) -> Result<Vec<Comment>>;
    /// Why GitHub can't be left to merge into `base`, or nothing if it can.
    fn auto_merge_refusal(&self, repo: &str, base: &str) -> Result<Option<String>>;
    /// Merges now, or with `auto` once GitHub's rules are met. GitHub refuses if `head` is
    /// no longer what the pull request is at.
    fn merge(
        &self,
        repo: &str,
        number: u64,
        head: &str,
        auto: bool,
        subject: &str,
        body: &str,
    ) -> Result<()>;
    fn cancel_auto_merge(&self, repo: &str, number: u64) -> Result<()>;
    /// Whether the issue was written by whoever `gh` is signed in as: the person themself.
    fn wrote_issue(&self, repo: &str, number: u64) -> Result<bool>;
    /// What a pull request says about itself.
    fn pull_text(&self, repo: &str, number: u64) -> Result<PullText>;
    /// Brings a pull request's commits, also one from a fork, and returns the local ref that
    /// now holds them.
    fn fetch_pull(&self, local: &Path, number: u64) -> Result<String>;
    /// Makes a private repository of this name for the person and sets it as `local`'s origin.
    /// Gives "owner/name". Nothing is pushed.
    fn create_repo(&self, local: &Path, name: &str) -> Result<String>;
}

/// The real thing.
pub struct Gh;

fn run(mut command: Command, stdin: &str) -> Result<String> {
    // never wait for someone to type
    command
        .env("GH_PROMPT_DISABLED", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("NO_COLOR", "1");
    let what = format!(
        "{} {}",
        command.get_program().to_string_lossy(),
        command
            .get_args()
            .take(2)
            .map(|arg| arg.to_string_lossy())
            .collect::<Vec<_>>()
            .join(" ")
    );
    let (finished, stdout) = capture(command, stdin.as_bytes(), LIMIT, &Cancel::default())?;
    if !finished.ok() {
        bail!("{what} failed: {}", why_it_failed(&finished));
    }
    Ok(String::from_utf8_lossy(&stdout).into_owned())
}

/// What to say of a command that failed, which may have said nothing itself.
fn why_it_failed(finished: &Finished) -> String {
    match (finished.timed_out, finished.stderr.trim(), finished.code) {
        (true, _, _) => format!("it took longer than {} seconds", LIMIT.as_secs()),
        (false, "", Some(code)) => format!("it ended with code {code} and said nothing"),
        (false, "", None) => "something else ended it".into(),
        (false, said, _) => said.into(),
    }
}

fn gh(args: &[&str], stdin: &str) -> Result<String> {
    let mut command = process::command("gh");
    command.args(args);
    run(command, stdin)
}

fn gh_json(args: &[&str]) -> Result<Value> {
    Ok(serde_json::from_str(&gh(args, "")?)?)
}

/// What a path of a repository holds, as GitHub's contents API gives it: a folder's listing, or
/// with `raw` a file's text.
pub fn contents(repo: &str, version: &str, path: &str, raw: bool) -> Result<String> {
    let path = path.replace(' ', "%20");
    let address = format!("repos/{repo}/contents/{path}?ref={version}");
    let kind = if raw { "raw+json" } else { "json" };
    let accept = format!("Accept: application/vnd.github.{kind}");
    gh(&["api", &address, "-H", &accept], "")
}

fn git(local: &Path, args: &[&str]) -> Result<String> {
    let mut command = process::command("git");
    command.arg("-C").arg(local).args(args);
    run(command, "")
}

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

fn requested(listing: &Value) -> Vec<Requested> {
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

fn pulls(open: &Value, merged: &Value) -> Vec<Pull> {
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

/// The number at the end of a pull request's address.
fn number_in(url: &str) -> Result<u64> {
    url.rsplit('/')
        .next()
        .and_then(|last| last.parse().ok())
        .with_context(|| format!("there is no pull request number in {url}"))
}

impl Forge for Gh {
    fn create_repo(&self, local: &Path, name: &str) -> Result<String> {
        let source = local
            .to_str()
            .context("the folder's path is not valid text")?;
        let args = ["repo", "create", name, "--private", "--source", source];
        gh(&[&args[..], &["--remote", "origin"]].concat(), "")?;
        let url = git(local, &["remote", "get-url", "origin"])?;
        repo_from_url(url.trim()).context("the new repository's address can't be read")
    }

    fn fetch(&self, local: &Path, branch: &str) -> Result<String> {
        let tracking = format!("refs/remotes/origin/{branch}");
        let refspec = format!("+refs/heads/{branch}:{tracking}");
        git(local, &["fetch", "-q", "--no-tags", "origin", &refspec])?;
        Ok(tracking)
    }

    fn ensure_branch(&self, local: &Path, branch: &str, from: &str) -> Result<()> {
        let listed = git(local, &["ls-remote", "--heads", "origin", branch])?;
        let wanted = format!("refs/heads/{branch}");
        if listed.lines().any(|line| line.ends_with(&wanted)) {
            return Ok(());
        }
        let start = self.fetch(local, from)?;
        let refspec = format!("{start}:{wanted}");
        git(local, &["push", "-q", "origin", &refspec])?;
        Ok(())
    }

    fn merge_branch(&self, repo: &str, base: &str, head: &str) -> Result<BranchUpdate> {
        let path = format!("repos/{repo}/merges");
        let base = format!("base={base}");
        let head = format!("head={head}");
        let args = ["api", &path, "--method", "POST", "-f", &base, "-f", &head];
        // 201 is a merge and 204, with no body, is nothing to merge: neither needs reading
        match gh(&args, "") {
            Ok(_) => Ok(BranchUpdate::Current),
            Err(error) if error.to_string().contains("HTTP 409") => Ok(BranchUpdate::Conflict),
            Err(error) => Err(error),
        }
    }

    fn push(&self, local: &Path, branch: &str) -> Result<()> {
        let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
        git(local, &["push", "-q", "origin", &refspec])?;
        Ok(())
    }

    fn find_pr(&self, repo: &str, head: &str) -> Result<Option<(u64, String)>> {
        let found = gh_json(&[
            "pr",
            "list",
            "-R",
            repo,
            "--head",
            head,
            "--state",
            "open",
            "--json",
            "number,url",
        ])?;
        Ok(found[0]["number"].as_u64().map(|number| {
            (
                number,
                found[0]["url"].as_str().unwrap_or_default().to_string(),
            )
        }))
    }

    fn open_pr(&self, repo: &str, pr: &NewPr) -> Result<(u64, String)> {
        let printed = gh(
            &[
                "pr",
                "create",
                "-R",
                repo,
                "--head",
                pr.head,
                "--base",
                pr.base,
                "--title",
                pr.title,
                "--body-file",
                "-",
            ],
            pr.body,
        )?;
        let url = printed
            .lines()
            .rev()
            .find(|line| line.starts_with("https://"))
            .context("gh didn't print the pull request's address")?
            .trim()
            .to_string();
        Ok((number_in(&url)?, url))
    }

    fn describe_pr(&self, repo: &str, number: u64, body: &str) -> Result<()> {
        let number = number.to_string();
        gh(
            &["pr", "edit", &number, "-R", repo, "--body-file", "-"],
            body,
        )?;
        Ok(())
    }

    fn pr(&self, repo: &str, number: u64) -> Result<PrStatus> {
        let number = number.to_string();
        let view = gh_json(&[
            "pr",
            "view",
            &number,
            "-R",
            repo,
            "--json",
            "state,headRefOid,baseRefName,mergeable,statusCheckRollup,reviewDecision,reviews",
        ])?;
        let state = match view["state"].as_str() {
            Some("MERGED") => PrState::Merged,
            Some("CLOSED") => PrState::Closed,
            _ => PrState::Open,
        };
        let empty = Vec::new();
        let checks = view["statusCheckRollup"].as_array().unwrap_or(&empty);
        Ok(PrStatus {
            state,
            head: view["headRefOid"].as_str().unwrap_or_default().to_string(),
            base: view["baseRefName"].as_str().unwrap_or_default().to_string(),
            conflicting: match view["mergeable"].as_str() {
                Some("CONFLICTING") => Some(true),
                Some("MERGEABLE") => Some(false),
                _ => None,
            },
            ci: verdict(checks),
            failed_jobs: failed_jobs(checks),
            review: decision(&view),
        })
    }

    fn job_logs(&self, repo: &str, jobs: &[String]) -> String {
        failed_logs(repo, jobs)
    }

    fn comments(&self, repo: &str, number: u64) -> Result<Vec<Comment>> {
        let number = number.to_string();
        let view = gh_json(&[
            "pr",
            "view",
            &number,
            "-R",
            repo,
            "--json",
            "author,comments,reviews",
        ])?;
        // the newest hundred: on a long pull request those are the ones still to answer
        let on_code = gh_json(&[
            "api",
            &format!(
                "repos/{repo}/pulls/{number}/comments?per_page=100&sort=created&direction=desc"
            ),
        ])?;
        Ok(comments(&view, &on_code))
    }

    fn auto_merge_refusal(&self, repo: &str, base: &str) -> Result<Option<String>> {
        let settings = gh_json(&["api", &format!("repos/{repo}")])?;
        if settings["allow_auto_merge"] != true {
            return Ok(Some("the repository doesn't allow auto-merge".into()));
        }
        // Rulesets and classic branch protection are separate, and either can require checks.
        // Not being allowed to read one of them means it can't be counted on.
        let path = base.replace('/', "%2F");
        let rules =
            gh_json(&["api", &format!("repos/{repo}/rules/branches/{path}")]).unwrap_or_default();
        let ruled = rules.as_array().is_some_and(|rules| {
            rules
                .iter()
                .any(|rule| rule["type"] == "required_status_checks")
        });
        let branch = gh_json(&["api", &format!("repos/{repo}/branches/{path}")])?;
        let required = &branch["protection"]["required_status_checks"];
        let protected = ["contexts", "checks"].iter().any(|key| {
            required[key]
                .as_array()
                .is_some_and(|list| !list.is_empty())
        });
        Ok((!ruled && !protected).then(|| format!("{base} has no required checks")))
    }

    fn merge(
        &self,
        repo: &str,
        number: u64,
        head: &str,
        auto: bool,
        subject: &str,
        body: &str,
    ) -> Result<()> {
        let settings = gh_json(&["api", &format!("repos/{repo}")])?;
        let method = if settings["allow_squash_merge"] != false {
            "--squash"
        } else if settings["allow_merge_commit"] != false {
            "--merge"
        } else {
            "--rebase"
        };
        let number = number.to_string();
        let mut args = vec!["pr", "merge", &number, "-R", repo, method];
        args.extend(["--match-head-commit", head]);
        if auto {
            args.push("--auto");
        }
        // Said outright, so nothing in the description ends up in the merge commit.
        if method != "--rebase" {
            args.extend(["--subject", subject, "--body", body]);
        }
        gh(&args, "")?;
        Ok(())
    }

    fn cancel_auto_merge(&self, repo: &str, number: u64) -> Result<()> {
        let number = number.to_string();
        gh(&["pr", "merge", &number, "-R", repo, "--disable-auto"], "")?;
        Ok(())
    }

    fn wrote_issue(&self, repo: &str, number: u64) -> Result<bool> {
        let number = number.to_string();
        let author = [
            "issue",
            "view",
            &number,
            "-R",
            repo,
            "--json",
            "author",
            "--jq",
            ".author.login",
        ];
        Ok(gh(&author, "")?.trim().eq_ignore_ascii_case(&login()?))
    }

    fn pull_text(&self, repo: &str, number: u64) -> Result<PullText> {
        let number = number.to_string();
        let view = gh_json(&[
            "pr",
            "view",
            &number,
            "-R",
            repo,
            "--json",
            "title,body,url,state,author,baseRefName",
        ])?;
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        Ok(PullText {
            title: text(&view["title"]),
            body: text(&view["body"]),
            url: text(&view["url"]),
            state: text(&view["state"]),
            author: text(&view["author"]["login"]),
            base: text(&view["baseRefName"]),
        })
    }

    fn fetch_pull(&self, local: &Path, number: u64) -> Result<String> {
        let kept = format!("refs/bigpace/pull/{number}");
        let refspec = format!("+refs/pull/{number}/head:{kept}");
        // checked on arrival: these may be a stranger's objects
        let checked = "transfer.fsckObjects=true";
        git(
            local,
            &[
                "-c",
                checked,
                "fetch",
                "-q",
                "--no-tags",
                "--no-recurse-submodules",
                "origin",
                &refspec,
            ],
        )?;
        Ok(kept)
    }
}

/// GitHub gives the three kinds in two shapes. Ones without words are left out.
fn comments(view: &Value, on_code: &Value) -> Vec<Comment> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let mut said = Vec::new();
    let opener = text(&view["author"]["login"]);
    let mut add = |id: String, author: &Value, body: &Value, place: Option<String>, at: &Value| {
        let author = text(&author["login"]);
        let comment = Comment {
            id,
            own: !opener.is_empty() && author == opener,
            author,
            body: text(body).trim().to_string(),
            place,
            at: text(at),
        };
        if !comment.body.is_empty() {
            said.push(comment);
        }
    };
    for (list, at) in [("comments", "createdAt"), ("reviews", "submittedAt")] {
        for one in view[list].as_array().into_iter().flatten() {
            let id = text(&one["id"]);
            add(id, &one["author"], &one["body"], None, &one[at]);
        }
    }
    for one in on_code.as_array().into_iter().flatten() {
        let line = one["line"].as_u64().or(one["original_line"].as_u64());
        let place = one["path"].as_str().map(|path| match line {
            Some(line) => format!("{path}:{line}"),
            None => path.to_string(),
        });
        let id = format!("code-{}", one["id"]);
        add(id, &one["user"], &one["body"], place, &one["created_at"]);
    }
    said.sort_by(|a, b| a.at.cmp(&b.at));
    said
}

/// What the reviews come to. GitHub only says where the repository requires reviews, so
/// otherwise it is what each reviewer said last.
fn decision(view: &Value) -> Option<Decision> {
    let required = view["reviewDecision"].as_str().unwrap_or_default();
    match required {
        "CHANGES_REQUESTED" => return Some(Decision::ChangesRequested),
        "APPROVED" => return Some(Decision::Approved),
        _ => {}
    }
    // oldest first, so a later opinion takes the place of an earlier one
    let mut opinions = BTreeMap::new();
    for review in view["reviews"].as_array().into_iter().flatten() {
        let author = review["author"]["login"].as_str().unwrap_or_default();
        match review["state"].as_str() {
            Some("CHANGES_REQUESTED") => opinions.insert(author, Decision::ChangesRequested),
            Some("APPROVED") => opinions.insert(author, Decision::Approved),
            Some("DISMISSED") => opinions.remove(author),
            // a comment changes nobody's mind
            _ => None,
        };
    }
    if opinions.values().any(|&o| o == Decision::ChangesRequested) {
        Some(Decision::ChangesRequested)
    } else if required == "REVIEW_REQUIRED" {
        // approved by somebody, and still not by enough
        None
    } else {
        opinions.values().next().copied()
    }
}

/// What a pull request's checks add up to. Check runs and commit statuses are shaped differently.
fn verdict(checks: &[Value]) -> Ci {
    let name = |check: &Value| {
        check["name"]
            .as_str()
            .or_else(|| check["context"].as_str())
            .unwrap_or("a check")
            .to_string()
    };
    let (mut failed, mut halted, mut pending) = (Vec::new(), Vec::new(), false);
    for check in checks {
        let result = match check["state"].as_str() {
            Some(state) => state,
            None if check["status"] != "COMPLETED" => "PENDING",
            None => check["conclusion"].as_str().unwrap_or("PENDING"),
        };
        match result {
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => {}
            "FAILURE" | "ERROR" | "TIMED_OUT" | "STARTUP_FAILURE" => failed.push(name(check)),
            "CANCELLED" | "ACTION_REQUIRED" | "STALE" => halted.push(name(check)),
            _ => pending = true,
        }
    }
    // wait for everything, so a failing round sees all that is wrong
    if pending {
        Ci::Pending
    } else if !failed.is_empty() {
        Ci::Failed(format!("Failed: {}", failed.join(", ")))
    } else if !halted.is_empty() {
        Ci::Halted(halted.join(", "))
    } else if checks.is_empty() {
        Ci::None
    } else {
        Ci::Passed
    }
}

/// The failed GitHub Actions jobs. Other services only give a name.
fn failed_jobs(checks: &[Value]) -> Vec<String> {
    checks
        .iter()
        .filter(|check| check["conclusion"] == "FAILURE")
        .filter_map(|check| {
            let (_, job) = check["detailsUrl"].as_str()?.split_once("/job/")?;
            Some(job.split(['?', '#']).next().unwrap_or(job).to_string())
        })
        .collect()
}

fn failed_logs(repo: &str, jobs: &[String]) -> String {
    let mut logs = String::new();
    for job in jobs {
        let args = ["run", "view", "--job", job, "-R", repo, "--log-failed"];
        if let Ok(log) = gh(&args, "") {
            logs.push_str(&log);
        }
    }
    let mut start = logs.len().saturating_sub(LOG_KEPT);
    while !logs.is_char_boundary(start) {
        start += 1;
    }
    logs.split_off(start)
}

/// "owner/name" from the address of a GitHub remote.
pub fn repo_from_url(url: &str) -> Option<String> {
    let path = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|start| url.trim().strip_prefix(start))?;
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    let (owner, name) = path.split_once('/')?;
    (!owner.is_empty() && !name.is_empty() && !name.contains('/')).then(|| path.to_string())
}

/// The list under a "Done when" or "Acceptance criteria" heading of an issue.
pub fn done_when(body: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut inside = false;
    for line in body.lines().map(str::trim) {
        let heading = line
            .trim_matches(|c: char| matches!(c, '#' | '*' | '_' | ':') || c.is_whitespace())
            .to_lowercase();
        if heading == "done when" || heading == "acceptance criteria" {
            inside = true;
            continue;
        }
        if !inside || line.is_empty() {
            continue;
        }
        match list_item(line) {
            Some(item) => items.push(item.to_string()),
            // the next heading or paragraph ends the list
            None => inside = false,
        }
    }
    items
}

fn list_item(line: &str) -> Option<&str> {
    let numbered = || {
        let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
        (rest.len() < line.len()).then(|| rest.strip_prefix(". ").or(rest.strip_prefix(") ")))?
    };
    let item = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(numbered)?;
    let item = ["[ ]", "[x]", "[X]"]
        .iter()
        .find_map(|mark| item.strip_prefix(mark))
        .unwrap_or(item)
        .trim();
    (!item.is_empty()).then_some(item)
}

/// Markdown that can't notify anyone or close an issue: mentions and issue references that an
/// agent or an issue wrote are shown as code.
pub fn quiet(text: &str) -> String {
    // a mark without a partner would let what follows it pass as code
    let text = if text.matches('`').count() % 2 == 1 {
        text.replace('`', "'")
    } else {
        text.to_string()
    };
    let reference = |word: &str| {
        let after = |mark: char, then: fn(char) -> bool| {
            word.split(mark).skip(1).any(|rest| rest.starts_with(then))
        };
        after('@', |c| c.is_ascii_alphanumeric())
            || after('#', |c| c.is_ascii_digit())
            || word.to_ascii_lowercase().contains("gh-")
            || word.contains("/issues/")
            || word.contains("/pull/")
    };
    text.split('`')
        .enumerate()
        .map(|(index, part)| {
            // odd parts are already code
            if index % 2 == 1 {
                return part.to_string();
            }
            part.split_inclusive(char::is_whitespace)
                .map(|piece| {
                    let word = piece.trim_end();
                    if reference(word) {
                        format!("`{word}`{}", &piece[word.len()..])
                    } else {
                        piece.to_string()
                    }
                })
                .collect()
        })
        .collect::<Vec<_>>()
        .join("`")
}

/// The same for titles and commit messages, where code marks don't work.
pub fn plain(text: &str) -> String {
    text.replace(['@', '#'], "")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// The part of reading a pull request that needs no GitHub: a bare folder stands in for it.
    #[test]
    fn a_pull_requests_commits_are_fetched_from_origin() {
        let folder = tempfile::tempdir().unwrap();
        let (origin, clone) = (folder.path().join("origin"), folder.path().join("clone"));
        std::fs::create_dir_all(&origin).unwrap();
        git(&origin, &["init", "-q", "--bare"]).unwrap();
        git(folder.path(), &["clone", "-q", "origin", "clone"]).unwrap();
        let who = ["-c", "user.name=Sam", "-c", "user.email=sam@example.com"];
        let commit = ["commit", "-q", "--allow-empty", "-m", "theirs"];
        git(&clone, &[&who[..], &commit[..]].concat()).unwrap();
        // where GitHub keeps a pull request's head, also one from a fork
        git(&clone, &["push", "-q", "origin", "HEAD:refs/pull/7/head"]).unwrap();

        let kept = Gh.fetch_pull(&clone, 7).unwrap();
        let head = git(&clone, &["rev-parse", "HEAD"]).unwrap();
        assert_eq!(git(&clone, &["rev-parse", &kept]).unwrap(), head);
    }

    #[test]
    fn drafts_are_not_waiting_for_a_review() {
        let listing = json!([
            {"number": 1, "title": "a", "author": {"login": "sam"}, "headRefOid": "abc"},
            {"number": 2, "title": "b", "isDraft": true},
        ]);
        let found = requested(&listing);
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].author.as_str(), found[0].head.as_str()),
            ("sam", "abc")
        );
    }

    #[test]
    fn a_failure_is_explained_even_when_the_command_said_nothing() {
        let failed = |code, stderr: &str, timed_out| {
            why_it_failed(&Finished {
                code,
                stderr: stderr.into(),
                timed_out,
            })
        };
        assert_eq!(
            failed(Some(1), " no such pull request \n", false),
            "no such pull request"
        );
        assert_eq!(
            failed(Some(4), "", false),
            "it ended with code 4 and said nothing"
        );
        assert!(failed(None, "", true).starts_with("it took longer than"));
    }

    #[test]
    fn a_pull_request_says_what_holds_it() {
        let open = json!([
            {"number": 1, "title": "a", "reviewDecision": "", "reviewRequests": [{"login": "kim"}]},
            {"number": 2, "title": "b", "reviewDecision": "CHANGES_REQUESTED",
                "mergeable": "CONFLICTING",
                "statusCheckRollup": [{"name": "ci", "status": "COMPLETED",
                    "conclusion": "FAILURE"}]},
            // nobody was asked, and a draft isn't waiting for anyone
            {"number": 3, "title": "c", "reviewDecision": "", "reviewRequests": []},
            {"number": 4, "title": "d", "isDraft": true, "reviewDecision": "REVIEW_REQUIRED"},
            {"number": 5, "title": "e", "reviewDecision": "APPROVED",
                "reviewRequests": [{"login": "sam"}]},
        ]);
        let merged = json!([{"number": 6, "title": "f"}]);
        let found = pulls(&open, &merged);
        let held = |number: u64| {
            found
                .iter()
                .find(|pull| pull.number == number)
                .unwrap()
                .held
                .join(", ")
        };
        assert_eq!(held(1), "waits for a review");
        assert_eq!(
            held(2),
            "changes were requested, conflicts with its base branch, checks are failing"
        );
        assert_eq!([held(3), held(4), held(5)], ["", "", ""]);
        assert!(found[5].merged && !found[0].merged);
    }

    #[test]
    fn comments_of_all_three_kinds_are_read_oldest_first() {
        let view = json!({
            "author": {"login": "kim"},
            "comments": [{"id": "IC_1", "author": {"login": "sam"}, "body": " Second. ",
                "createdAt": "2026-01-02T00:00:00Z"}],
            "reviews": [
                {"id": "PRR_1", "author": {"login": "kim"}, "body": "Third.",
                    "submittedAt": "2026-01-03T00:00:00Z"},
                // an approval without words
                {"id": "PRR_2", "author": {"login": "kim"}, "body": "",
                    "submittedAt": "2026-01-04T00:00:00Z"},
            ],
        });
        let on_code = json!([{"id": 7, "user": {"login": "sam"}, "body": "First.",
            "path": "src/a.rs", "line": null, "original_line": 3,
            "created_at": "2026-01-01T00:00:00Z"}]);
        let said = comments(&view, &on_code);
        let words: Vec<&str> = said.iter().map(|c| c.body.as_str()).collect();
        assert_eq!(words, ["First.", "Second.", "Third."]);
        assert_eq!(said[0].id, "code-7");
        let own: Vec<bool> = said.iter().map(|c| c.own).collect();
        assert_eq!(own, [false, false, true]);
        assert_eq!(said[0].place.as_deref(), Some("src/a.rs:3"));
    }

    #[test]
    fn reviews_come_to_what_each_reviewer_said_last() {
        let by = |who: &str, state: &str| json!({"author": {"login": who}, "state": state});
        let of = |required: &str, reviews: Vec<Value>| {
            decision(&json!({"reviewDecision": required, "reviews": reviews}))
        };
        assert_eq!(of("", vec![]), None);
        let asked = vec![by("sam", "CHANGES_REQUESTED"), by("sam", "COMMENTED")];
        assert_eq!(of("", asked.clone()), Some(Decision::ChangesRequested));
        let then_approved = [asked, vec![by("sam", "APPROVED")]].concat();
        assert_eq!(of("", then_approved.clone()), Some(Decision::Approved));
        assert_eq!(of("REVIEW_REQUIRED", then_approved), None);
        let dismissed = vec![by("kim", "APPROVED"), by("kim", "DISMISSED")];
        assert_eq!(of("", dismissed), None);
        assert_eq!(of("APPROVED", vec![]), Some(Decision::Approved));
    }

    #[test]
    fn github_remotes_are_recognised() {
        for url in [
            "https://github.com/me/tool.git",
            "https://github.com/me/tool",
            "git@github.com:me/tool.git",
            "ssh://git@github.com/me/tool",
        ] {
            assert_eq!(repo_from_url(url).as_deref(), Some("me/tool"), "{url}");
        }
        assert_eq!(repo_from_url("https://gitlab.com/me/tool"), None);
        assert_eq!(repo_from_url("https://github.com/me"), None);
    }

    #[test]
    fn done_when_is_read_from_an_issue() {
        let body = "It breaks.\n\n## Done when\n\n- [ ] it works\n- [x] it is tested\n2. it is fast\n\n## Notes\n- not this";
        assert_eq!(done_when(body), ["it works", "it is tested", "it is fast"]);
        let bold = "**Acceptance criteria:**\n* one\nThen some talk.\n* not this";
        assert_eq!(done_when(bold), ["one"]);
        assert!(done_when("- a list without a heading").is_empty());
    }

    #[test]
    fn written_text_cannot_mention_or_close_anything() {
        assert_eq!(
            quiet("fixes #12, ask @sam\nsee `#3` and C# too"),
            "fixes `#12,` ask `@sam`\nsee `#3` and C# too"
        );
        assert_eq!(
            quiet("closes https://github.com/a/b/issues/4"),
            "closes `https://github.com/a/b/issues/4`"
        );
        assert_eq!(quiet("a ` then @sam"), "a ' then `@sam`");
        assert_eq!(plain("Fix #4 for @sam"), "Fix 4 for sam");
    }

    #[test]
    fn checks_add_up() {
        let run = |conclusion: &str| json!({"name": "ci", "status": "COMPLETED", "conclusion": conclusion});
        let running = json!({"name": "ci", "status": "IN_PROGRESS", "conclusion": ""});
        assert_eq!(verdict(&[]), Ci::None);
        assert_eq!(verdict(&[run("SUCCESS"), run("SKIPPED")]), Ci::Passed);
        assert_eq!(verdict(&[run("FAILURE"), running]), Ci::Pending);
        assert_eq!(
            verdict(&[run("SUCCESS"), run("FAILURE")]),
            Ci::Failed("Failed: ci".into())
        );
        assert_eq!(verdict(&[run("CANCELLED")]), Ci::Halted("ci".into()));
        let status = json!({"context": "deploy", "state": "PENDING"});
        assert_eq!(verdict(&[status]), Ci::Pending);
    }
}
