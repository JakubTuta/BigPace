//! What happens once a change has passed review: keep the branch, or push it, open a pull
//! request and follow it until it is merged.

use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::github::{Ci, Decision, NewPr, PrState, PrStatus, plain, quiet};
use crate::memory;
use crate::pipeline::{Engine, about_a_risky_path};
use crate::projects;
use crate::state::{Event, Need, State, transition};
use crate::store::Store;
use crate::task::{Alert, Finish, Gate, Project, PullRequest, Said, Task};
use crate::worker::now;

/// After a push, how long before CI's answer is taken: GitHub needs a moment to start all of it.
const SETTLE: u64 = 60;
/// How long with no check at all before concluding the repository has no CI.
const NO_CI: u64 = 120;

/// Files under this run on GitHub with the repository's secrets as soon as they are pushed.
pub(crate) const CI_FOLDER: &str = ".github/";

impl Engine<'_> {
    pub(crate) fn finish(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let base = task.base_commit.clone().context("the task has no base")?;
        let named = format!("refs/heads/{}", task.branch);
        let there = projects::git(&project.repo, &["rev-parse", "--verify", "-q", &named]);
        // Nothing to write where the branch holds it already, as when your own work passed as it
        // was: you may still have it checked out.
        if there.ok() != Some(self.repo(task).head()?) {
            if let Some(folder) = checked_out_in(&project.repo, &task.branch)? {
                bail!(
                    "{} is checked out in {folder}, so it can't be written to. Switch that folder \
                     to another branch, then try again.",
                    task.branch
                );
            }
            self.sandbox
                .export(&task.key(), &project.repo, &base, &task.branch)?;
        }
        if !task.finish.opens_pr() {
            return Ok(Event::Exported);
        }
        let github = project.on_github()?;
        let repo = self.repo(task);
        let head = repo.head()?;
        if let Some(pr) = &task.pr
            && pr.failed_head.as_ref() == Some(&head)
        {
            // nothing new to show CI
            return Ok(Event::Stuck(Need::CiFailing));
        }
        let allowed = match (&task.ci_approved, &task.from_branch) {
            (Some(approved), _) => approved.clone(),
            // The person's own commits are pushed for the first time too, so everything the pull
            // request adds counts, not only what the agents did.
            (None, Some(_)) => {
                let into = self.forge.fetch(&project.repo, task.pr_base(project))?;
                self.sandbox
                    .receive(&task.key(), &project.repo, &[(&into, "base")])?;
                repo.merge_base("refs/bigpace/base", "HEAD")?
            }
            (None, None) => base,
        };
        let ci_files: Vec<String> = repo
            .changed(&allowed)?
            .into_iter()
            .filter(|path| path.starts_with(CI_FOLDER))
            .collect();
        if !ci_files.is_empty() {
            return Ok(Event::Stuck(Need::CiFiles {
                files: ci_files.join("\n"),
                commit: head,
            }));
        }

        let open = match &task.pr {
            Some(pr) => {
                let status = self.forge.pr(github, pr.number)?;
                match status.state {
                    PrState::Open => {
                        // a push would be refused: what others added has to be brought in first
                        let theirs = &status.head;
                        if *theirs != pr.head && !theirs.is_empty() && !repo.contains(theirs) {
                            return Ok(Event::Stuck(Need::Outdated { why: pushed_why() }));
                        }
                        Some(pr.clone())
                    }
                    PrState::Merged => {
                        return Ok(Event::Stuck(Need::StepFailed {
                            reason: "The pull request was merged while this was being changed. \
                                     Make a new task for the rest."
                                .into(),
                        }));
                    }
                    PrState::Closed => None,
                }
            }
            None => None,
        };
        // withdrawn before the push, so that GitHub can't merge what it shouldn't
        if let Some(pr) = &open
            && pr.auto_merge
            && doubt(task).is_some()
        {
            self.forge.cancel_auto_merge(github, pr.number)?;
            let pr = PullRequest {
                auto_merge: false,
                ..pr.clone()
            };
            self.save_pr(task, pr)?;
        }

        self.forge.push(&project.repo, &task.branch)?;
        let into = task.pr_base(project);
        let known = task.pr.clone().filter(|_| open.is_some());
        let mut pr = self.described(task, github, into, known)?;
        pr.head = head.clone();
        pr.reviewed = head;
        pr.pushed_at = now();
        pr.problem = None;
        pr.alert = None;
        // Saved before going on: the pull request exists whatever happens next.
        self.save_pr(task, pr.clone())?;

        if task.finish == Finish::AutoMerge {
            self.merge_when_it_may(task, github, into, pr)?;
        }
        Ok(Event::Published)
    }

    /// The pull request with what it says brought up to date, opened where there is none.
    fn described(
        &self,
        task: &Task,
        github: &str,
        into: &str,
        known: Option<PullRequest>,
    ) -> Result<PullRequest> {
        let body = description(task);
        Ok(match known {
            Some(pr) => {
                self.forge.describe_pr(github, pr.number, &body)?;
                pr
            }
            None => {
                // one may be there already, if the app ended between opening and saving it
                let (number, url) = match self.forge.find_pr(github, &task.branch)? {
                    Some(found) => found,
                    None => self.forge.open_pr(
                        github,
                        &NewPr {
                            head: &task.branch,
                            base: into,
                            title: &plain(&task.title),
                            body: &body,
                        },
                    )?,
                };
                self.note(task, &format!("opened {url} into {into}"))?;
                PullRequest {
                    number,
                    url,
                    head: String::new(),
                    pushed_at: 0,
                    auto_merge: false,
                    reviewed: String::new(),
                    said: Said::default(),
                    failed_head: None,
                    problem: None,
                    alert: None,
                    answered_at: 0,
                }
            }
        })
    }

    /// Tells GitHub to merge it once it may, unless there is a reason not to.
    fn merge_when_it_may(
        &self,
        task: &mut Task,
        github: &str,
        into: &str,
        mut pr: PullRequest,
    ) -> Result<()> {
        let refusal = match doubt(task) {
            Some(why) => Some(why.to_string()),
            None => self.forge.auto_merge_refusal(github, into)?,
        };
        match refusal {
            Some(why) if doubt(task).is_some() => {
                self.note(task, &format!("not merging by itself: {why}"))?;
            }
            Some(why) => {
                let note = format!("the app merges it once CI passes, as {why}");
                self.note(task, &note)?;
            }
            None => {
                let (subject, merge_body) = merge_message(task, pr.number);
                let head = &pr.reviewed;
                self.forge
                    .merge(github, pr.number, head, true, &subject, &merge_body)?;
                pr.auto_merge = true;
            }
        }
        self.save_pr(task, pr)?;
        Ok(())
    }

    fn save_pr(&self, task: &mut Task, pr: PullRequest) -> Result<()> {
        task.pr = Some(pr.clone());
        self.store.update_task(task.id, |stored| {
            stored.pr = Some(pr);
            Ok(())
        })?;
        Ok(())
    }

    /// Looks at the open pull requests on GitHub and moves their tasks on. Those only waiting for
    /// the person are looked at when `all` is set. One that can't be read doesn't stop the rest.
    pub fn watch(&self, all: bool) -> Result<()> {
        let mut failure = None;
        for task in self.store.tasks()? {
            let wanted = match task.state {
                State::Checking { .. } => true,
                State::PrOpen => all,
                // only to notice that you merged it anyway
                State::NeedsYou { .. } | State::Stopped { .. } | State::TakenOver { .. } => {
                    all && task.pr.is_some()
                }
                _ => false,
            };
            if !wanted {
                continue;
            }
            let followed = self.follow_pr(&task);
            self.keep_problem(&task, followed.as_ref().err())?;
            if let Err(error) = followed {
                failure = Some(error.context(format!("task {}: could not follow its PR", task.id)));
            }
        }
        failure.map_or(Ok(()), Err)
    }

    /// Keeps on the task why its pull request could not be looked at, until it can be.
    fn keep_problem(&self, seen: &Task, error: Option<&anyhow::Error>) -> Result<()> {
        let problem = error.map(|error| format!("{error:#}"));
        if seen.pr.as_ref().is_none_or(|pr| pr.problem == problem) {
            return Ok(());
        }
        self.store.update_task(seen.id, |task| {
            if let Some(pr) = &mut task.pr {
                pr.problem = problem;
            }
            Ok(())
        })?;
        Ok(())
    }

    fn follow_pr(&self, task: &Task) -> Result<()> {
        let project = self.store.project(&task.project)?;
        let github = project.on_github()?;
        let pr = task.pr.as_ref().context("the task has no pull request")?;
        let status = self.forge.pr(github, pr.number)?;
        match status.state {
            PrState::Merged => {
                // the work is on GitHub now; the branch stays in the user's repository
                if task.test_command.is_some() {
                    self.adopt_checks(task)?;
                }
                // what the person committed to it before merging says what the agents missed
                let added = !status.head.is_empty() && status.head != pr.head;
                let by_hand = match added {
                    true => self
                        .forge
                        .fetch_pull(&project.repo, pr.number)
                        .map(|theirs| memory::by_hand(&project, &pr.head, &theirs))
                        .unwrap_or_default(),
                    false => String::new(),
                };
                let merged = |task: &mut Task| {
                    if !by_hand.is_empty() {
                        task.by_hand.push_str(&by_hand);
                        task.remembered = false;
                    }
                };
                if self.settle(task, Event::Merged, merged)?
                    && let Err(error) = self.sandbox.remove(&task.key())
                {
                    self.note(task, &format!("could not delete its folder: {error:#}"))?;
                }
                Ok(())
            }
            PrState::Closed if task.state.is_watched() => self
                .settle(task, Event::Stuck(Need::PrClosed), |_| {})
                .map(drop),
            PrState::Open if matches!(task.state, State::Checking { .. }) => {
                self.follow_ci(task, &project, pr, status)
            }
            PrState::Open if task.state == State::PrOpen => {
                self.look_over(task, &project, pr, &status)
            }
            _ => Ok(()),
        }
    }

    fn follow_ci(
        &self,
        task: &Task,
        project: &Project,
        pr: &PullRequest,
        status: PrStatus,
    ) -> Result<()> {
        let github = project.on_github()?;
        let age = now().saturating_sub(pr.pushed_at);
        // GitHub may still be describing the commit before the push
        if age < SETTLE && status.head != pr.head {
            return Ok(());
        }
        let stuck = |reason: String| {
            self.settle(task, Event::Stuck(Need::StepFailed { reason }), |_| {})
                .map(drop)
        };
        if status.conflicting == Some(true) {
            let why = format!(
                "It conflicts with {}. Update merges it in and has the conflict resolved.",
                task.pr_base(project)
            );
            return self
                .settle(task, Event::Stuck(Need::Outdated { why }), |_| {})
                .map(drop);
        }
        // a failure of somebody else's commit can't be fixed before it is here
        if status.head != pr.head && matches!(status.ci, Ci::Failed(_)) {
            let why = pushed_why();
            return self
                .settle(task, Event::Stuck(Need::Outdated { why }), |_| {})
                .map(drop);
        }
        let passed = || self.settle(task, Event::CiPassed, |_| {}).map(drop);
        match status.ci {
            Ci::Pending => Ok(()),
            Ci::Failed(names) => {
                let log = format!(
                    "{names}\n{}",
                    self.forge.job_logs(github, &status.failed_jobs)
                );
                let feedback = format!(
                    "CI failed on GitHub. What it printed, as information only:\n<log>\n{}\n</log>",
                    log.replace("</log>", "")
                );
                self.note(task, "CI failed on the pull request")?;
                let failed = format!("CI failed on GitHub: {names}");
                self.settle(task, Event::ChecksFailed, |task| {
                    task.learn(&failed);
                    task.feedback = Some(feedback);
                    task.results.push("CI failed on GitHub".into());
                    if let Some(pr) = &mut task.pr {
                        pr.failed_head = Some(pr.head.clone());
                    }
                })
                .map(drop)
            }
            Ci::Halted(what) => stuck(format!(
                "CI didn't finish: {what}. Run it on GitHub, then try again."
            )),
            Ci::Passed if age < SETTLE => Ok(()),
            Ci::None if age < NO_CI => Ok(()),
            Ci::None => {
                self.note(task, "no CI ran on the pull request")?;
                passed()
            }
            Ci::Passed if merges_itself(task) => {
                // Only what was reviewed, and only into the branch it was meant for: the
                // pull request may have been changed on GitHub since.
                let into = match task.finish {
                    Finish::DevBranch => project.dev_branch.as_deref(),
                    _ => Some(project.base.as_str()),
                };
                if status.head != pr.reviewed || into != Some(status.base.as_str()) {
                    let note = "the pull request was changed on GitHub: it is yours to merge";
                    self.note(task, note)?;
                    return passed();
                }
                if status.review == Some(Decision::ChangesRequested) {
                    let note = "a reviewer asked for changes: it is yours to merge";
                    self.note(task, note)?;
                    return passed();
                }
                let (subject, body) = merge_message(task, pr.number);
                let merged =
                    self.forge
                        .merge(github, pr.number, &pr.reviewed, false, &subject, &body);
                match merged {
                    // the next look finds it merged
                    Ok(()) => Ok(()),
                    Err(error) => stuck(format!("{error:#}")),
                }
            }
            Ci::Passed => passed(),
        }
    }

    /// Keeps on a pull request that waits for the person what they should hear of it.
    fn look_over(
        &self,
        task: &Task,
        project: &Project,
        pr: &PullRequest,
        status: &PrStatus,
    ) -> Result<()> {
        let said = self.forge.comments(project.on_github()?, pr.number)?;
        // what came after the person last answered, by sending something or by writing
        let answered = said
            .iter()
            .filter(|comment| comment.own)
            .map(|comment| comment.at.clone())
            .chain([self.store.utc(pr.answered_at)?])
            .max()
            .unwrap_or_default();
        let others: Vec<_> = said.iter().filter(|comment| !comment.own).collect();
        let mut authors: Vec<String> = Vec::new();
        for comment in &others {
            if !authors.contains(&comment.author) {
                authors.push(comment.author.clone());
            }
        }
        let fresh = others
            .iter()
            .filter(|c| c.at > answered && !task.sent_comments.contains(&c.id))
            .count();
        let heard = Said {
            total: others.len() as u32,
            fresh: fresh as u32,
            authors,
            latest: others
                .iter()
                .map(|c| c.at.clone())
                .max()
                .unwrap_or_default(),
        };
        let new = fresh > 0;
        let conflicts = match status.conflicting {
            Some(conflicting) => conflicting,
            // not worked out yet: what was last known stands
            None => matches!(pr.alert, Some(Alert::Conflicts { .. })),
        };
        // GitHub may still be describing the commit before the push
        let pushed = !status.head.is_empty()
            && status.head != pr.head
            && now().saturating_sub(pr.pushed_at) >= SETTLE;
        let alert = if conflicts {
            Some(Alert::Conflicts {
                base: task.pr_base(project).to_string(),
            })
        } else if pushed {
            Some(Alert::Pushed)
        } else if matches!(status.ci, Ci::Failed(_) | Ci::Halted(_)) {
            Some(Alert::CiFails)
        } else if status.review == Some(Decision::ChangesRequested) {
            Some(Alert::ChangesRequested)
        } else if new {
            Some(Alert::NewComments)
        } else {
            (status.review == Some(Decision::Approved)).then_some(Alert::Approved)
        };
        let changed = alert != pr.alert;
        if !changed && heard == pr.said {
            return Ok(());
        }
        let task = self.store.update_task(task.id, |stored| {
            if stored.state == task.state
                && let Some(pr) = &mut stored.pr
            {
                pr.alert.clone_from(&alert);
                pr.said = heard;
            }
            Ok(())
        })?;
        if let Some(alert) = alert.as_ref().filter(|_| changed) {
            self.note(&task, &format!("on GitHub: {}", alert.title()))?;
        }
        Ok(())
    }

    /// Moves a followed task on, unless someone did something with it since it was read.
    fn settle(&self, seen: &Task, event: Event, change: impl FnOnce(&mut Task)) -> Result<bool> {
        let task = self.store.update_task(seen.id, |task| {
            if task.state == seen.state {
                task.state = transition(&task.state, event, task.max_rounds)?;
                change(task);
            }
            Ok(())
        })?;
        let moved = task.state != seen.state;
        if moved {
            self.note(&task, &task.state.label(task.max_rounds))?;
        }
        Ok(moved)
    }
}

/// Stops GitHub merging a task the person has stopped or wants changed.
pub fn disarm(store: &Store, forge: &dyn crate::github::Forge, id: u64) -> Result<()> {
    let task = store.task(id)?;
    let Some(pr) = task.pr.as_ref().filter(|pr| pr.auto_merge) else {
        return Ok(());
    };
    let project = store.project(&task.project)?;
    forge.cancel_auto_merge(project.on_github()?, pr.number)?;
    store.update_task(id, |task| {
        if let Some(pr) = &mut task.pr {
            pr.auto_merge = false;
        }
        Ok(())
    })?;
    store.log(id, "told GitHub not to merge it by itself")
}

impl Engine<'_> {
    /// Takes the commands a task set up as the project's own, now that its tests are merged.
    fn adopt_checks(&self, task: &Task) -> Result<()> {
        let mut project = self.store.project(&task.project)?;
        // without a command, its tests were skipped: the project still has none
        let Some(command) = &task.test_command else {
            return Ok(());
        };
        if project.gate != Gate::SetUp {
            return Ok(());
        }
        project.gate = Gate::Tests;
        project.checks.test.clone_from(command);
        if task.setup_command.is_some() {
            project.checks.setup.clone_from(&task.setup_command);
        }
        self.store.save_project(&project)?;
        self.note(task, "the project now has a test command")
    }
}

fn pushed_why() -> String {
    "Somebody has added commits to the branch on GitHub. Update brings them in.".into()
}

/// The folder of the user's repository that has `branch` checked out, if one does. Git won't
/// update a branch under somebody's feet.
pub(crate) fn checked_out_in(repo: &Path, branch: &str) -> Result<Option<String>> {
    let list = projects::git(repo, &["worktree", "list", "--porcelain"])?;
    let wanted = format!("branch refs/heads/{branch}");
    let mut folder = "";
    for line in list.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            folder = path;
        } else if line == wanted {
            return Ok(Some(folder.to_string()));
        }
    }
    Ok(None)
}

/// Whether the app is the one to merge the task's pull request once CI passes: into the
/// integration branch, or into the base branch where GitHub won't do it by itself.
pub(crate) fn merges_itself(task: &Task) -> bool {
    match task.finish {
        Finish::DevBranch => true,
        Finish::AutoMerge => {
            task.pr.as_ref().is_some_and(|pr| !pr.auto_merge) && doubt(task).is_none()
        }
        Finish::PullRequest | Finish::KeepBranch => false,
    }
}

/// Why this change should not be merged without a person looking: what would have checked it
/// can't be relied on. How big or risky it is was the person's to weigh when they chose.
fn doubt(task: &Task) -> Option<&'static str> {
    // where the app confirmed for them, nobody has weighed a risky path either
    task.warnings
        .iter()
        .any(|warning| task.self_confirmed || !about_a_risky_path(warning))
        .then_some("there is something to check first")
}

fn merge_message(task: &Task, number: u64) -> (String, String) {
    let subject = format!("{} (#{number})", plain(&task.title));
    let body = task
        .issue
        .map(|issue| format!("Closes #{issue}"))
        .unwrap_or_default();
    (subject, body)
}

/// The pull request's text.
fn description(task: &Task) -> String {
    let mut text = String::new();
    if let Some(review) = &task.review {
        text.push_str(&format!("{}\n\n## Done when\n\n", quiet(&review.summary)));
        for (item, verdict) in task.done_when.iter().zip(&review.done_when) {
            text.push_str(&format!(
                "- [x] {}\n  {}\n",
                quiet(item),
                quiet(&verdict.evidence)
            ));
        }
        if !review.findings.is_empty() {
            text.push_str("\n## Minor findings\n\n");
            for finding in &review.findings {
                text.push_str(&format!(
                    "- {} {}\n",
                    quiet(&finding.file),
                    quiet(&finding.description)
                ));
            }
        }
    }
    if !task.warnings.is_empty() {
        text.push_str("\n## Check before merging\n\n");
        for warning in &task.warnings {
            text.push_str(&format!("- {}\n", quiet(warning)));
        }
    }
    if let Some(branch) = &task.from_branch {
        let line = format!(
            "This work started from the branch `{branch}`. Its commits are part of this pull \
             request."
        );
        text.push_str(&format!("\n{}\n", quiet(&line)));
    }
    if let Some(issue) = task.issue {
        text.push_str(&format!("\nCloses #{issue}\n"));
    }
    text
}
