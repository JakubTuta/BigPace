//! Everything that reaches GitHub. It runs on Windows with the user's own `git` and `gh` logins;
//! nothing here is available to agents.

mod answers;
mod gh;
mod lists;
mod text;

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use self::answers::comments;
use self::answers::decision;
use self::answers::failed_jobs;
use self::answers::verdict;
pub use self::gh::Gh;
pub use self::gh::contents;
use self::gh::gh;
use self::gh::gh_json;
pub use self::lists::Pull;
pub use self::lists::PullText;
pub use self::lists::Requested;
pub use self::lists::assigned_issues;
pub use self::lists::issue;
pub use self::lists::login;
pub use self::lists::my_open_pulls;
pub use self::lists::my_pulls;
pub use self::lists::review_requests;
pub use self::text::done_when;
pub use self::text::plain;
pub use self::text::quiet;
pub use self::text::repo_from_url;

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

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::gh::{git, why_it_failed};
    use super::lists::{pulls, requested};
    use super::*;
    use crate::process::Finished;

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
