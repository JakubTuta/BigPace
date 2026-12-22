//! Everything that reaches GitHub. It runs on Windows with the user's own `git` and `gh` logins;
//! nothing here is available to agents.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::Value;

use crate::process::{self, Cancel, capture};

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
    pub conflicting: bool,
    pub ci: Ci,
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
    /// Pushes a local branch. Never forced.
    fn push(&self, local: &Path, branch: &str) -> Result<()>;
    /// The open pull request from this branch, as number and address.
    fn find_pr(&self, repo: &str, head: &str) -> Result<Option<(u64, String)>>;
    fn open_pr(&self, repo: &str, pr: &NewPr) -> Result<(u64, String)>;
    fn describe_pr(&self, repo: &str, number: u64, body: &str) -> Result<()>;
    fn pr(&self, repo: &str, number: u64) -> Result<PrStatus>;
    /// Why GitHub can't be left to merge into `base`, or nothing if it can.
    fn auto_merge_refusal(&self, repo: &str, base: &str) -> Result<Option<String>>;
    /// Merges now, or with `auto` once GitHub's rules are met.
    fn merge(&self, repo: &str, number: u64, auto: bool, subject: &str, body: &str) -> Result<()>;
    fn cancel_auto_merge(&self, repo: &str, number: u64) -> Result<()>;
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
        bail!("{what} failed: {}", finished.stderr.trim());
    }
    Ok(String::from_utf8_lossy(&stdout).into_owned())
}

fn gh(args: &[&str], stdin: &str) -> Result<String> {
    let mut command = process::command("gh");
    command.args(args);
    run(command, stdin)
}

fn gh_json(args: &[&str]) -> Result<Value> {
    Ok(serde_json::from_str(&gh(args, "")?)?)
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

/// The number at the end of a pull request's address.
fn number_in(url: &str) -> Result<u64> {
    url.rsplit('/')
        .next()
        .and_then(|last| last.parse().ok())
        .with_context(|| format!("there is no pull request number in {url}"))
}

impl Forge for Gh {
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
            "state,headRefOid,baseRefName,mergeable,statusCheckRollup",
        ])?;
        let state = match view["state"].as_str() {
            Some("MERGED") => PrState::Merged,
            Some("CLOSED") => PrState::Closed,
            _ => PrState::Open,
        };
        let empty = Vec::new();
        let checks = view["statusCheckRollup"].as_array().unwrap_or(&empty);
        let mut ci = verdict(checks);
        if let Ci::Failed(names) = &ci {
            let logs = failed_logs(repo, checks);
            ci = Ci::Failed(format!("{names}\n{logs}"));
        }
        Ok(PrStatus {
            state,
            head: view["headRefOid"].as_str().unwrap_or_default().to_string(),
            base: view["baseRefName"].as_str().unwrap_or_default().to_string(),
            conflicting: view["mergeable"] == "CONFLICTING",
            ci,
        })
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

    fn merge(&self, repo: &str, number: u64, auto: bool, subject: &str, body: &str) -> Result<()> {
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

/// The logs of failed GitHub Actions jobs. Other services only give a name.
fn failed_logs(repo: &str, checks: &[Value]) -> String {
    let mut logs = String::new();
    for check in checks
        .iter()
        .filter(|check| check["conclusion"] == "FAILURE")
    {
        let job = check["detailsUrl"]
            .as_str()
            .and_then(|url| url.split_once("/job/"))
            .map(|(_, job)| job.split(['?', '#']).next().unwrap_or(job));
        if let Some(job) = job
            && let Ok(log) = gh(
                &["run", "view", "--job", job, "-R", repo, "--log-failed"],
                "",
            )
        {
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
