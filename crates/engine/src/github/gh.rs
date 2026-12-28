//! The real `Forge`: the user's own `gh` and `git`.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::Value;

use super::BranchUpdate;
use super::Comment;
use super::Forge;
use super::NewPr;
use super::PrState;
use super::PrStatus;
use super::PullText;
use super::comments;
use super::decision;
use super::failed_jobs;
use super::login;
use super::repo_from_url;
use super::verdict;
use crate::process::{self, Cancel, Finished, capture};

const LIMIT: Duration = Duration::from_secs(5 * 60);

/// The end of a failing CI log that is passed to the implementer.
const LOG_KEPT: usize = 8000;

/// The real thing.
pub struct Gh;

pub(super) fn run(mut command: Command, stdin: &str) -> Result<String> {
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
pub(super) fn why_it_failed(finished: &Finished) -> String {
    match (finished.timed_out, finished.stderr.trim(), finished.code) {
        (true, _, _) => format!("it took longer than {} seconds", LIMIT.as_secs()),
        (false, "", Some(code)) => format!("it ended with code {code} and said nothing"),
        (false, "", None) => "something else ended it".into(),
        (false, said, _) => said.into(),
    }
}

pub(super) fn gh(args: &[&str], stdin: &str) -> Result<String> {
    let mut command = process::command("gh");
    command.args(args);
    run(command, stdin)
}

pub(super) fn gh_json(args: &[&str]) -> Result<Value> {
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

pub(super) fn git(local: &Path, args: &[&str]) -> Result<String> {
    let mut command = process::command("git");
    command.arg("-C").arg(local).args(args);
    run(command, "")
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
