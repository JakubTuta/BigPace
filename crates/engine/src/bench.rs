//! Measures the reviewer on changes whose mistakes are already known. A case is such a change, run
//! through the same review step a task goes through, so what improves that step shows here.
//! Everything, the cases included, is in the bench's own folder: nothing about the code of a
//! case ends up in a repository.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::agent::AgentRunner;
use crate::checks;
use crate::github::Forge;
use crate::models::{self, Role};
use crate::pipeline::{ALWAYS_EXCLUDED, Engine};
use crate::projects;
use crate::sandbox::{Profile, Sandbox};
use crate::state::{Event, State};
use crate::stats::Total;
use crate::store::{self, Store};
use crate::task::{Checks, Effort, Plan, Project, Review, Size, Task};
use crate::tools;

/// Far from any real task's number: the sandbox has one folder per number, whoever asks.
const FIRST_ID: u64 = 9_000_000;
/// The branch of a case's copy that holds the change.
const BRANCH: &str = "bench";

/// A change with mistakes that are known.
#[derive(Debug, Clone, Deserialize)]
pub struct Case {
    /// The name of the case's file.
    #[serde(skip)]
    pub name: String,
    /// A repository on this PC that holds both commits. It is copied, never changed.
    pub repo: PathBuf,
    /// The commit the change was made on, and the one that holds it.
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub size: Size,
    pub checks: Checks,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub issue: Option<u64>,
    pub done_when: Vec<String>,
    /// What the reviewer of the real task had, where there was a plan.
    #[serde(default)]
    pub plan: Option<Plan>,
    /// What a good review finds. Matched with the findings by whoever reads them.
    pub mistakes: Vec<String>,
}

/// What one review of a case came to.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Outcome {
    pub case: String,
    /// Which version of the reviewer this was.
    pub label: String,
    pub review: Review,
    /// Whether the change would have gone through.
    pub passed: bool,
    pub model: String,
    pub effort: Effort,
    pub seconds: f64,
    pub output_tokens: u64,
    pub cost_usd: f64,
    /// Percentage points of the 5-hour window its runs moved, whatever else used it then.
    pub points: f64,
}

impl Outcome {
    /// Findings that send work back, a "Done when" item that isn't met among them.
    pub fn blocking(&self) -> usize {
        let unmet = self.review.done_when.iter().filter(|v| !v.met).count();
        unmet + self.review.findings.iter().filter(|f| f.blocking).count()
    }
}

/// What the bench works with: a store and a folder of its own, never the app's.
pub struct Bench<'a> {
    pub folder: &'a Path,
    pub store: &'a Store,
    pub sandbox: &'a dyn Sandbox,
    pub agent: &'a dyn AgentRunner,
    pub forge: &'a dyn Forge,
    pub say: &'a dyn Fn(&str),
}

impl Bench<'_> {
    /// Reviews the cases named, or all of them, until `budget` points of the 5-hour window have
    /// gone into this bench, in this run and earlier ones.
    pub fn run(&self, only: &[String], label: &str, budget: f64) -> Result<Vec<Outcome>> {
        ensure!(
            !label.is_empty()
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
            "a label is letters, digits, - and _"
        );
        let mut cases = cases(self.folder)?;
        if !only.is_empty() {
            for name in only {
                ensure!(
                    cases.iter().any(|case| &case.name == name),
                    "there is no case called {name}"
                );
            }
            cases.retain(|case| only.contains(&case.name));
        }
        ensure!(
            !cases.is_empty(),
            "there are no cases in {}",
            self.folder.join("cases").display()
        );
        let mut done = Vec::new();
        for case in cases {
            let used = used(&outcomes(self.folder)?);
            if used >= budget {
                (self.say)(&format!(
                    "Stopping: {used:.0} of {budget:.0} points of the 5-hour window are used."
                ));
                break;
            }
            (self.say)(&format!("{} ({used:.0} points used so far)", case.name));
            let outcome = self
                .review(&case, label)
                .with_context(|| format!("case {}", case.name))?;
            (self.say)(&format!(
                "  {} blocking, {} findings in all, {:.1} minutes, {:.0} points",
                outcome.blocking(),
                outcome.review.findings.len(),
                outcome.seconds / 60.0,
                outcome.points
            ));
            done.push(outcome);
        }
        Ok(done)
    }

    fn review(&self, case: &Case, label: &str) -> Result<Outcome> {
        let project = self.project(case)?;
        self.store.save_project(&project)?;
        // a number of its own each time, so that no earlier run is taken for this one
        let id = self.next_id()?;
        let mut task = Task::new(
            id,
            project.name.clone(),
            case.title.clone(),
            case.done_when.clone(),
            case.size,
        );
        task.description.clone_from(&case.description);
        task.issue = case.issue;
        task.plan.clone_from(&case.plan);
        let key = task.key();
        let start = format!("refs/heads/{BRANCH}");
        self.sandbox.create(&key, &project.repo, &start, BRANCH)?;
        let outcome = self.in_folder(case, label, &project, task);
        // a failure to tidy up must not hide what happened
        let _ = self.sandbox.remove(&key);
        outcome
    }

    fn in_folder(
        &self,
        case: &Case,
        label: &str,
        project: &Project,
        mut task: Task,
    ) -> Result<Outcome> {
        let engine = Engine {
            store: self.store,
            sandbox: self.sandbox,
            agent: self.agent,
            forge: self.forge,
            web: &crate::lookup::Http,
            logs: store::logs(self.folder),
            progress: &|_, line| (self.say)(&format!("  {line}")),
        };
        let key = task.key();
        self.sandbox.exclude(&key, ALWAYS_EXCLUDED)?;
        let repo = engine.repo(&task);
        let base = repo.resolve(&case.from)?;
        // what the pipeline has done by the time it asks for a review
        let wanted = tools::wanted(&|file| repo.show(&base, file));
        if !wanted.is_empty() {
            let got = self.sandbox.tools(&key, &wanted)?;
            ensure!(got.ok, "getting tools failed: {}", got.output);
        }
        if let Some(setup) = &project.checks.setup {
            let ran = self.sandbox.run(&key, Profile::Setup, setup)?;
            ensure!(ran.ok, "the setup command failed: {}", ran.output);
        }
        let checked = checks::run(self.sandbox, &key, &project.checks)?;
        ensure!(
            checked.passed,
            "a task is only reviewed once its checks pass, and these fail:\n{}",
            checked.report
        );
        self.sandbox.git(&key, &["checkout", "-q", "--", "."])?;

        task.base_commit = Some(base);
        task.check_report = Some(checked.report);
        task.state = State::Reviewing { round: 1 };
        let event = engine.review(&mut task, project)?;
        if let Event::LimitHit { .. } = event {
            bail!("the usage limit is reached");
        }
        let Some(review) = task.review.take() else {
            bail!("there was no review: {event:?}");
        };

        let runs = self.store.runs(task.id)?;
        let total = Total::of(&runs);
        let points = runs.iter().filter_map(|run| run.usage);
        let points = points.fold(0.0, |sum, usage| {
            sum + (usage.five_hour - usage.five_hour_start).max(0.0) * 100.0
        });
        let settings = self.store.settings()?;
        let outcome = Outcome {
            case: case.name.clone(),
            label: label.into(),
            passed: review.passes(task.done_when.len()),
            review,
            model: models::of_task(&task, &settings.models, Role::Reviewer, false).into(),
            effort: models::effort_of_task(&task, Role::Reviewer, false),
            seconds: total.seconds,
            output_tokens: total.output_tokens,
            cost_usd: total.cost_usd,
            points,
        };
        let results = self.folder.join("results").join(label);
        fs::create_dir_all(&results)?;
        let file = results.join(format!("{}.{}.json", case.name, task.id));
        fs::write(file, serde_json::to_string_pretty(&outcome)?)?;
        Ok(outcome)
    }

    /// The case as a project of the bench's store, on a copy of the repository.
    fn project(&self, case: &Case) -> Result<Project> {
        let copies = self.folder.join("repos");
        fs::create_dir_all(&copies)?;
        let copy = copies.join(&case.name);
        if !copy.exists() {
            let from = case
                .repo
                .to_str()
                .context("the repository's path is not valid text")?;
            projects::git(&copies, &["clone", "-q", "--no-checkout", from, &case.name])?;
        }
        let commit = format!("{}^{{commit}}", case.to);
        projects::git(&copy, &["rev-parse", "--verify", &commit])
            .with_context(|| format!("there is no commit {}", case.to))?;
        projects::git(
            &copy,
            &["update-ref", &format!("refs/heads/{BRANCH}"), &case.to],
        )?;
        Ok(serde_json::from_value(json!({
            "name": case.name,
            "repo": copy,
            "base": BRANCH,
            "checks": case.checks,
            "author_name": "Big Pace bench",
            "author_email": "bench@localhost",
        }))?)
    }

    fn next_id(&self) -> Result<u64> {
        let mut id = FIRST_ID + 1;
        while !self.store.history(id)?.is_empty() {
            id += 1;
        }
        Ok(id)
    }
}

/// The cases in the bench's folder, by name.
pub fn cases(folder: &Path) -> Result<Vec<Case>> {
    let mut cases = Vec::new();
    for file in json_files(&folder.join("cases"))? {
        let text = fs::read_to_string(&file)?;
        let mut case: Case = serde_json::from_str(&text)
            .with_context(|| format!("{} is not a case", file.display()))?;
        let name = file.file_stem().and_then(|name| name.to_str());
        case.name = name.context("a case's name is not valid text")?.into();
        cases.push(case);
    }
    Ok(cases)
}

/// Every review the bench has made, by label and then case.
pub fn outcomes(folder: &Path) -> Result<Vec<Outcome>> {
    let results = folder.join("results");
    let mut labels = Vec::new();
    if results.exists() {
        for entry in fs::read_dir(&results)? {
            labels.push(entry?.path());
        }
    }
    labels.sort();
    let mut outcomes = Vec::new();
    for label in labels {
        for file in json_files(&label)? {
            let text = fs::read_to_string(&file)?;
            let outcome = serde_json::from_str(&text)
                .with_context(|| format!("{} is not a result", file.display()))?;
            outcomes.push(outcome);
        }
    }
    Ok(outcomes)
}

/// Points of the 5-hour window that have gone into the bench.
pub fn used(outcomes: &[Outcome]) -> f64 {
    outcomes.iter().map(|outcome| outcome.points).sum()
}

fn json_files(folder: &Path) -> Result<Vec<PathBuf>> {
    if !folder.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|end| end == "json") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests;
