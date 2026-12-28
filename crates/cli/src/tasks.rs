//! `bigpace task`: adding tasks and everything that can be done to one.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use bigpace_engine::actions;
use bigpace_engine::commands;
use bigpace_engine::github::{self, Gh};
use bigpace_engine::handoff;
use bigpace_engine::inbox;
use bigpace_engine::lookover;
use bigpace_engine::newtask::{self, NewTask};
use bigpace_engine::projects::{self};
use bigpace_engine::publish;
use bigpace_engine::sandbox::{Sandbox, WslSandbox};
use bigpace_engine::state::{Need, State};
use bigpace_engine::store::{self, Request, Store};
use bigpace_engine::takeover;
use bigpace_engine::task::{Effort, Finish, Model, Task};
use clap::Subcommand;

use super::FinishArg;
use super::drive;

#[derive(Subcommand)]
pub(super) enum TaskCommand {
    Add {
        #[arg(long)]
        project: String,
        /// Take the title and text from this GitHub issue
        #[arg(long)]
        issue: Option<u64>,
        #[arg(long, required_unless_present = "issue")]
        title: Option<String>,
        #[arg(long, default_value = "")]
        description: String,
        /// What must be true when the task is finished; repeatable. An issue's own "Done when"
        /// list is used if you give none
        #[arg(long = "done-when", required_unless_present = "issue")]
        done_when: Vec<String>,
        /// Overrides the project's choice
        #[arg(long, value_enum)]
        when_done: Option<FinishArg>,
        /// Start from the last commit of this branch of yours, which is never changed; the
        /// project's base branch if not given
        #[arg(long, value_name = "BRANCH")]
        from: Option<String>,
    },
    List,
    Show {
        id: u64,
    },
    /// Set up a new task, start a confirmed one, or try a stuck, paused or stopped one again
    #[command(visible_aliases = ["resume", "retry"])]
    Run {
        id: u64,
        /// Passed on to the next agent
        #[arg(long)]
        note: Option<String>,
        /// Tell the project's later tasks the note too
        #[arg(long, requires = "note")]
        remember: bool,
    },
    /// Confirm a setup as suggested, or approve a plan, and continue
    Approve {
        id: u64,
    },
    /// Go on without new tests, where the tester wrote none
    SkipTests {
        id: u64,
    },
    /// Bring an open pull request up to date with its base branch
    Update {
        id: u64,
    },
    /// Ask for a different plan, or for a change to an open pull request
    Changes {
        id: u64,
        comment: String,
        /// The tests have to change too: where a task has a tester, it goes first
        #[arg(long)]
        tests: bool,
        /// Tell the project's later tasks this too
        #[arg(long)]
        remember: bool,
    },
    /// Answer an agent's question and continue
    Answer {
        id: u64,
        text: String,
        /// Tell the project's later tasks this too
        #[arg(long)]
        remember: bool,
    },
    /// Interrupt a task, keeping the agent's conversation
    Pause {
        id: u64,
    },
    /// Stop a task; its work so far is kept
    Stop {
        id: u64,
    },
    /// Put a task's unfinished work on a branch in your repository, and end the task
    TakeOver {
        id: u64,
    },
    /// Print a task as one message to paste into Claude Code, taking its unfinished work over
    HandOff {
        id: u64,
    },
    /// Make a copy of a task's branch with its changes not committed, to read in your editor
    Look {
        id: u64,
    },
    /// Send what you edited in that copy to the agents, as a change request
    SendEdits {
        id: u64,
        /// Anything to say with them
        comment: Option<String>,
    },
    /// Check and review a taken-over task you have finished and committed, then finish it
    CheckBack {
        id: u64,
    },
    /// Forget a task and delete its sandbox folder; a finished branch is kept
    Remove {
        id: u64,
    },
}

/// Continues a task that was just queued, and says where it ended up.
fn follow(store: &Store, data: &Path, id: u64) -> Result<()> {
    if drive(data, None, false)? {
        report(store, &store.task(id)?)
    } else {
        println!("Queued. The running worker picks it up.");
        Ok(())
    }
}

pub(super) fn list(store: &Store) -> Result<()> {
    for task in store.tasks()? {
        println!(
            "{:>4}  {:<40}  {}  [{}]",
            task.id,
            task.title,
            label(store, &task)?,
            task.project
        );
    }
    Ok(())
}

pub(super) fn label(store: &Store, task: &Task) -> Result<String> {
    let mut label = task.state.label(task.max_rounds);
    if task.state == State::PrOpen
        && let Some(alert) = task.pr.as_ref().and_then(|pr| pr.alert.as_ref())
    {
        label = format!("{label}: {}", alert.title());
    }
    Ok(match task.state {
        State::Waiting { until, .. } => format!("{label} until {}", store.clock(until)?),
        _ => label,
    })
}

fn interrupt(store: &Store, data: &Path, id: u64, request: Request) -> Result<()> {
    // holding the lock while changing the task keeps a worker from starting on it meanwhile
    let lock = store::try_lock(data)?;
    if commands::interrupt(store, id, request, lock.is_none())? {
        println!("The worker is stopping the current step.");
    } else {
        println!("{}", label(store, &store.task(id)?)?);
    }
    if request == Request::Stop {
        publish::disarm(store, &Gh, id)?;
    }
    Ok(())
}

pub(super) fn task(
    store: &Store,
    sandbox: &WslSandbox,
    data: &Path,
    command: TaskCommand,
) -> Result<()> {
    match command {
        TaskCommand::Add {
            project,
            issue,
            title,
            description,
            mut done_when,
            when_done,
            from,
        } => {
            let found = store.project(&project)?;
            let finish = when_done.map(Finish::from);
            ensure!(
                found.github.is_some() || !finish.is_some_and(Finish::opens_pr),
                "pull requests need an origin on GitHub: add the project again once it has one"
            );
            let issue = match issue {
                Some(number) => Some(inbox::read(store, &found, number, &github::issue)?),
                None => None,
            };
            if let Some(issue) = &issue
                && done_when.is_empty()
            {
                done_when = github::done_when(&issue.body);
            }
            let title = title
                .or_else(|| issue.as_ref().map(|i| i.title.clone()))
                .context("give the task a --title")?;
            // your own words stay outside the quoted issue
            let (description, note) = match &issue {
                Some(issue) => (issue.body.clone(), description),
                None => (description, String::new()),
            };
            let task = newtask::create(
                store,
                NewTask {
                    project,
                    title,
                    description,
                    done_when,
                    issue: issue.map(|issue| issue.number),
                    note,
                    copy_of: None,
                    from_branch: from,
                    finish,
                },
            )?;
            if task.issue.is_some() {
                println!("{}", task.title);
                for item in &task.done_when {
                    println!("Done when: {item}");
                }
            }
            match task.state {
                State::SettingUp => println!(
                    "Added task {0}. Its project is trusted: work it with: bigpace task run {0}",
                    task.id
                ),
                _ => println!(
                    "Added task {0}. Set it up with: bigpace task run {0}",
                    task.id
                ),
            }
        }
        TaskCommand::List => list(store)?,
        TaskCommand::Show { id } => {
            let task = store.task(id)?;
            println!("{}\n", task.title);
            for item in &task.done_when {
                println!("Done when: {item}");
            }
            if let Some(issue) = task.issue {
                println!("From issue {issue}");
            }
            if let Some(branch) = &task.from_branch {
                println!("Starts from your branch {branch}");
            }
            println!("\nHistory:");
            for entry in store.history(id)? {
                println!("  {}  {}", entry.at, entry.text);
            }
            report(store, &task)?;
        }
        TaskCommand::Run { id, note, remember } => {
            // a task that is already queued or running needs no change, only a worker
            if !store.task(id)?.state.is_running() {
                let task = store.task(id)?;
                if matches!(
                    task.state,
                    State::SetupReady
                        | State::PlanReady
                        | State::PrOpen
                        | State::Done
                        | State::Merged
                ) {
                    return report(store, &task);
                }
                let lesson = lesson(store, id, note.as_deref().filter(|_| remember))?;
                commands::start(store, id, note)?;
                keep(store, lesson)?;
            }
            follow(store, data, id)?;
        }
        TaskCommand::Approve { id } => {
            if store.task(id)?.state == State::SetupReady {
                // as suggested; the app is where the suggestion is changed
                newtask::confirm(store, id, newtask::as_suggested(store, id)?)?;
            } else {
                commands::approve(store, id)?;
            }
            follow(store, data, id)?;
        }
        TaskCommand::SkipTests { id } => {
            commands::skip_tests(store, id)?;
            follow(store, data, id)?;
        }
        TaskCommand::Update { id } => {
            commands::update(store, id)?;
            publish::disarm(store, &Gh, id)?;
            follow(store, data, id)?;
        }
        TaskCommand::Changes {
            id,
            comment,
            tests,
            remember,
        } => {
            let lesson = lesson(store, id, remember.then_some(comment.as_str()))?;
            commands::request_changes(store, id, &comment, tests)?;
            keep(store, lesson)?;
            publish::disarm(store, &Gh, id)?;
            follow(store, data, id)?;
        }
        TaskCommand::Answer { id, text, remember } => {
            let lesson = lesson(store, id, remember.then_some(text.as_str()))?;
            commands::answer(store, id, &text)?;
            keep(store, lesson)?;
            follow(store, data, id)?;
        }
        TaskCommand::Pause { id } => interrupt(store, data, id, Request::Pause)?,
        TaskCommand::Stop { id } => interrupt(store, data, id, Request::Stop)?,
        TaskCommand::TakeOver { id } => {
            println!("{}", takeover::take_over(store, sandbox, &Gh, id)?);
            println!("Go on with it:  git switch {}", store.task(id)?.branch);
        }
        TaskCommand::HandOff { id } => {
            let handoff = handoff::of_task(store, sandbox, &Gh, id)?;
            println!("{}", handoff.text);
            eprintln!("{}", handoff.said);
        }
        TaskCommand::Look { id } => {
            println!("{}", lookover::open(data, store, id)?.display());
        }
        TaskCommand::SendEdits { id, comment } => {
            lookover::send(data, store, id, comment.as_deref().unwrap_or_default())?;
            follow(store, data, id)?;
        }
        TaskCommand::CheckBack { id } => {
            commands::check_back(store, id)?;
            follow(store, data, id)?;
        }
        TaskCommand::Remove { id } => {
            let lock = store::try_lock(data)?;
            let task = store.task(id)?;
            ensure!(
                lock.is_some() || !task.state.is_running(),
                "the worker is on this task: stop it first with bigpace task stop {id}"
            );
            publish::disarm(store, &Gh, id)?;
            sandbox.remove(&task.key())?;
            store.delete_task(id)?;
            println!("Removed task {id}.");
            if let Some(pr) = task.pr.filter(|_| task.state != State::Merged) {
                println!("Its pull request is still on GitHub: {}", pr.url);
            }
        }
    }
    Ok(())
}

/// What to remember of `text`, asked before it is acted on.
fn lesson(store: &Store, id: u64, text: Option<&str>) -> Result<Option<(String, String)>> {
    text.map(|text| actions::lesson(store, id, text))
        .transpose()
}

pub(super) fn keep(store: &Store, lesson: Option<(String, String)>) -> Result<()> {
    if let Some((project, said)) = lesson {
        projects::remember(store, &project, &said)?;
        println!("Remembered for {project}.");
    }
    Ok(())
}

/// What the user needs to know about where a task is now.
fn report(store: &Store, task: &Task) -> Result<()> {
    let id = task.id;
    println!("\nTask {id}: {}", label(store, task)?);
    match &task.state {
        State::SetupReady => {
            let form = newtask::setup_form(store, id)?;
            if let Some(setup) = &task.setup {
                println!("\n{}", setup.reason);
            }
            println!("\nSize: {:?}", form.size);
            let plan = match (form.plan, form.approve_plan) {
                (false, _) => "no plan step",
                (true, true) => "written, and you approve it",
                (true, false) => "written, no approval",
            };
            println!("Plan: {plan}");
            println!("Rounds: up to {}", form.max_rounds);
            let (models, efforts) = (form.models, form.efforts);
            let with = |model: Model, effort: Effort| format!("{} {}", model.name(), effort.name());
            println!(
                "Models and effort: planner {}, tester {}, implementer {} (last round {}), \
                 reviewer {}",
                with(models.planner, efforts.planner),
                with(models.tester, efforts.tester),
                with(models.implementer, efforts.implementer),
                with(models.last_round, efforts.last_round),
                with(models.reviewer, efforts.reviewer)
            );
            for item in &form.done_when {
                println!("Done when: {item}");
            }
            println!("\nStart it:  bigpace task approve {id}");
        }
        State::PlanReady => {
            let plan = task.plan.as_ref().context("there is no plan")?;
            println!("\n{}\n", plan.summary);
            for (number, step) in plan.steps.iter().enumerate() {
                println!("  {}. {step}", number + 1);
            }
            println!("\nType: {:?}", plan.task_type);
            for area in &plan.risky_areas {
                println!("Risky: {area}");
            }
            for question in &plan.questions {
                println!("Question: {question}");
            }
            println!("\nContinue:  bigpace task approve {id}");
            println!("Change it: bigpace task changes {id} \"what to change\"");
        }
        State::Done => {
            let project = store.project(&task.project)?;
            if let Some(review) = &task.review {
                println!("\n{}", review.summary);
                for (item, verdict) in task.done_when.iter().zip(&review.done_when) {
                    println!("  done: {item}\n        {}", verdict.evidence);
                }
                for finding in &review.findings {
                    println!("  minor: {} {}", finding.file, finding.description);
                }
            }
            for warning in &task.warnings {
                println!("Check this: {warning}");
            }
            println!("\nBranch {} is in {}.", task.branch, project.repo.display());
            println!("Look at it:  git diff {}...{}", project.base, task.branch);
        }
        State::Checking { .. } | State::PrOpen | State::Merged => {
            let pr = task.pr.as_ref().context("there is no pull request")?;
            if let Some(review) = &task.review {
                println!("\n{}", review.summary);
            }
            for warning in &task.warnings {
                println!("Check this: {warning}");
            }
            println!("\n{}", pr.url);
            if task.state != State::Merged {
                if pr.auto_merge {
                    println!("GitHub merges it once its rules are met.");
                } else if task.state == State::PrOpen {
                    println!("It is yours to merge. `bigpace work` notices when you have.");
                } else {
                    println!("It continues while `bigpace work` is running.");
                }
                println!("For changes: bigpace task changes {id} \"what to change\"");
            }
        }
        State::NeedsYou { need, .. } => {
            if let Some(detail) = need.detail() {
                println!("\n{detail}");
            }
            if matches!(need, Need::CiFiles { .. }) {
                let project = store.project(&task.project)?;
                println!("\nThese run on GitHub with the repository's secrets once pushed.");
                println!(
                    "Look, in {}:  git diff origin/{}...{} -- .github",
                    project.repo.display(),
                    task.pr_base(&project),
                    task.branch
                );
                println!("Allow the push:  bigpace task approve {id}");
                println!("Or stop:         bigpace task stop {id}");
            } else if matches!(need, Need::Question { .. }) {
                println!("\nAnswer with: bigpace task answer {id} \"...\"");
            } else {
                println!("\nTry again with: bigpace task run {id} [--note \"...\"]");
                if matches!(need, Need::NoTestsWritten { .. }) {
                    println!("Or go on without them: bigpace task skip-tests {id}");
                }
            }
            if task.state.can_be_taken_over() {
                println!("Or finish it yourself: bigpace task take-over {id}");
            }
        }
        State::Paused { .. } | State::Stopped { .. } => {
            println!("Continue with: bigpace task run {id}");
        }
        State::TakenOver { .. } => {
            println!("\nYours to finish:  git switch {}", task.branch);
        }
        State::Waiting { .. } => {
            println!("It continues while `bigpace work` is running.");
        }
        _ => {}
    }
    Ok(())
}
