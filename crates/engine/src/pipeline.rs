//! Runs the steps of a task. Each step does its work, checks the result itself and returns an
//! event; the state machine decides what comes next.

use std::ops::ControlFlow;
use std::path::PathBuf;

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::agent::{AgentEnd, AgentRequest, AgentRunner, Reach};
use crate::billing::{self, Billing, Ran};
use crate::checks;
use crate::envfile;
use crate::format;
use crate::git::{Change, Repo};
use crate::github::{BranchUpdate, Forge, plain};
use crate::guidelines;
use crate::install::Install;
use crate::lookup::{self, Web};
use crate::mcp::Tools;
use crate::models::{self, OwnModels, Role};
use crate::newtask;
use crate::projects;
use crate::prompts;
use crate::protect;
use crate::publish;
use crate::reading::{self, For};
use crate::rules;
use crate::sandbox::{CommandResult, Profile, Sandbox};
use crate::screen;
use crate::settings;
use crate::skills;
use crate::state::{Event, Need, State, transition};
use crate::store::Store;
use crate::task::{
    Answered, Conversation, Gate, Library, Model, Models, Plan, Polish, Project, Review,
    SetupNotes, Size, Task, TaskType,
};
use crate::tools;
use crate::worker::now;

/// Never committed, whatever the project's .gitignore says.
pub(crate) const ALWAYS_EXCLUDED: &str = "node_modules/\ntarget/\n.venv/\n__pycache__/\n*.pyc\n\
                               .pytest_cache/\n.yarn/cache/\n.pnpm-store/\n.bigpace-screenshots/\n";

/// How long after its run a finished conversation is gone on with. Runs are cached for an
/// hour: within it, reading a conversation again costs little, and after it starting over does
/// no worse.
const KEEP_WARM: u64 = 50 * 60;

/// Automatic continues in a row, after usage limits, before a person is asked.
const MAX_RESUMES: u32 = 3;

pub struct Engine<'a> {
    pub store: &'a Store,
    pub sandbox: &'a dyn Sandbox,
    pub agent: &'a dyn AgentRunner,
    pub forge: &'a dyn Forge,
    /// Where documentation is looked up.
    pub web: &'a dyn Web,
    pub logs: PathBuf,
    /// Shows a line about a task.
    pub progress: &'a dyn Fn(u64, &str),
}

#[derive(Deserialize)]
struct WorkerAnswer {
    summary: Option<String>,
    question: Option<String>,
    /// From a tester that wrote none.
    no_tests: Option<NoTests>,
    disputed_test: Option<Dispute>,
    /// From a tester asked to set tests up.
    test_command: Option<String>,
    setup_command: Option<String>,
}

impl WorkerAnswer {
    fn question(&self) -> Option<Event> {
        let text = self.question.as_deref()?.trim();
        (!text.is_empty()).then(|| Event::Stuck(Need::Question { text: text.into() }))
    }
}

#[derive(Default, Deserialize)]
struct NoTests {
    #[serde(default)]
    expected: bool,
    #[serde(default)]
    reason: String,
}

#[derive(Deserialize)]
struct Dispute {
    file: String,
    reason: String,
}

/// What the setup agent suggests.
#[derive(Deserialize)]
struct SetupAnswer {
    size: Size,
    plan: bool,
    tests_first: bool,
    models: Models,
    #[serde(default)]
    done_when: Vec<String>,
    #[serde(default)]
    risky_areas: Vec<String>,
    reason: String,
    brief: String,
}

/// How a warning about an implementer's tests begins. Each round's proof replaces them.
const ABOUT_TESTS: &str = "tests: ";

/// What a task that is to set up a project's tests is marked with.
pub(crate) const SETS_UP_TESTS: &str = "this task sets up the tests: read them before merging";

/// Stands between a changed file and the risky path it is in, in a warning.
const IN_A_RISKY_PATH: &str = " is in a risky path (";

/// Whether a warning only says where the change is, not that its checks can't be relied on.
pub(crate) fn about_a_risky_path(warning: &str) -> bool {
    warning.contains(IN_A_RISKY_PATH) && warning.ends_with(')')
}

/// The most "Done when" items a suggestion adds.
const MOST_SUGGESTED: usize = 5;
/// Libraries looked up for one plan.
const MOST_LIBRARIES: usize = 3;

/// An agent's answer, or the event that ends the step because there is none.
enum Answer<T> {
    Got(T),
    Stop(Event),
}

impl Engine<'_> {
    /// Runs a task's steps until it is done, needs a person or has to wait. Stop and pause
    /// requests are acted on between steps; a step they cut short is thrown away.
    pub fn advance(&self, id: u64) -> Result<Task> {
        let mut task = self.store.task(id)?;
        let mut project = self.store.project(&task.project)?;
        loop {
            if let Some(request) = self.store.take_request(id)? {
                if transition(&task.state, request.event(), task.max_rounds).is_ok() {
                    self.apply(&mut task, request.event())?;
                }
                // the step it cut short may have just told GitHub to merge
                publish::disarm(self.store, self.forge, id)?;
                break;
            }
            if !task.state.is_running() {
                break;
            }
            let preparing = task.state == State::Preparing;
            let result = self.step(&mut task, &project);
            // preparing can find that the project has tests by now
            if preparing {
                project = self.store.project(&task.project)?;
            }
            if self.store.request(id)?.is_some() {
                task = self.store.task(id)?;
                continue;
            }
            if result.is_ok() {
                task.answered = None;
            }
            let mut event = result.unwrap_or_else(|error| {
                Event::Stuck(Need::StepFailed {
                    reason: format!("{error:#}"),
                })
            });
            if let Some(why) = spoils_polish(&task, &event) {
                self.drop_polish(&mut task, &why)?;
                event = Event::PolishDropped;
            }
            self.apply(&mut task, event)?;
            if task.state == State::SetupReady && runs_by_itself(&task, &project) {
                task = newtask::confirm_for_trusted(self.store, id)?;
            }
        }
        Ok(task)
    }

    fn apply(&self, task: &mut Task, event: Event) -> Result<()> {
        task.state = transition(&task.state, event, task.max_rounds)?;
        if !task.state.keeps_session() {
            self.store.clear_session(task.id)?;
        }
        let mut label = task.state.label(task.max_rounds);
        if let State::Waiting { until, .. } = task.state {
            label = format!("{label} until {}", self.store.clock(until)?);
        }
        self.store.save_task(task)?;
        self.note(task, &label)
    }

    /// Adds a line to the task's history and shows it.
    pub(crate) fn note(&self, task: &Task, text: &str) -> Result<()> {
        (self.progress)(task.id, text);
        self.store.log(task.id, text)
    }

    fn step(&self, task: &mut Task, project: &Project) -> Result<Event> {
        if task.state == State::Preparing {
            task.test_command = None;
            task.setup_command = None;
            task.verify_tests = false;
            task.tests_there = false;
        }
        let project = &effective(project, task);
        // the app was stopped while tests were being tried: what is there is not the work
        if task.proving {
            self.restore_folder(task)?;
            task.proving = false;
        }
        if task.reopen {
            self.reopen(task, project)?;
        }
        match task.state {
            State::SettingUp => self.set_up(task, project),
            State::Preparing => self.prepare(task, project),
            State::Planning => self.plan(task, project),
            State::WritingTests { .. } => self.write_tests(task, project),
            State::Implementing { round } => self.implement(task, project, round),
            State::Reviewing { .. } => self.review(task, project),
            State::Finishing { .. } => self.finish(task, project),
            State::Updating => self.update(task, project),
            State::CheckingBack => self.check_back(task, project),
            _ => bail!("there is no step for this state"),
        }
    }

    pub(crate) fn repo(&self, task: &Task) -> Repo<'_> {
        Repo {
            sandbox: self.sandbox,
            task: task.key(),
            keep_out: task.env_files.clone(),
        }
    }

    /// Puts the project's test values into the task folder, afresh: what ran there since may
    /// have changed them. Returns what to tell the person if that can't be done.
    pub(crate) fn place_env(&self, task: &mut Task, project: &Project) -> Result<Option<Event>> {
        let Some(path) = &project.env_file else {
            return Ok(None);
        };
        let content = match envfile::read(&project.repo, path) {
            Ok(content) => content,
            Err(error) => {
                let output = format!("{error:#}");
                return Ok(Some(Event::Stuck(Need::SetupFailed { output })));
            }
        };
        if !task.env_files.contains(path) {
            self.sandbox.exclude(&task.key(), &literal_pattern(path))?;
            task.env_files.push(path.clone());
        }
        self.sandbox.put(&task.key(), path, &content)?;
        Ok(None)
    }

    /// The conversation a new run of this role may go on with: finished on the model that would
    /// run now, and not long ago.
    fn earlier(&self, task: &Task, role: Role, last_round: bool) -> Result<Option<Conversation>> {
        let model = models::of_task(task, &self.store.settings()?.models, role, last_round);
        Ok(task
            .conversations
            .get(role.name())
            .filter(|before| before.model == model)
            .filter(|before| now().saturating_sub(before.ended) < KEEP_WARM)
            .cloned())
    }

    /// `again` is the session of an earlier round and what to say to it, to go on with it.
    /// Without one, or where a run was cut off, `prompt` is not what is sent.
    fn ask<T: DeserializeOwned>(
        &self,
        task: &mut Task,
        role: Role,
        prompt: String,
        again: Option<(String, String)>,
        last_round: bool,
    ) -> Result<Answer<T>> {
        let step = format!("{:?}", task.state);
        if let Some(before) = task.answered.take_if(|before| before.step == step) {
            let who = role.name();
            self.note(task, &format!("going on with what the {who} had answered"))?;
            return Ok(Answer::Got(parse(role, before.value)?));
        }
        let base = task
            .base_commit
            .as_deref()
            .context("the task has no base")?;
        // From the base commit, not the folder: task code can't change what agents are told.
        let project_instructions = guidelines::read(&self.repo(task), base, role)?;
        let project = effective(&self.store.project(&task.project)?, task);
        let step_of_role = rules::Step::of(role);
        let own = rules::told(self.store, &project, step_of_role)?;
        let memory = self.store.notes_of(&project.name)?;
        let mut reach = Reach::of(self.store, &project, role)?;
        if role.looks_things_up() {
            reach.skills = skills::read(&self.repo(task), base)?;
            reach
                .skills
                .extend(rules::fitting(self.store, &project, step_of_role)?);
        }
        let model = models::of_task(task, &self.store.settings()?.models, role, last_round);
        let effort = models::effort_of_task(task, role, last_round);
        // for the one role that adds dependencies, where the project has a way to install them
        let install = match project.checks.setup.clone() {
            Some(setup) if role == Role::Implementer => {
                let repo = self.repo(task);
                let scripts_at = scripts_compared_with(task, &repo.head()?);
                Some(Install::new(repo, unlocked(&setup), scripts_at))
            }
            _ => None,
        };
        let tool = install.as_ref().map(|install| install as &dyn Tools);
        let mut continued = false;
        let mut request = |billing| {
            let number = self.store.history(task.id)?.len();
            // a run that was cut off comes before an earlier round's
            let (resume, prompt) = match (self.store.session(task.id, &step)?, &again) {
                (Some(session), _) => (Some(session), prompts::resume(task)),
                (None, Some((session, said))) => (Some(session.clone()), said.clone()),
                (None, None) => (None, prompt.clone()),
            };
            continued = resume.is_some();
            let started = if resume.is_some() {
                "continued"
            } else {
                "started"
            };
            let paid = match billing {
                Billing::Plan => "",
                Billing::Credits => ", on API credits",
            };
            let (who, how) = (role.name(), effort.name());
            self.note(
                task,
                &format!("{who} {started} ({model}, {how} effort{paid})"),
            )?;
            Ok(AgentRequest {
                task: task.key(),
                role,
                model,
                effort,
                prompt,
                instructions: prompts::instructions(
                    role,
                    !project.tester_writes(task.size),
                    project_instructions.as_deref(),
                    own.as_deref(),
                    memory.as_deref(),
                    &reach,
                ),
                reach: reach.clone(),
                schema: prompts::schema(role, !project.tester_writes(task.size)),
                log: self
                    .logs
                    .join(task.key())
                    .join(format!("{number:03}-{}.jsonl", role.name())),
                resume,
                billing,
                install: tool,
            })
        };
        let mut session = None;
        let ran = billing::run(
            self.store,
            self.agent,
            task.id,
            now(),
            &mut request,
            &mut |id| {
                session = Some(id.to_string());
                self.store.set_session(task.id, &step, id)
            },
        )?;
        for line in install.iter().flat_map(|install| install.done.take()) {
            self.note(task, &format!("{}: {line}", role.name()))?;
        }
        let (billing, report) = match ran {
            // the limit is the account's: one task hitting it holds back the others
            Ran::Wait { until, why } => {
                if let Some(why) = why {
                    self.note(task, &format!("{why}: waiting for the plan instead"))?;
                }
                return Ok(Answer::Stop(Event::LimitHit { until }));
            }
            Ran::Done { billing, report } => (billing, report),
        };
        for why in &report.unreached {
            self.note(task, &format!("{}: {why}", role.name()))?;
        }
        for what in &report.looked_up {
            self.note(task, &format!("{} looked up {what}", role.name()))?;
        }
        if let Some(usage) = report.usage {
            let text = format!(
                "usage: 5-hour {:.0}%, week {:.0}%",
                usage.five_hour * 100.0,
                usage.seven_day * 100.0
            );
            self.note(task, &text)?;
        }
        if let (Billing::Credits, Some(spent)) = (billing, report.spent) {
            let text = format!("cost: about ${:.2} of API credits", spent.cost_usd);
            self.note(task, &text)?;
        }
        Ok(match report.end {
            AgentEnd::Ok(value) => {
                task.limit_hits = 0;
                let answer = parse(role, value.clone())?;
                if matches!(role, Role::Implementer | Role::Reviewer)
                    && let Some(session) = session
                {
                    let before = Conversation {
                        session,
                        model: model.into(),
                        ended: now(),
                        tests: task.tests_commit.clone(),
                        commit: self.repo(task).head()?,
                    };
                    task.conversations.insert(role.name().into(), before);
                }
                task.answered = Some(Answered { step, value });
                Answer::Got(answer)
            }
            AgentEnd::UsageLimit { .. } => {
                let until = self.store.limit_until()?;
                task.limit_hits += 1;
                Answer::Stop(if task.limit_hits > MAX_RESUMES {
                    Event::Stuck(Need::ResumeFailed)
                } else {
                    Event::LimitHit { until }
                })
            }
            AgentEnd::Blocked(reason) | AgentEnd::Unpaid(reason) => {
                Answer::Stop(Event::Stuck(Need::Blocked { reason }))
            }
            AgentEnd::Failed(reason) => {
                // the conversation may be what fails: the next run starts over
                if continued {
                    self.forget(task, role)?;
                }
                Answer::Stop(Event::Stuck(Need::StepFailed { reason }))
            }
        })
    }

    /// Goes back to what passed review, where fixing its small findings didn't work out.
    fn drop_polish(&self, task: &mut Task, why: &str) -> Result<()> {
        let Some(polish) = task.polish.take() else {
            return Ok(());
        };
        let reset = ["reset", "-q", "--hard", &polish.commit];
        self.sandbox.git(&task.key(), &reset)?;
        self.restore_folder(task)?;
        task.review = Some(polish.review);
        task.check_report = polish.check_report;
        task.handover = polish.handover;
        task.warnings = polish.warnings;
        task.feedback = None;
        task.answered = None;
        task.conversations.clear();
        self.note(
            task,
            &format!(
                "fixing the small findings didn't work out, {why}: finishing with what passed \
                 review"
            ),
        )
    }

    /// Makes the next run of this role start a new conversation.
    fn forget(&self, task: &mut Task, role: Role) -> Result<()> {
        task.conversations.remove(role.name());
        self.store.clear_session(task.id)
    }

    /// Has an agent read the project and suggest how to work on the task. It changes settings
    /// only: the person confirms them before anything else happens.
    fn set_up(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let key = task.key();
        let start = local_start(task, project)?;
        self.sandbox
            .create(&key, &project.repo, &start, &task.branch)?;
        // the folder is new: there is no conversation to go on with
        self.store.clear_session(task.id)?;
        task.self_confirmed = false;
        self.check_issue_author(task, project)?;
        task.base_commit = Some(self.repo(task).head()?);
        let own = self.store.settings()?.models;
        let prompt = prompts::setup(task, project, &self.risky_areas(project)?, &own);
        let answer = self.ask(task, Role::Setup, prompt, None, false);
        task.base_commit = None;
        // the folder was only there to be read
        let removed = self.sandbox.remove(&key);
        let answer: SetupAnswer = match answer? {
            Answer::Got(answer) => answer,
            Answer::Stop(event) => return Ok(event),
        };
        if let Err(error) = removed {
            self.note(task, &format!("could not delete its folder: {error:#}"))?;
        }
        suggest(task, answer, &self.store.settings()?.models);
        Ok(Event::SetUpDone)
    }

    /// An issue the person wrote isn't someone else's text. Where GitHub can't say who wrote
    /// it, it counts as somebody else's.
    fn check_issue_author(&self, task: &mut Task, project: &Project) -> Result<()> {
        let Some(number) = task.issue else {
            return Ok(());
        };
        let asked = project
            .on_github()
            .and_then(|repo| self.forge.wrote_issue(repo, number));
        task.own_issue = asked.unwrap_or(false);
        if task.own_issue {
            task.plan_first = settings::defaults(project, &self.store.settings()?).plan_first;
        }
        Ok(())
    }

    /// The areas where a change is looked at more closely: the app's, and the project's paths.
    fn risky_areas(&self, project: &Project) -> Result<Vec<String>> {
        let mut areas = self.store.settings()?.risky_areas;
        areas.extend(
            project
                .risky_paths
                .iter()
                .map(|path| format!("Changes under `{path}`")),
        );
        Ok(areas)
    }

    /// Has GitHub merge the base branch into the integration branch, so that the task starts
    /// from current code, or goes into it. Where it won't, the task goes on with the branch as
    /// it is, and what comes back says why. Only a project that isn't on GitHub is an error.
    fn update_branch(
        &self,
        task: &Task,
        project: &Project,
        branch: &str,
    ) -> Result<Option<String>> {
        let base = &project.base;
        let why = match self.forge.merge_branch(project.on_github()?, branch, base) {
            Ok(BranchUpdate::Current) => return Ok(None),
            Ok(BranchUpdate::Conflict) => "the two conflict".to_string(),
            Err(error) => format!("{error:#}"),
        };
        let so = match task.from_branch {
            Some(_) => format!("{branch} is behind {base}"),
            None => format!("this task started from {branch} as it was"),
        };
        Ok(Some(format!(
            "{base} could not be merged into {branch}, so {so}: {why}"
        )))
    }

    /// A project the app made has no tests until its first task has written them. Where that
    /// work is what this one starts from, the commands agreed for them apply.
    fn found_tests(&self, task: &mut Task, project: &Project, start: &str) -> Result<Project> {
        let (Gate::SetUp, Some(agreed)) = (project.gate, &project.agreed) else {
            return Ok(project.clone());
        };
        let files = projects::git(&project.repo, &["ls-tree", "-r", "--name-only", start])?;
        if !files.lines().any(protect::is_test_file) {
            return Ok(project.clone());
        }
        // on the base branch, every task from now on starts with them
        if task.from_branch.is_none() {
            let mut stored = self.store.project(&project.name)?;
            stored.gate = Gate::Tests;
            stored.checks = agreed.clone();
            self.store.save_project(&stored)?;
            self.note(task, "the project now has a test command")?;
            return Ok(stored);
        }
        task.tests_there = true;
        Ok(effective(project, task))
    }

    fn prepare(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let key = task.key();
        // Why the integration branch may be behind the base branch, to say on the task.
        let mut behind = None;
        if task.after.is_some() {
            task.from_branch = work_before(self.store, task, project);
        }
        let local = local_start(task, project)?;
        let project = &self.found_tests(task, project, &local)?;
        // A pull request starts from what GitHub has, not from how old the local branch is.
        let start = if task.finish.opens_pr() {
            let base = task.pr_base(project);
            if base != project.base {
                self.forge
                    .ensure_branch(&project.repo, base, &project.base)?;
                behind = self.update_branch(task, project, base)?;
            }
            match task.from_branch {
                // the person's branch is wanted as they have it here
                Some(_) => local,
                None => self.forge.fetch(&project.repo, base)?,
            }
        } else {
            local
        };
        self.sandbox
            .create(&key, &project.repo, &start, &task.branch)?;
        let repo = self.repo(task);
        let head = repo.head()?;
        task.from_commit = task.from_branch.is_some().then(|| head.clone());
        task.start_report = None;
        task.base_commit = Some(head);
        task.tests_commit = None;
        task.plan = None;
        task.review = None;
        task.feedback = None;
        task.merging = None;
        task.check_report = None;
        task.handover = None;
        task.answered = None;
        task.warnings.clear();
        task.warnings.extend(behind);
        task.results.clear();
        task.formatters.clear();
        task.conversations.clear();
        task.polish = None;
        task.polished = false;
        task.asked_for_tests = false;
        task.asked_for_proof = false;
        task.disputed = false;
        self.store.clear_session(task.id)?;
        self.sandbox.exclude(&key, ALWAYS_EXCLUDED)?;
        match project.gate {
            Gate::Tests => {}
            Gate::SetUp => task.warnings.push(SETS_UP_TESTS.into()),
            Gate::Open => task
                .warnings
                .push("the project has no tests: nothing proves this works".into()),
        }
        task.env_files.clear();
        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(stuck);
        }

        // Versions are read from the base commit: what a task writes later can't choose tools.
        let base = task.base_commit.clone().context("the task has no base")?;
        let wanted = tools::wanted(&|file| repo.show(&base, file));
        if !wanted.is_empty() {
            self.note(task, &format!("getting {}", wanted.join(" ")))?;
            let result = self.sandbox.tools(&key, &wanted)?;
            if let Some(stuck) = setup_failed(result) {
                return Ok(stuck);
            }
        }

        if let Some(setup) = &project.checks.setup {
            let result = self.sandbox.run(&key, Profile::Setup, setup)?;
            if let Some(stuck) = setup_failed(result) {
                return Ok(stuck);
            }
        }
        let outcome = checks::run(self.sandbox, &key, &project.checks)?;
        task.formatters = self.formatters(task, project, &repo)?;
        // Whatever setup and the checks leave behind on untouched code is not part of the task.
        self.exclude_leftovers(task, &repo, |_| false)?;
        self.sandbox.git(&key, &["checkout", "-q", "--", "."])?;
        if !outcome.passed {
            let Some(branch) = &task.from_branch else {
                return Ok(Event::Stuck(Need::BaselineFailing {
                    output: outcome.report,
                }));
            };
            // unfinished work often fails its checks: making them pass is part of the task
            let warning = format!(
                "{} already failed on {branch}, before any change",
                outcome.failed.join(" and ")
            );
            self.note(task, &warning)?;
            task.warnings.push(warning);
            task.start_report = Some(outcome.report);
        }
        if task.plan_step {
            return Ok(Event::Prepared);
        }
        // What setup saw stands where the plan would, for the agents and the screens.
        let brief = task.setup.as_ref().map(|setup| setup.brief.clone());
        let mut plan = Plan {
            summary: brief.unwrap_or_default(),
            task_type: match task.tests_first {
                true => TaskType::Feature,
                false => TaskType::Refactor,
            },
            steps: Vec::new(),
            interfaces: Vec::new(),
            risky_areas: Vec::new(),
            questions: Vec::new(),
            test_approach: String::new(),
            add_tests: false,
            no_tests: false,
            reading: Vec::new(),
            libraries: Vec::new(),
            notes: String::new(),
        };
        allow_for_gate(&mut plan, project);
        let write_tests = plan.writes_tests() && project.tester_writes(task.size);
        task.plan = Some(plan);
        Ok(Event::PreparedUnplanned { write_tests })
    }

    /// Makes the folder of a task whose kept branch is to change again, from the branch as the
    /// person's repository has it now. The new work then goes on top of theirs, and writing it
    /// back stays a plain fast-forward.
    fn reopen(&self, task: &mut Task, project: &Project) -> Result<()> {
        let key = task.key();
        projects::ensure_branch(&project.repo, &task.branch)?;
        let start = format!("refs/heads/{}", task.branch);
        self.sandbox
            .create(&key, &project.repo, &start, &task.branch)?;
        // the folder is new: earlier conversations read another one
        self.store.clear_session(task.id)?;
        task.conversations.clear();
        task.answered = None;
        self.sandbox.exclude(&key, ALWAYS_EXCLUDED)?;
        task.env_files.clear();

        let repo = self.repo(task);
        let base = task.base_commit.clone().context("the task has no base")?;
        // the person may have rebased the branch: then it starts where it left the base branch
        if !repo.contains(&base) {
            let onto = format!("refs/heads/{}", project.base);
            self.sandbox
                .receive(&key, &project.repo, &[(&onto, "base")])?;
            task.base_commit = Some(repo.merge_base("refs/bigpace/base", "HEAD")?);
        }
        let base = task.base_commit.clone().context("the task has no base")?;
        let wanted = tools::wanted(&|file| repo.show(&base, file));
        if !wanted.is_empty() {
            self.note(task, &format!("getting {}", wanted.join(" ")))?;
            let result = self.sandbox.tools(&key, &wanted)?;
            ensure!(result.ok, "getting the tools failed:\n{}", result.output);
        }
        if let Some(setup) = &project.checks.setup {
            let result = self.sandbox.run(&key, Profile::Setup, &unlocked(setup))?;
            ensure!(result.ok, "setup failed:\n{}", result.output);
            // what installing wrote is not part of the change
            self.exclude_leftovers(task, &repo, |_| false)?;
            self.sandbox.git(&key, &["checkout", "-q", "--", "."])?;
        }
        task.reopen = false;
        Ok(())
    }

    /// The formatters the untouched code passes: what agents write is then put through them.
    fn formatters(&self, task: &Task, project: &Project, repo: &Repo) -> Result<Vec<String>> {
        let base = task.base_commit.clone().context("the task has no base")?;
        let found = format::find(&project.checks, &repo.files(&base)?, &|file| {
            repo.show(&base, file)
        });
        let mut kept = Vec::new();
        for formatter in found {
            let check = &formatter.check;
            if self.sandbox.run(&task.key(), Profile::Checks, check)?.ok {
                self.note(
                    task,
                    &format!("new code is formatted with `{}`", formatter.fix),
                )?;
                kept.push(formatter.fix);
            } else {
                self.note(
                    task,
                    &format!("not formatting: `{check}` fails on the code as it is"),
                )?;
            }
        }
        Ok(kept)
    }

    /// Puts what was just written through the project's formatters. Where one fails, the checks
    /// have their say.
    fn tidy(&self, task: &Task) -> Result<()> {
        // a merge brings in what others wrote, which is theirs to format
        if task.merging.is_some() {
            return Ok(());
        }
        for fix in &task.formatters {
            if !self.sandbox.run(&task.key(), Profile::Checks, fix)?.ok {
                self.note(task, &format!("`{fix}` failed"))?;
            }
        }
        Ok(())
    }

    fn plan(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let prompt = prompts::planner(task, project, &self.risky_areas(project)?);
        let answer = self.ask(task, Role::Planner, prompt, None, false);
        self.restore_folder(task)?;
        let mut plan: Plan = match answer? {
            Answer::Got(plan) => plan,
            Answer::Stop(event) => return Ok(event),
        };
        // a question needs its answer; whether to read the plan was the person's to say. Where the
        // app confirmed for them, a risky area the planner found is theirs to look at first
        let needs_approval = task.plan_first
            || !plan.questions.is_empty()
            || (task.self_confirmed && !plan.risky_areas.is_empty());
        allow_for_gate(&mut plan, project);
        task.documentation = match project.lookup {
            true => self.documentation(task, &plan.libraries)?,
            false => None,
        };
        let write_tests = plan.writes_tests() && project.tester_writes(task.size);
        task.plan = Some(plan);
        task.feedback = None;
        Ok(Event::Planned {
            needs_approval,
            write_tests,
        })
    }

    /// Looks up what the planner named, so that the writer has it whether or not it would have
    /// asked. One that can't be had is noted, and the task goes on without it.
    fn documentation(&self, task: &Task, libraries: &[Library]) -> Result<Option<String>> {
        let context7 = lookup::Server::new(&[], self.web);
        let mut text = String::new();
        for library in libraries.iter().take(MOST_LIBRARIES) {
            match context7.documentation(&library.name, &library.version, &library.question) {
                Ok((id, found)) => {
                    let question = &library.question;
                    self.note(task, &format!("looked up {id} for the writer: {question}"))?;
                    text.push_str(&format!("\n## {} ({id})\n\n{found}\n", library.name));
                }
                Err(error) => {
                    let name = &library.name;
                    self.note(task, &format!("no documentation for {name}: {error:#}"))?;
                }
            }
        }
        Ok((!text.is_empty()).then_some(text))
    }

    /// How a round ended: kept for the panel, and put in the timeline.
    pub(crate) fn record(&self, task: &mut Task, round: u32, ended: &str) -> Result<()> {
        // a pass over a change that passed is no round, and mustn't read as one that failed
        if task.polish.is_some() {
            return self.note(task, &format!("fixing small findings: {ended}"));
        }
        let line = format!("Round {round}: {ended}");
        self.note(task, &line)?;
        task.results.push(line);
        Ok(())
    }

    /// Puts the folder back to the last commit: what was tried there, by a planner's or a
    /// reviewer's commands among others, is no part of the work.
    pub(crate) fn restore_folder(&self, task: &Task) -> Result<()> {
        self.repo(task).as_committed()
    }

    /// Keeps what setup and checks left in the folder out of the task, apart from `keep`.
    pub(crate) fn exclude_leftovers(
        &self,
        task: &Task,
        repo: &Repo,
        keep: impl Fn(&str) -> bool,
    ) -> Result<()> {
        let leftovers: String = repo
            .untracked()?
            .split_terminator('\0')
            .filter(|path| !keep(path))
            .map(literal_pattern)
            .collect();
        self.sandbox.exclude(&task.key(), &leftovers)
    }

    fn write_tests(&self, task: &mut Task, project: &Project) -> Result<Event> {
        // What is asked of an open pull request may be a change, or only more coverage, and so
        // may what a review asks of code that is already committed. For the rest: new behaviour
        // is tested by tests that fail until it exists, and where behaviour isn't meant to
        // change, tests that fail now would be asking for a change.
        let expected = if task.pr.is_some() || task.check_report.is_some() {
            Expected::Either
        } else if task
            .plan
            .as_ref()
            .is_none_or(|plan| plan.task_type.writes_tests_first())
        {
            Expected::Fail
        } else {
            Expected::Pass
        };
        if std::mem::take(&mut task.skip_tests) {
            // what the tester left, such as a test configuration, is no part of the change
            self.restore_folder(task)?;
            return Ok(Event::TestsSkipped);
        }
        let mut none = NoTests::default();
        if !task.verify_tests {
            match self.run_tester(task, project, expected)? {
                ControlFlow::Break(stuck) => return Ok(stuck),
                ControlFlow::Continue(said) => none = said,
            }
        }
        task.verify_tests = false;
        // the tester may just have given the commands that run its tests
        let project = &effective(project, task);
        let repo = self.repo(task);
        let base = task.base_commit.clone().context("the task has no base")?;
        // Compared with the base, so tests committed by an interrupted attempt count too.
        let tests: Vec<Change> = repo
            .stage_and_compare(&base)?
            .into_iter()
            .filter(|change| protect::is_test_file(&change.path))
            .collect();
        if tests.is_empty() {
            return self.no_tests(task, none);
        }
        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(stuck);
        }
        // tests that were just set up need what the setup installs
        let set_up = project.gate == Gate::SetUp;
        if set_up && let Some(setup) = &project.checks.setup {
            let result = self
                .sandbox
                .run(&task.key(), Profile::Setup, &unlocked(setup))?;
            if let Some(stuck) = setup_failed(result) {
                return Ok(stuck);
            }
            // of what installing wrote, only a new lock file or manifest is part of the change
            self.exclude_leftovers(task, &repo, protect::is_manifest)?;
            repo.stage_and_compare(&base)?;
        }
        let result = self
            .sandbox
            .run(&task.key(), Profile::Checks, &project.checks.test)?;
        if set_up {
            // no test ran on the untouched code, so what a run leaves behind is noted now
            self.exclude_leftovers(task, &repo, |_| false)?;
            self.sandbox
                .git(&task.key(), &["checkout", "-q", "--", "."])?;
        }
        if expected == Expected::Fail && result.ok {
            task.feedback = Some(format!(
                "The tests passed before the change existed. Make them check what is missing:\n{}",
                result.output
            ));
            return Ok(Event::Stuck(Need::NewTestsPass));
        }
        // where the tests failed before the tester began, a failure says nothing about its own
        let failed_before = task
            .start_report
            .as_deref()
            .is_some_and(checks::tests_failed);
        if expected == Expected::Pass && !result.ok && !failed_before {
            task.feedback = Some(format!(
                "The tests have to pass before the change, and they failed:\n{}",
                result.output
            ));
            return Ok(Event::Stuck(Need::NewTestsFail));
        }
        let committed = repo.commit(author(project), &format!("test: {}", plain(&task.title)))?;
        task.tests_commit = Some(repo.head()?);
        if expected == Expected::Either {
            // what was asked for is still the implementer's to hear
            if !committed {
                let why = match none.reason.as_str() {
                    "" => String::new(),
                    reason => format!(": {reason}"),
                };
                self.note(task, &format!("the tester changed no tests{why}"))?;
            }
        } else {
            task.feedback = None;
        }
        Ok(Event::TestsWritten)
    }

    /// Stops for the person where there is no test, with what the tester said about it.
    fn no_tests(&self, task: &mut Task, said: NoTests) -> Result<Event> {
        let asked = "You wrote no test files. Write them, or say in no_tests why there are none.";
        // on an open pull request the feedback holds what was asked for, which still stands
        task.feedback = Some(match task.feedback.take() {
            Some(before) if task.pr.is_some() && !before.contains(asked) => {
                format!("{before}\n{asked}")
            }
            Some(before) if task.pr.is_some() => before,
            _ => asked.into(),
        });
        if !said.reason.is_empty() {
            self.note(task, &format!("the tester wrote no tests: {}", said.reason))?;
        }
        Ok(Event::Stuck(Need::NoTestsWritten {
            reason: said.reason,
            expected: said.expected,
        }))
    }

    /// Has the tests written, and keeps only what a tester may change. Breaks with what stops
    /// the step there, and otherwise goes on with what the tester said about writing none.
    fn run_tester(
        &self,
        task: &mut Task,
        project: &Project,
        expected: Expected,
    ) -> Result<ControlFlow<Event, NoTests>> {
        let set_up = project.gate == Gate::SetUp;
        let files = self.files_for(task, For::Worker);
        let prompt = prompts::tester(task, project, expected, set_up, &files);
        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(ControlFlow::Break(stuck));
        }
        let answer: WorkerAnswer = match self.ask(task, Role::Tester, prompt, None, false)? {
            Answer::Got(answer) => answer,
            Answer::Stop(event) => return Ok(ControlFlow::Break(event)),
        };
        if let Some(question) = answer.question() {
            return Ok(ControlFlow::Break(question));
        }
        task.handover.clone_from(&answer.summary);
        let mut said = answer.no_tests.unwrap_or_default();
        if said.reason.trim().is_empty() {
            said.reason = answer.summary.unwrap_or_default();
        }
        said.reason = said.reason.trim().to_string();
        self.tidy(task)?;
        let repo = self.repo(task);
        let head = repo.head()?;
        for change in repo.stage_and_compare(&head)? {
            if !protect::is_test_file(&change.path)
                && !(set_up && protect::is_test_setup(&change.path))
            {
                repo.restore(&head, &change)?;
                self.note(
                    task,
                    &format!("undid the tester's change to {}", change.path),
                )?;
            }
        }
        if !set_up || task.test_command.is_some() {
            return Ok(ControlFlow::Continue(said));
        }
        // a command the person reads and allows before it is the task's
        let Some(command) = one_command(answer.test_command) else {
            task.feedback = Some("Put the command that runs the tests in test_command.".into());
            return Ok(ControlFlow::Break(Event::Stuck(Need::NoTestsWritten {
                reason: "The tester set tests up without one command that runs them.".into(),
                expected: false,
            })));
        };
        let setup = one_command(answer.setup_command);
        // commands the person read when the project was made don't need reading again
        if let Some(agreed) = &project.agreed
            && agreed.test == command
            && (setup.is_none() || setup == agreed.setup)
        {
            task.test_command = Some(command);
            task.setup_command.clone_from(&agreed.setup);
            return Ok(ControlFlow::Continue(said));
        }
        Ok(ControlFlow::Break(Event::Stuck(Need::ConfirmTests {
            command,
            setup,
        })))
    }

    /// The files the plan names, as they are now.
    fn files_for(&self, task: &Task, who: For) -> String {
        let reading = task.plan.as_ref().map(|plan| plan.reading.as_slice());
        reading::of(&self.repo(task), reading.unwrap_or_default(), who)
    }

    fn implement(&self, task: &mut Task, project: &Project, round: u32) -> Result<Event> {
        let prompt = prompts::worker(task, project, &self.files_for(task, For::Worker));
        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(stuck);
        }
        // fixing small findings is no last attempt, whatever round it follows
        let last = round >= task.max_rounds && task.polish.is_none();
        let again = self.earlier(task, Role::Implementer, last)?.map(|before| {
            let said = prompts::implementer_again(task, &before);
            (before.session, said)
        });
        let answer: WorkerAnswer = match self.ask(task, Role::Implementer, prompt, again, last)? {
            Answer::Got(answer) => answer,
            Answer::Stop(event) => return Ok(event),
        };
        if let Some(question) = answer.question() {
            return Ok(question);
        }
        task.handover.clone_from(&answer.summary);
        let key = task.key();
        let repo = self.repo(task);
        // where a tester wrote them, the implementer may not change them, only dispute one
        let gated = project.tester_writes(task.size);
        if let Some(dispute) = answer.disputed_test.filter(|_| gated) {
            // a tester can't work in the middle of a merge
            if task.merging.take().is_some() {
                repo.abort_merge()?;
                return Ok(Event::Stuck(Need::Outdated {
                    why: format!(
                        "While resolving the conflict, the implementer found the test in {} \
                         wrong: {}. Resolve it on GitHub, then press Update.",
                        dispute.file, dispute.reason
                    ),
                }));
            }
            // The attempt is built on a test that may be wrong: start again from the commit.
            task.conversations.clear();
            self.restore_folder(task)?;
            task.feedback = Some(format!(
                "The implementer says the test in {} is wrong: {}. Check it, and fix it if so.",
                dispute.file, dispute.reason
            ));
            task.learn(&format!(
                "the implementer said the test in {} was wrong: {}",
                dispute.file, dispute.reason
            ));
            self.record(task, round, "a test is disputed")?;
            // the tester looks first: the person is asked if the two still disagree
            if !task.disputed && round < task.max_rounds {
                task.disputed = true;
                return Ok(Event::Disputed);
            }
            return Ok(Event::Stuck(Need::TestDisputed {
                file: dispute.file,
                reason: dispute.reason,
            }));
        }

        // before the gate, so that a test file the formatter touched goes back with the rest
        self.tidy(task)?;

        // The test gate: everything the last commit protects goes back. In a merge, what git
        // made of it is what is protected.
        let head = repo.head()?;
        let merging = task.merging.clone();
        let gate = merging.as_ref().map_or(&head, |merge| &merge.tree).clone();
        let mut changes = repo.stage_and_compare(&gate)?;
        let mut undone = Vec::new();
        for change in changes
            .iter()
            .filter(|c| gated && protect::is_test_file(&c.path))
        {
            repo.restore(&gate, change)?;
            undone.push(change.path.clone());
        }
        let mut problems = String::new();
        if !undone.is_empty() {
            let list = undone.join(", ");
            self.note(task, &format!("undid changes to test files: {list}"))?;
            problems.push_str(&format!("Your changes to test files were undone: {list}\n"));
        }
        if scripts_changed(&repo, &scripts_compared_with(task, &head)) {
            task.feedback = Some(
                "You changed a script in package.json that was there already, or added one npm \
                 runs by itself. Put \"scripts\" back as it was. A new script of another name is \
                 fine."
                    .into(),
            );
            task.learn("package.json scripts were changed, which isn't allowed");
            self.record(task, round, "package.json scripts were changed")?;
            return Ok(Event::ChecksFailed);
        }

        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(stuck);
        }
        // after a merge, the base may have brought dependencies that aren't installed yet
        if let Some(setup) = &project.checks.setup
            && (merging.is_some() || changes.iter().any(|c| protect::is_manifest(&c.path)))
        {
            // a locked install refuses a manifest the lock file doesn't match yet
            let setup = unlocked(setup);
            let result = self.sandbox.run(&key, Profile::Setup, &setup)?;
            if !result.ok {
                task.feedback = Some(format!("Setup failed:\n{}", result.output));
                self.record(task, round, "setup failed")?;
                return Ok(Event::ChecksFailed);
            }
            changes = repo.stage_and_compare(&gate)?;
        }
        if let Some(merge) = &merging {
            let marked: Vec<&str> = merge
                .conflicts
                .iter()
                .map(String::as_str)
                .filter(|path| has_markers(repo.show_staged(path)))
                .collect();
            if !marked.is_empty() {
                let files = marked.join(", ");
                task.feedback = Some(format!("Conflict markers are still in: {files}"));
                self.record(task, round, "conflicts are not resolved")?;
                return Ok(Event::ChecksFailed);
            }
        }
        warn_about(
            task,
            project,
            changes.iter().map(|change| change.path.as_str()),
        );

        let outcome = checks::run(self.sandbox, &key, &project.checks)?;
        if !outcome.passed {
            task.learn(&format!("checks failed:\n{}", end_of(&outcome.report)));
            task.feedback = Some(format!("{problems}{}", outcome.report));
            self.record(
                task,
                round,
                &format!("{} failed", outcome.failed.join(" and ")),
            )?;
            return Ok(Event::ChecksFailed);
        }
        // Commits what was staged before the checks ran, so their output stays out.
        let title = plain(&task.title);
        let message = if merging.is_some() {
            format!("Merge the base branch into {}", task.branch)
        } else if task.pr.is_some() {
            format!("{title}: fixes")
        } else if task.review.is_some() {
            format!("{title}: review fixes")
        } else {
            title
        };
        let committed = repo.commit(author(project), &message)?;
        if !committed && task.polish.is_some() {
            self.drop_polish(task, "nothing was changed")?;
            return Ok(Event::PolishDropped);
        }
        // a change asked of a pull request, and all that was done for it has been undone
        if !committed && !undone.is_empty() && task.pr.is_some() {
            task.feedback = Some(problems);
            self.record(task, round, "only test files were changed")?;
            return Ok(Event::Stuck(Need::OnlyTests {
                files: undone.join("\n"),
            }));
        }
        if !committed && task.base_commit.as_deref() == Some(head.as_str()) {
            task.feedback = Some(format!("{problems}You changed nothing."));
            self.record(task, round, "nothing was changed")?;
            return Ok(Event::ChecksFailed);
        }
        // the tests of a merge are two people's, and proving them would be proving theirs
        if !gated && project.gate == Gate::Tests && merging.is_none() {
            // a pass over small findings can't fail for this: the change has passed already
            let may_ask = task.polish.is_none() && round < task.max_rounds;
            if let Some(back) = self.prove_tests(task, project, answer.no_tests, may_ask)? {
                task.feedback = Some(back);
                self.record(task, round, "the tests are not enough")?;
                return Ok(Event::ChecksFailed);
            }
        }
        task.check_report = Some(outcome.report);
        // not sooner: until this is committed, a disputed test puts the folder back to the start
        task.start_report = None;
        task.feedback = None;
        task.merging = None;
        self.record(task, round, "checks passed")?;
        Ok(Event::ChecksPassed)
    }

    /// What the person finished by hand, or with another tool: checked as it is committed on
    /// their branch. What fails goes to the implementer, and what passes to the reviewer.
    fn check_back(&self, task: &mut Task, project: &Project) -> Result<Event> {
        if let Some(stuck) = self.place_env(task, project)? {
            return Ok(stuck);
        }
        let key = task.key();
        let repo = self.repo(task);
        let mut base = task.base_commit.clone().context("the task has no base")?;
        // where they merged the base branch in, what it brought is not the task's change
        let onto = if task.finish.opens_pr() {
            self.forge.fetch(&project.repo, task.pr_base(project))?
        } else {
            format!("refs/heads/{}", project.base)
        };
        self.sandbox
            .receive(&key, &project.repo, &[(&onto, "base")])?;
        let parted = repo.merge_base("refs/bigpace/base", "HEAD")?;
        if repo.merge_base(&base, &parted)? == base {
            base = parted;
            task.base_commit = Some(base.clone());
        }
        ensure!(
            repo.head()? != base,
            "{} holds nothing of this task: commit your work on it first",
            task.branch
        );
        let changed = repo.changed(&base)?;
        warn_about(task, project, changed.iter().map(String::as_str));
        let outcome = checks::run(self.sandbox, &key, &project.checks)?;
        // what the checks wrote is not part of the change
        self.exclude_leftovers(task, &repo, |_| false)?;
        self.sandbox.git(&key, &["checkout", "-q", "--", "."])?;
        if !outcome.passed {
            task.feedback = Some(outcome.report);
            let failed = format!("{} failed", outcome.failed.join(" and "));
            self.record(task, 1, &failed)?;
            return Ok(Event::ChecksFailed);
        }
        task.check_report = Some(outcome.report);
        self.note(task, "checks passed on what you committed")?;
        Ok(Event::ChecksPassed)
    }

    /// Proves what it can of the tests an implementer wrote along with its change: that there
    /// are some where the plan calls for them, that new ones fail without the change, and that
    /// old ones weren't loosened to pass it. Returns what to send the implementer back with,
    /// which `may_ask` allows once for each. What else is found is a warning, for the reviewer
    /// and the person.
    fn prove_tests(
        &self,
        task: &mut Task,
        project: &Project,
        said: Option<NoTests>,
        may_ask: bool,
    ) -> Result<Option<String>> {
        let Some(plan) = &task.plan else {
            return Ok(None);
        };
        let (wanted, fails_first) = (plan.writes_tests(), plan.task_type.writes_tests_first());
        task.warnings.retain(|w| !w.starts_with(ABOUT_TESTS));
        let base = task.base_commit.clone().context("the task has no base")?;
        let repo = self.repo(task);
        let changes = repo.committed(&base)?;
        let (tests, code): (Vec<&Change>, Vec<&Change>) = changes
            .iter()
            .partition(|change| protect::is_test_file(&change.path));
        let added = tests.iter().any(|change| change.status != 'D');
        let inline = code
            .iter()
            .any(|change| inline_tests_changed(&repo, &base, &change.path));
        if wanted && !added && !inline {
            let said = said.unwrap_or_default();
            let reason = said.reason.trim();
            if reason.is_empty() && may_ask && !task.asked_for_tests {
                task.asked_for_tests = true;
                task.learn("the implementer wrote no tests where the change needed them");
                return Ok(Some(
                    "You wrote no tests. Write them, or say in no_tests why there are none.".into(),
                ));
            }
            let why = match reason {
                "" => String::new(),
                reason => format!(": {reason}"),
            };
            if said.expected {
                self.note(task, &format!("no new tests{why}"))?;
            } else {
                task.warnings
                    .push(format!("{ABOUT_TESTS}none were written{why}"));
            }
            return Ok(None);
        }
        let test = &project.checks.test;
        // What new tests may need in order to run at all stays as the change made it.
        let taken_back: Vec<&&Change> = code
            .iter()
            .filter(|change| !protect::is_test_setup(&change.path))
            .collect();
        // Only where the old code is the agents' own starting point, and it is meant to differ.
        let fresh = task.pr.is_none() && !task.starts_unfinished();
        if fails_first
            && fresh
            && added
            && !taken_back.is_empty()
            && self.passes_with(task, &base, &taken_back, test, false)?
        {
            if may_ask && !task.asked_for_proof {
                task.asked_for_proof = true;
                task.learn("the implementer's new tests also passed without its change");
                return Ok(Some(
                    "Your new tests also pass with the old code, so they don't test your \
                     change. Make them fail without it, and check that the test command runs \
                     them."
                        .into(),
                ));
            }
            task.warnings.push(format!(
                "{ABOUT_TESTS}the new ones pass without the change too"
            ));
        }
        let older: Vec<&&Change> = tests.iter().filter(|change| change.status != 'A').collect();
        if !older.is_empty() {
            // tried again before it counts, as any check is
            if !self.passes_with(task, &base, &older, test, true)? {
                let files: Vec<&str> = older.iter().map(|change| change.path.as_str()).collect();
                task.warnings.push(format!(
                    "{ABOUT_TESTS}older ones were changed, and as they were they fail now: {}",
                    files.join(", ")
                ));
            }
        }
        Ok(None)
    }

    /// Whether the tests pass with `changes` put back to how they were at `base`. The folder is
    /// as committed again afterwards, and the task is marked while it isn't.
    fn passes_with(
        &self,
        task: &mut Task,
        base: &str,
        changes: &[&&Change],
        test: &str,
        again: bool,
    ) -> Result<bool> {
        task.proving = true;
        self.store.save_task(task)?;
        let ran = (|| {
            let repo = self.repo(task);
            for change in changes {
                repo.restore(base, change)?;
            }
            let run = || self.sandbox.run(&task.key(), Profile::Checks, test);
            let mut result = run()?;
            if !result.ok && again {
                result = run()?;
            }
            anyhow::Ok(result.ok)
        })();
        self.restore_folder(task)?;
        task.proving = false;
        ran
    }

    /// What the reviewer's diff starts from, so that it holds only what the agents changed.
    fn reviewed_from(&self, task: &Task) -> Result<String> {
        let base = task.base_commit.clone().context("the task has no base")?;
        match &task.from_commit {
            // After an update the base is the pull request's, which doesn't have what the person
            // had committed. Both together are what the agents' work stands on. Where git can't
            // combine them, the reviewer gets the person's commits too rather than too little.
            Some(from) if *from != base => {
                Ok(self.repo(task).merged_tree(from, &base).unwrap_or(base))
            }
            _ => Ok(base),
        }
    }

    pub(crate) fn review(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let from = self.reviewed_from(task)?;
        let diff = self.repo(task).diff(&from)?;
        let prompt = prompts::reviewer(task, &from, &diff, &self.files_for(task, For::Reviewer));
        let again = match self.earlier(task, Role::Reviewer, false)? {
            Some(before) => {
                let since = self.repo(task).diff(&before.commit)?;
                let said = prompts::reviewer_again(task, &before.commit, &since);
                Some((before.session, said))
            }
            None => None,
        };
        let screen = self.store.project(&task.project)?.screen;
        // Only the reviewer's own pictures count. A run that goes on keeps the ones it took.
        let step = format!("{:?}", task.state);
        if screen.is_some()
            && task
                .answered
                .as_ref()
                .is_none_or(|before| before.step != step)
            && self.store.session(task.id, &step)?.is_none()
        {
            let clear = "rm -rf .bigpace-screenshots";
            self.sandbox.run(&task.key(), Profile::Checks, clear)?;
        }
        let answer = self.ask(task, Role::Reviewer, prompt, again, false);
        self.restore_folder(task)?;
        let mut review: Review = match answer? {
            Answer::Got(review) => review,
            Answer::Stop(event) => return Ok(event),
        };
        if review.done_when.len() != task.done_when.len() {
            // no use starting a retry from this answer
            task.answered = None;
            self.forget(task, Role::Reviewer)?;
            bail!("the reviewer didn't judge every \"Done when\" item");
        }
        for finding in &mut review.findings {
            finding.tests |= protect::is_test_file(finding.path());
        }
        match (screen, self.store.folder()) {
            (Some(_), Some(data)) => screen::keep(self.sandbox, data, &task.key(), &mut review)?,
            // nothing was there to take them with, or nowhere to keep them
            _ => review.done_when.iter_mut().for_each(|v| v.pictures.clear()),
        }
        // only a tester's own tests are kept from the implementer
        let gated = project.tester_writes(task.size);
        let tests = gated && review.findings.iter().any(|f| f.blocking && f.tests);
        let passes = review.passes(task.done_when.len());
        if !passes {
            let mut feedback = String::from("The review found:\n");
            for (item, verdict) in task.done_when.iter().zip(&review.done_when) {
                if !verdict.met {
                    feedback.push_str(&format!("- not done: {item}: {}\n", verdict.evidence));
                }
            }
            for finding in review.findings.iter().filter(|f| f.blocking) {
                let whose = match gated && finding.tests {
                    true => " (a test: the tester's to fix)",
                    false => "",
                };
                feedback.push_str(&format!(
                    "- {} {}{whose}\n",
                    finding.file, finding.description
                ));
            }
            task.feedback = Some(feedback);
        }
        let unmet: Vec<String> = task
            .done_when
            .iter()
            .zip(&review.done_when)
            .filter(|(_, verdict)| !verdict.met)
            .map(|(item, verdict)| format!("{item}: {}", verdict.evidence))
            .collect();
        for unmet in unmet {
            task.learn(&format!("the review found this not done: {unmet}"));
        }
        // a matter of taste is nothing to learn from
        for finding in review.findings.iter().filter(|f| f.blocking || f.fix) {
            task.learn(&format!(
                "the review found: {} {}",
                finding.file, finding.description
            ));
        }
        if let State::Reviewing { round } = task.state {
            let unmet = review.done_when.iter().filter(|v| !v.met).count();
            let open = unmet + review.findings.iter().filter(|f| f.blocking).count();
            let ended = match (passes, open) {
                (true, _) => "passed review".to_string(),
                (false, 1) => "review found 1 change".to_string(),
                (false, open) => format!("review found {open} changes"),
            };
            self.record(task, round, &ended)?;
        }
        let small: Vec<String> = review
            .findings
            .iter()
            .filter(|f| !f.blocking && f.fix && !(gated && f.tests))
            .map(|f| format!("- {} {}\n", f.file, f.description))
            .collect();
        if passes && !task.polished && !small.is_empty() {
            task.polished = true;
            task.polish = Some(Polish {
                commit: self.repo(task).head()?,
                review: review.clone(),
                check_report: task.check_report.clone(),
                handover: task.handover.clone(),
                warnings: task.warnings.clone(),
            });
            task.feedback = Some(format!(
                "The change passed review. Fix these small things too, and change nothing \
                 else:\n{}",
                small.concat()
            ));
            task.review = Some(review);
            return Ok(Event::Polish);
        }
        if passes {
            task.polish = None;
        }
        task.review = Some(review);
        Ok(if passes {
            Event::ReviewPassed
        } else {
            Event::ReviewFailed { tests }
        })
    }
}

/// The event that stops a task whose tools or setup command failed; none if it worked.
pub(crate) fn setup_failed(result: CommandResult) -> Option<Event> {
    let output = result.output;
    (!result.ok).then_some(Event::Stuck(Need::SetupFailed { output }))
}

/// Whether a task starts on its setup's suggestion without the person: in a project they trust,
/// unless it is one they would want to see first.
fn runs_by_itself(task: &Task, project: &Project) -> bool {
    project.trusted
        && task.size != Size::Critical
        && task.risky_areas().is_empty()
        && !task.others_issue()
        && !task.done_when.is_empty()
}

/// Notes on the task which changed files the person should look at themselves.
fn warn_about<'a>(task: &mut Task, project: &Project, paths: impl Iterator<Item = &'a str>) {
    let paths: Vec<&str> = paths.collect();
    let checking = paths
        .iter()
        .filter(|path| protect::is_check_config(path))
        .map(|path| format!("{path} changes how checks or commits work"));
    let risky = paths.iter().filter_map(|changed| {
        let under = |path: &&String| protect::is_under(changed, path);
        let path = project.risky_paths.iter().find(under)?;
        Some(format!("{changed}{IN_A_RISKY_PATH}{path})"))
    });
    for warning in checking.chain(risky).collect::<Vec<_>>() {
        if !task.warnings.contains(&warning) {
            task.warnings.push(warning);
        }
    }
}

/// Why a pass over small findings is given up, if this is how it ends. It can't stop a task,
/// except where a safety rule was broken: that the person must see.
fn spoils_polish(task: &Task, event: &Event) -> Option<String> {
    task.polish.as_ref()?;
    match event {
        Event::ChecksFailed => Some("the checks failed".into()),
        Event::ReviewFailed { .. } => Some("the review found problems".into()),
        Event::Stuck(Need::Blocked { .. }) => None,
        Event::Stuck(need) => Some(need.in_a_line(task.max_rounds)),
        _ => None,
    }
}

/// The kept branch holding the work a task was made to build on, where the project's base branch
/// doesn't have it. One that was stopped or removed is passed over for the one before it.
pub(crate) fn work_before(store: &Store, task: &Task, project: &Project) -> Option<String> {
    let mut next = task.after;
    while let Some(id) = next {
        let before = store.task(id).ok()?;
        match before.state {
            State::Merged => return None,
            State::Done => {
                let branch = format!("refs/heads/{}", before.branch);
                let base = format!("refs/heads/{}", project.base);
                let merged = ["merge-base", "--is-ancestor", &branch, &base];
                let kept = projects::ensure_branch(&project.repo, &before.branch).is_ok()
                    && projects::git(&project.repo, &merged).is_err();
                return kept.then_some(before.branch);
            }
            _ => next = before.after,
        }
    }
    None
}

/// The ref of the user's repository a task starts from: the branch the person named, or the
/// project's base branch.
fn local_start(task: &Task, project: &Project) -> Result<String> {
    let Some(branch) = &task.from_branch else {
        return Ok(format!("refs/heads/{}", project.base));
    };
    projects::ensure_branch(&project.repo, branch)?;
    // The finished work would move the person's branch. Windows doesn't tell names apart by case.
    ensure!(
        !branch.eq_ignore_ascii_case(&task.branch),
        "this task's own work goes on a branch called {branch}, so it can't start from it: \
         rename one of the two"
    );
    Ok(format!("refs/heads/{branch}"))
}

/// How the new tests should do before the implementer has had a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expected {
    Fail,
    Pass,
    /// Either is fine.
    Either,
}

/// The end of a report, which is where it says what failed.
fn end_of(report: &str) -> &str {
    let from = report.char_indices().rev().nth(499);
    from.map_or(report, |(at, _)| &report[at..])
}

/// Whether a Rust source file's own test module differs from what it was. Such tests can't be
/// run against the old code, being in the file that holds the new.
fn inline_tests_changed(repo: &Repo, base: &str, path: &str) -> bool {
    let module = |commit: &str| {
        let text = repo.show(commit, path)?;
        Some(text.split_once("#[cfg(test)]")?.1.to_string())
    };
    path.ends_with(".rs") && module("HEAD").is_some_and(|now| module(base) != Some(now))
}

/// What the project has decides over what anyone says about tests.
fn allow_for_gate(plan: &mut Plan, project: &Project) {
    plan.no_tests = project.gate == Gate::Open;
    plan.add_tests |= project.gate == Gate::SetUp;
}

/// Puts a suggestion on the task, within what the rules allow. "When it's done" and the number
/// of rounds stay the person's: a task's text may be anyone's.
fn suggest(task: &mut Task, answer: SetupAnswer, own: &OwnModels) {
    task.size = answer.size;
    let mut models = own.over(answer.models);
    // what isn't small has design to get right, which the best model plans
    let designed = task.size != Size::Small;
    if designed && own.planner.is_none() {
        models.planner = Model::Opus;
    }
    task.models = Some(models);
    // a new suggestion starts again from what is usual for its size
    task.efforts = None;
    task.tests_first = answer.tests_first;
    if task.done_when.is_empty() {
        task.done_when = answer
            .done_when
            .iter()
            .map(|item| item.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|item| !item.is_empty())
            .take(MOST_SUGGESTED)
            .collect();
    }
    task.setup = Some(SetupNotes {
        reason: answer.reason.trim().into(),
        brief: answer.brief.trim().into(),
        risky_areas: answer.risky_areas,
    });
    let advised = task.plan_advised();
    task.plan_step = answer.plan || advised || designed;
    task.plan_first |= advised;
}

/// The project as this task sees it: where it has no tests of its own, the task's commands.
pub(crate) fn effective(project: &Project, task: &Task) -> Project {
    let mut project = project.clone();
    if project.gate == Gate::SetUp
        && task.tests_there
        && let Some(agreed) = &project.agreed
    {
        project.gate = Gate::Tests;
        project.checks = agreed.clone();
    }
    if project.gate != Gate::Tests {
        project.checks.test = task.test_command.clone().unwrap_or_default();
        if task.setup_command.is_some() {
            project.checks.setup.clone_from(&task.setup_command);
        }
    }
    project
}

/// An agent's command, if it is one line of a sensible length.
pub(crate) fn one_command(command: Option<String>) -> Option<String> {
    let command = command?.trim().to_string();
    let fine = !command.is_empty()
        && command.chars().count() <= 200
        && !command.chars().any(char::is_control);
    fine.then_some(command)
}

pub(crate) fn author(project: &Project) -> (&str, &str) {
    (&project.author_name, &project.author_email)
}

fn parse<T: DeserializeOwned>(role: Role, value: Value) -> Result<T> {
    serde_json::from_value(value)
        .with_context(|| format!("the {}'s answer has the wrong shape", role.name()))
}

/// The setup command without what stops it updating the lock file.
fn unlocked(setup: &str) -> String {
    setup
        .replace("npm ci", "npm install")
        .replace(" --frozen-lockfile", "")
        .replace(" --immutable", "")
}

/// The line for git's exclude list that matches exactly this path.
pub(crate) fn literal_pattern(path: &str) -> String {
    let mut pattern = String::from("/");
    for character in path.chars() {
        if matches!(character, '*' | '?' | '[' | '\\' | ' ') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern.push('\n');
    pattern
}

/// Whether a file still has the lines git puts around a conflict.
pub(crate) fn has_markers(content: Option<String>) -> bool {
    content.is_some_and(|text| {
        text.lines()
            .any(|line| line.starts_with("<<<<<<< ") || line.starts_with(">>>>>>> "))
    })
}

/// npm runs these by itself while it installs.
const INSTALL_SCRIPTS: &[&str] = &[
    "preinstall",
    "install",
    "postinstall",
    "prepublish",
    "preprepare",
    "prepare",
    "postprepare",
    "dependencies",
];

/// The commit or tree whose package.json scripts the implementer's are compared with. In a
/// merge, what git made of it, unless a conflict left no scripts there to compare with.
fn scripts_compared_with(task: &Task, head: &str) -> String {
    let Some(merge) = &task.merging else {
        return head.into();
    };
    let unreadable = merge.conflicts.iter().any(|path| path == "package.json");
    match &task.base_commit {
        Some(base) if unreadable => base.clone(),
        _ => merge.tree.clone(),
    }
}

/// The check commands run package.json scripts, so the implementer can't change those, or add
/// one that runs without being asked for. Other new scripts are part of the work.
pub(crate) fn scripts_changed(repo: &Repo, commit: &str) -> bool {
    let scripts = |text: Option<String>| {
        let package: Value = serde_json::from_str(&text?).ok()?;
        Some(package["scripts"].as_object().cloned().unwrap_or_default())
    };
    let Some(before) = scripts(repo.show(commit, "package.json")) else {
        return false;
    };
    // removed, or no longer readable
    let Some(after) = scripts(repo.show_staged("package.json")) else {
        return true;
    };
    let runs_by_itself = |name: &str| {
        INSTALL_SCRIPTS.contains(&name)
            || ["pre", "post"].iter().any(|when| {
                name.strip_prefix(when)
                    .is_some_and(|around| after.contains_key(around))
            })
    };
    before
        .iter()
        .any(|(name, command)| after.get(name) != Some(command))
        || after
            .keys()
            .any(|name| !before.contains_key(name) && runs_by_itself(name))
}

#[cfg(test)]
pub(crate) mod tests;
