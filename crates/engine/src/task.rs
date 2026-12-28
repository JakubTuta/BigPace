//! What is stored about projects and tasks, and the structured answers agents give.

use std::path::PathBuf;

use anyhow::Context;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::state::State;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Small,
    #[default]
    Normal,
    Critical,
}

/// A model the person's plan offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Model {
    Haiku,
    Sonnet,
    Opus,
    /// Only a chat is offered it: no step of a task goes to it by itself.
    Fable,
}

impl Model {
    pub fn name(self) -> &'static str {
        match self {
            Model::Haiku => "haiku",
            Model::Sonnet => "sonnet",
            Model::Opus => "opus",
            Model::Fable => "fable",
        }
    }
}

/// How long a model thinks before and while it works. More costs more of the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    /// As Claude Code's `--effort` takes it.
    pub fn name(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::Xhigh => "xhigh",
            Effort::Max => "max",
        }
    }
}

/// A choice for each phase of a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phases<T> {
    pub planner: T,
    pub tester: T,
    pub implementer: T,
    /// The implementer in the last round it has.
    pub last_round: T,
    pub reviewer: T,
}

/// Who does each phase.
pub type Models = Phases<Model>;
/// How hard each phase is thought about.
pub type Efforts = Phases<Effort>;

/// What setup found out about a task, beyond the settings it suggested.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SetupNotes {
    /// For the person: why it suggests this.
    pub reason: String,
    /// For the agents, where there is no plan: where the change goes.
    pub brief: String,
    pub risky_areas: Vec<String>,
}

fn on() -> bool {
    true
}

/// "When it's done".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    /// Open a pull request; the person merges it.
    PullRequest,
    /// Let GitHub merge the pull request once the required checks pass.
    AutoMerge,
    /// Merge into the person's own integration branch once CI passes.
    DevBranch,
    #[default]
    KeepBranch,
}

impl Finish {
    pub fn opens_pr(self) -> bool {
        self != Finish::KeepBranch
    }
}

/// Comments by others on a pull request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Said {
    pub total: u32,
    /// Those written since the person last answered.
    pub fresh: u32,
    pub authors: Vec<String>,
    /// When the latest was written, as GitHub says it.
    pub latest: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PullRequest {
    pub number: u64,
    pub url: String,
    /// The commit that was pushed last, and when (Unix seconds).
    pub head: String,
    pub pushed_at: u64,
    /// GitHub has been told to merge it once it may.
    #[serde(default)]
    pub auto_merge: bool,
    /// What others have written on it, as last read.
    #[serde(default)]
    pub said: Said,
    /// The commit the app pushed after its review: the only one it merges by itself.
    #[serde(default)]
    pub reviewed: String,
    /// The commit CI last failed on.
    #[serde(default)]
    pub failed_head: Option<String>,
    /// Why it could not be looked at on GitHub, the last time it was tried.
    #[serde(default)]
    pub problem: Option<String>,
    /// What has happened to it on GitHub that the person should hear of, once it is theirs.
    #[serde(default)]
    pub alert: Option<Alert>,
    /// When the person last had the agents change it (Unix seconds).
    #[serde(default)]
    pub answered_at: u64,
}

/// What stands out about a pull request that waits for the person, the most pressing first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Alert {
    Conflicts {
        base: String,
    },
    CiFails,
    /// Somebody else has added commits to its branch.
    Pushed,
    ChangesRequested,
    NewComments,
    Approved,
}

impl Alert {
    /// As the list, the panel and a notification say it.
    pub fn title(&self) -> String {
        match self {
            Alert::Conflicts { base } => format!("Conflicts with {base}"),
            Alert::CiFails => "CI fails".into(),
            Alert::Pushed => "New commits on GitHub".into(),
            Alert::ChangesRequested => "Changes requested".into(),
            Alert::NewComments => "New comments".into(),
            Alert::Approved => "Approved".into(),
        }
    }
}

/// A merge the implementer is resolving.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Merging {
    /// The folder as git left it: test files are kept to this, not to the last commit.
    pub tree: String,
    /// The files git could not combine.
    pub conflicts: Vec<String>,
}

/// What stands between a change and "done" where tests are concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gate {
    /// The project's test command.
    #[default]
    Tests,
    /// There is none yet: the tester sets tests up, and the person confirms the command.
    SetUp,
    /// There is none, and tasks run without.
    Open,
}

impl Project {
    /// Whether a tester of its own writes a task's tests, which the implementer may then not
    /// change: for a critical task, and where tests are being set up. Otherwise the implementer
    /// writes them with the change, and the app proves what it can of them.
    pub fn tester_writes(&self, size: Size) -> bool {
        match self.gate {
            Gate::Tests => size == Size::Critical,
            Gate::SetUp => true,
            Gate::Open => false,
        }
    }
}

#[cfg(test)]
impl Project {
    /// A project with nothing chosen and no commands, for a test to change what it is about.
    pub(crate) fn example(name: &str) -> Self {
        Self {
            name: name.into(),
            repo: name.into(),
            base: "main".into(),
            checks: Checks::default(),
            author_name: "Me".into(),
            author_email: "me@example.com".into(),
            github: None,
            finish: None,
            plan_first: None,
            max_rounds: None,
            dev_branch: None,
            env_file: None,
            gate: Gate::default(),
            risky_paths: Vec::new(),
            lookup: false,
            servers: Vec::new(),
            instructions: String::new(),
            trusted: false,
            agreed: None,
            screen: None,
        }
    }
}

impl Project {
    /// The "owner/name" of the project on GitHub.
    pub fn on_github(&self) -> anyhow::Result<&str> {
        self.github.as_deref().with_context(|| {
            format!(
                "{} isn't on GitHub. If it has a GitHub origin now, open Projects in the app, \
                 or run bigpace project add again",
                self.name
            )
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    /// The user's own repository on Windows.
    pub repo: PathBuf,
    pub base: String,
    pub checks: Checks,
    /// Commits the app makes carry this authorship only.
    pub author_name: String,
    pub author_email: String,
    /// "owner/name", if the repository's origin is on GitHub.
    #[serde(default)]
    pub github: Option<String>,
    /// What new tasks do when they're done, and the two below: the project's own choice, or
    /// none to follow the app's settings.
    #[serde(default)]
    pub finish: Option<Finish>,
    #[serde(default)]
    pub plan_first: Option<bool>,
    #[serde(default)]
    pub max_rounds: Option<u32>,
    #[serde(default)]
    pub dev_branch: Option<String>,
    /// A file of test values that git ignores, copied into each task.
    #[serde(default)]
    pub env_file: Option<String>,
    #[serde(default)]
    pub gate: Gate,
    /// Folders and files where a change is risky.
    #[serde(default)]
    pub risky_paths: Vec<String>,
    /// Agents may search the web and read documentation. Their questions leave this PC.
    #[serde(default)]
    pub lookup: bool,
    /// Connected servers whose tools its agents may use, by name.
    #[serde(default)]
    pub servers: Vec<String>,
    /// What the person wrote for its agents, or had them remember. It stays on this PC.
    #[serde(default)]
    pub instructions: String,
    /// Its tasks run without waiting for a confirmation, and their agents' commands may reach
    /// the internet. The person's say, for code that may leave this PC that way.
    #[serde(default)]
    pub trusted: bool,
    /// The commands the person agreed to when the app made the project, for its first task to
    /// make true. They stand in for the project's own until it has tests.
    #[serde(default)]
    pub agreed: Option<Checks>,
    /// How to use its app on screen; none where agents aren't to.
    #[serde(default)]
    pub screen: Option<Screen>,
}

/// How a project's app is started, and where it answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Screen {
    pub start: String,
    pub address: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Checks {
    /// Installs dependencies. The only command that gets network access.
    pub setup: Option<String>,
    pub test: String,
    pub others: Vec<Check>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    pub name: String,
    pub command: String,
}

/// An agent's conversation that ran to its answer, which a later round of its role may go on
/// with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conversation {
    pub session: String,
    pub model: String,
    /// When its run ended (Unix seconds).
    pub ended: u64,
    /// The task's `tests_commit` then.
    pub tests: Option<String>,
    /// The last commit then.
    pub commit: String,
}

/// One more pass over a change that passed review, to fix its small findings. It is given up,
/// and what was reviewed kept, if anything goes wrong.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Polish {
    /// The commit that passed, and what was known about it then.
    pub commit: String,
    pub review: Review,
    pub check_report: Option<String>,
    pub handover: Option<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

fn yes() -> bool {
    true
}

/// How much of what went wrong is kept for the notes: each line, and how many.
const LONGEST_LESSON: usize = 600;
const MOST_LESSONS: usize = 40;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    pub project: String,
    pub title: String,
    pub description: String,
    /// "Done when" items. At least one.
    pub done_when: Vec<String>,
    pub size: Size,
    /// The plan waits for the person's approval.
    pub plan_first: bool,
    /// A planner runs at all.
    #[serde(default = "on")]
    pub plan_step: bool,
    /// Without a planner: whether the tester writes failing tests first.
    #[serde(default = "on")]
    pub tests_first: bool,
    /// None to go by the size.
    #[serde(default)]
    pub models: Option<Models>,
    /// None to go by the size.
    #[serde(default)]
    pub efforts: Option<Efforts>,
    #[serde(default)]
    pub setup: Option<SetupNotes>,
    pub max_rounds: u32,
    pub state: State,
    /// When it came into this state (Unix seconds). The store keeps it.
    #[serde(default)]
    pub since: u64,
    pub branch: String,
    /// The person's own branch the work starts from. It is only ever read. None for the
    /// project's base branch.
    #[serde(default)]
    pub from_branch: Option<String>,
    /// That branch's last commit when the work started. Unlike `base_commit`, bringing the pull
    /// request up to date doesn't move it.
    #[serde(default)]
    pub from_commit: Option<String>,
    /// The task this one was made to come after, and builds on. Where that one's work is on a
    /// kept branch that isn't merged, this one starts from it.
    #[serde(default)]
    pub after: Option<u64>,
    /// What the checks printed where they failed on that branch before any change, until they
    /// pass. Not in `feedback`, which each step clears.
    #[serde(default)]
    pub start_report: Option<String>,
    pub base_commit: Option<String>,
    pub tests_commit: Option<String>,
    /// The person chose to go on without new tests; used up where the tester would run.
    #[serde(default)]
    pub skip_tests: bool,
    /// Set while a merge from the base branch has conflicts to resolve.
    #[serde(default)]
    pub merging: Option<Merging>,
    pub plan: Option<Plan>,
    /// Passed to the next agent step: check failures, review findings or the user's comment.
    pub feedback: Option<String>,
    pub review: Option<Review>,
    /// Results of the last passing check run, for the reviewer.
    pub check_report: Option<String>,
    /// The commands that format what agents write: those whose check the untouched code passed.
    #[serde(default)]
    pub formatters: Vec<String>,
    /// What the last agent that changed something reported, for the next one.
    #[serde(default)]
    pub handover: Option<String>,
    /// Documentation the app looked up for the libraries the plan names.
    #[serde(default)]
    pub documentation: Option<String>,
    #[serde(default)]
    pub answered: Option<Answered>,
    /// The implementer's and the reviewer's last conversations, by the role's name.
    #[serde(default)]
    pub conversations: BTreeMap<String, Conversation>,
    /// Set while its small findings are being fixed.
    #[serde(default)]
    pub polish: Option<Polish>,
    /// That was done, or tried: there is only one such pass.
    #[serde(default)]
    pub polished: bool,
    /// Each is done once: the implementer was sent back for writing no tests, or for new ones
    /// that pass without its change, and a tester was given a test it disputed.
    #[serde(default)]
    pub asked_for_tests: bool,
    #[serde(default)]
    pub asked_for_proof: bool,
    #[serde(default)]
    pub disputed: bool,
    /// The folder holds older code, while tests are tried on it.
    #[serde(default)]
    pub proving: bool,
    /// What it had to teach has gone into the project's notes. Tasks from before there were
    /// notes count as done with.
    #[serde(default = "yes")]
    pub remembered: bool,
    /// What went wrong on the way, for those notes.
    #[serde(default)]
    pub lessons: Vec<String>,
    /// What the person committed to its pull request themself.
    #[serde(default)]
    pub by_hand: String,
    /// Things the user should look at before merging.
    pub warnings: Vec<String>,
    /// What the user said after adding the task: answers, retry notes, plan changes. Every
    /// later agent is told, or it can't know what was decided.
    #[serde(default)]
    pub notes: Vec<String>,
    /// How each round ended, oldest first, for the screens.
    #[serde(default)]
    pub results: Vec<String>,
    /// Usage limits hit in a row, without an agent finishing in between.
    #[serde(default)]
    pub limit_hits: u32,
    #[serde(default)]
    pub finish: Finish,
    /// The GitHub issue the task came from.
    #[serde(default)]
    pub issue: Option<u64>,
    #[serde(default)]
    pub pr: Option<PullRequest>,
    /// A commit whose changes to CI files the person has allowed to be pushed.
    #[serde(default)]
    pub ci_approved: Option<String>,
    /// Pull request comments the person has sent to the agents.
    #[serde(default)]
    pub sent_comments: Vec<String>,
    /// Test files put into the task folder. None of them is ever committed.
    #[serde(default)]
    pub env_files: Vec<String>,
    /// The queue it was put in. Kept while it runs: it holds the queue until it is done.
    #[serde(default)]
    pub queue: Option<String>,
    /// Its place in the queue; lower goes first.
    #[serde(default)]
    pub place: u64,
    /// Not started before this time (Unix seconds).
    #[serde(default)]
    pub start_at: Option<u64>,
    /// `start_at` is when the usage limit resets.
    #[serde(default)]
    pub after_reset: bool,
    /// The test and setup commands the person allowed for this task, in a project that had none.
    #[serde(default)]
    pub test_command: Option<String>,
    #[serde(default)]
    pub setup_command: Option<String>,
    /// The tester is done and its command allowed: what is left is to check the tests.
    #[serde(default)]
    pub verify_tests: bool,
    /// Its start already has the tests of a project that doesn't count as having any: they are
    /// on an earlier task's branch.
    #[serde(default)]
    pub tests_there: bool,
    /// Changes were asked of its kept branch: the folder is made again from that branch before
    /// the next step, with what the person has committed to it since.
    #[serde(default)]
    pub reopen: bool,
    /// Its GitHub issue was written by the person themself, so its text isn't someone else's.
    #[serde(default)]
    pub own_issue: bool,
    /// The app confirmed its setup, as its project is trusted: the person hasn't seen it.
    #[serde(default)]
    pub self_confirmed: bool,
}

impl Task {
    /// The branch a pull request for this task goes into.
    pub fn pr_base<'a>(&self, project: &'a Project) -> &'a str {
        match (self.finish, &project.dev_branch) {
            (Finish::DevBranch, Some(branch)) => branch,
            _ => &project.base,
        }
    }

    /// Whether it starts from work the person left unfinished on a branch of theirs, rather
    /// than from finished code.
    pub fn starts_unfinished(&self) -> bool {
        self.from_branch.is_some() && self.after.is_none()
    }

    /// Keeps something that went wrong, for the project's notes.
    pub fn learn(&mut self, what: &str) {
        let what: String = what.trim().chars().take(LONGEST_LESSON).collect();
        if !self.lessons.contains(&what) {
            self.lessons.push(what);
        }
        let over = self.lessons.len().saturating_sub(MOST_LESSONS);
        self.lessons.drain(..over);
    }

    /// Whether a plan is advised: it is on unless the person turns it off, and setup can't.
    pub fn plan_advised(&self) -> bool {
        self.others_issue() || self.size == Size::Critical || !self.risky_areas().is_empty()
    }

    /// Whether it comes from an issue that somebody else wrote.
    pub fn others_issue(&self) -> bool {
        self.issue.is_some() && !self.own_issue
    }

    /// What setup and the planner found the change to touch.
    pub fn risky_areas(&self) -> Vec<&str> {
        let setup = self.setup.iter().flat_map(|setup| &setup.risky_areas);
        let plan = self.plan.iter().flat_map(|plan| &plan.risky_areas);
        let mut areas: Vec<&str> = Vec::new();
        for area in setup.chain(plan) {
            if !areas.contains(&area.as_str()) {
                areas.push(area);
            }
        }
        areas
    }

    /// The task's folder name inside the sandbox.
    pub fn key(&self) -> String {
        format!("t-{}", self.id)
    }

    /// A task that hasn't been started.
    pub fn new(
        id: u64,
        project: String,
        title: String,
        done_when: Vec<String>,
        size: Size,
    ) -> Self {
        Task {
            id,
            project,
            branch: Task::branch_name(id, &title),
            title,
            description: String::new(),
            done_when,
            size,
            plan_first: true,
            plan_step: true,
            tests_first: true,
            models: None,
            efforts: None,
            setup: None,
            max_rounds: 3,
            state: State::New,
            since: 0,
            from_branch: None,
            from_commit: None,
            after: None,
            start_report: None,
            base_commit: None,
            tests_commit: None,
            skip_tests: false,
            merging: None,
            plan: None,
            feedback: None,
            review: None,
            check_report: None,
            formatters: Vec::new(),
            handover: None,
            documentation: None,
            answered: None,
            conversations: BTreeMap::new(),
            polish: None,
            polished: false,
            asked_for_tests: false,
            asked_for_proof: false,
            disputed: false,
            proving: false,
            remembered: false,
            lessons: Vec::new(),
            by_hand: String::new(),
            warnings: Vec::new(),
            notes: Vec::new(),
            results: Vec::new(),
            limit_hits: 0,
            finish: Finish::KeepBranch,
            issue: None,
            pr: None,
            ci_approved: None,
            sent_comments: Vec::new(),
            env_files: Vec::new(),
            queue: None,
            place: 0,
            start_at: None,
            after_reset: false,
            test_command: None,
            setup_command: None,
            verify_tests: false,
            tests_there: false,
            reopen: false,
            own_issue: false,
            self_confirmed: false,
        }
    }

    pub fn branch_name(id: u64, title: &str) -> String {
        let slug: String = title
            .to_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("-")
            .chars()
            .take(40)
            .collect();
        format!("agent/t-{id}-{}", slug.trim_end_matches('-'))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskType {
    Feature,
    Bugfix,
    Refactor,
    Docs,
    Style,
    Dependencies,
}

impl TaskType {
    /// Writing failing tests first only suits new behaviour and fixes.
    pub fn writes_tests_first(self) -> bool {
        matches!(self, TaskType::Feature | TaskType::Bugfix)
    }
}

/// A file the planner says the agents after it need.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub file: String,
    /// The lines that matter; the whole file where none are named.
    #[serde(default)]
    pub from: Option<usize>,
    #[serde(default)]
    pub to: Option<usize>,
    #[serde(default)]
    pub why: String,
    /// The change is to be made in it.
    #[serde(default)]
    pub edit: bool,
}

/// An agent's answer that the app failed to act on. A retry starts from it, instead of paying
/// for the same work again.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Answered {
    /// The state it answered in.
    pub step: String,
    pub value: serde_json::Value,
}

/// A library the change depends on, as the planner names it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Library {
    pub name: String,
    /// The version the project uses.
    #[serde(default)]
    pub version: String,
    /// What the writer needs to know about it.
    pub question: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Plan {
    pub summary: String,
    pub task_type: TaskType,
    pub steps: Vec<String>,
    #[serde(default)]
    pub interfaces: Vec<String>,
    #[serde(default)]
    pub risky_areas: Vec<String>,
    #[serde(default)]
    pub questions: Vec<String>,
    #[serde(default)]
    pub test_approach: String,
    /// Tests are asked for although the behaviour isn't meant to change.
    #[serde(default)]
    pub add_tests: bool,
    /// Set by the app: the project runs without tests.
    #[serde(default)]
    pub no_tests: bool,
    /// What the agents after the planner should have in front of them.
    #[serde(default)]
    pub reading: Vec<Reading>,
    /// The libraries whose documentation the app is to look up for them.
    #[serde(default)]
    pub libraries: Vec<Library>,
    /// What the planner learned that they would otherwise have to work out again.
    #[serde(default)]
    pub notes: String,
}

impl Plan {
    /// Whether the change calls for new tests.
    pub fn writes_tests(&self) -> bool {
        !self.no_tests && (self.task_type.writes_tests_first() || self.add_tests)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Review {
    pub summary: String,
    pub done_when: Vec<Verdict>,
    #[serde(default)]
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Verdict {
    pub met: bool,
    pub evidence: String,
    /// The pictures that show it, by name. The app keeps them apart.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub blocking: bool,
    #[serde(default)]
    pub file: String,
    pub description: String,
    /// About a test that is missing or wrong, which only the tester may write.
    #[serde(default)]
    pub tests: bool,
    /// Not blocking, but small and clearly right: fixed once before the task ends.
    #[serde(default)]
    pub fix: bool,
}

impl Finding {
    /// The file alone: a reviewer may add the line.
    pub fn path(&self) -> &str {
        self.file.split(':').next().unwrap_or_default().trim()
    }
}

impl Review {
    /// The reviewer reports; this decides. Every "Done when" item needs its own verdict.
    pub fn passes(&self, items: usize) -> bool {
        self.done_when.len() == items
            && self.done_when.iter().all(|v| v.met)
            && !self.findings.iter().any(|f| f.blocking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn branch_names_are_safe() {
        assert_eq!(
            Task::branch_name(3, "Fix: login -- time-out!"),
            "agent/t-3-fix-login-time-out"
        );
        assert!(Task::branch_name(1, &"word ".repeat(30)).len() <= 52);
    }

    #[test]
    fn a_review_passes_only_with_a_met_verdict_for_every_item() {
        let met = Verdict {
            met: true,
            evidence: "x".into(),
            pictures: Vec::new(),
        };
        let mut review = Review {
            summary: String::new(),
            done_when: vec![met.clone()],
            findings: vec![],
        };
        assert!(review.passes(1));
        assert!(!review.passes(2), "an item without a verdict");
        review.findings.push(Finding {
            blocking: true,
            file: String::new(),
            description: "bug".into(),
            tests: false,
            fix: false,
        });
        assert!(!review.passes(1));
    }
}
