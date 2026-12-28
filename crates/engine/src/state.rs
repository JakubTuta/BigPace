//! The task state machine: a pure function from (state, event) to the next state.
//! It does no I/O, so every rule can be tested instantly and without an agent.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "name", rename_all = "snake_case")]
pub enum State {
    /// Added, and not set up.
    New,
    /// An agent is sizing it and suggesting how to work on it.
    SettingUp,
    /// The suggestion waits for the person to confirm or change it.
    SetupReady,
    /// Confirmed, and not started: queued, scheduled, or waiting to be told.
    Ready,
    Preparing,
    Planning,
    PlanReady,
    WritingTests {
        /// Past the first where a review asked for tests: rounds are shared and stay counted.
        #[serde(default = "first_round")]
        round: u32,
    },
    Implementing {
        round: u32,
    },
    Reviewing {
        round: u32,
    },
    Finishing {
        #[serde(default = "first_round")]
        round: u32,
    },
    /// Merging into an open pull request what its base and its branch have got since.
    Updating,
    /// The branch is kept; there is no pull request.
    Done,
    /// The pull request is open and CI hasn't finished.
    Checking {
        round: u32,
    },
    /// CI is done; the pull request is the person's to merge.
    PrOpen,
    Merged,
    /// Waiting for a person. `resume` is the step that got stuck.
    NeedsYou {
        need: Need,
        resume: Box<State>,
    },
    /// The plan's usage limit was reached. Continues by itself at `until` (Unix seconds).
    Waiting {
        until: u64,
        resume: Box<State>,
    },
    Paused {
        resume: Box<State>,
    },
    Stopped {
        resume: Box<State>,
    },
    /// The person took the unfinished work over: it is on a branch in their repository.
    TakenOver {
        /// The step the agents were at.
        at: Box<State>,
    },
    /// What the person finished after taking the task over is being checked, before review.
    CheckingBack,
}

fn first_round() -> u32 {
    1
}

/// Why a task needs a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Need {
    SetupFailed {
        output: String,
    },
    BaselineFailing {
        output: String,
    },
    /// The person can have them written after all, or go on without.
    NoTestsWritten {
        /// Why, in the tester's words.
        #[serde(default)]
        reason: String,
        /// The tester's view: this change needs none. Unsaid counts as not.
        #[serde(default)]
        expected: bool,
    },
    /// The tester set tests up where there were none: the command is the person's to allow.
    ConfirmTests {
        command: String,
        setup: Option<String>,
    },
    NewTestsPass,
    NewTestsFail,
    TestDisputed {
        file: String,
        reason: String,
    },
    TestsFailing,
    ReviewOpen {
        /// What is open includes tests, which the tester writes.
        #[serde(default)]
        tests: bool,
    },
    Question {
        text: String,
    },
    ResumeFailed,
    Blocked {
        reason: String,
    },
    StepFailed {
        reason: String,
    },
    CiFailing,
    /// The change edits `.github/`, which runs with the repository's secrets once pushed.
    CiFiles {
        files: String,
        commit: String,
    },
    PrClosed,
    /// A change to a pull request came to nothing but edits of test files, which were undone.
    OnlyTests {
        files: String,
    },
    /// The pull request's branch and GitHub have grown apart.
    Outdated {
        why: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    SetUp,
    SetUpDone,
    Confirmed,
    ChangeSetup,
    Started,
    Prepared,
    /// Prepared, for a task that has no plan step.
    PreparedUnplanned {
        write_tests: bool,
    },
    Planned {
        needs_approval: bool,
        write_tests: bool,
    },
    Approved {
        write_tests: bool,
    },
    ChangesRequested {
        /// The tests have to change with it, so the tester goes first.
        tests: bool,
    },
    TestsWritten,
    /// The person chose to go on without new tests.
    TestsSkipped,
    /// The implementer says a test is wrong, and the tester looks at it before anyone is asked.
    Disputed,
    ChecksPassed,
    ChecksFailed,
    ReviewPassed,
    ReviewFailed {
        /// A test is missing or wrong, so the tester goes first.
        tests: bool,
    },
    /// The review passed, and left small things to fix first.
    Polish,
    /// Fixing them didn't work out: what passed the review is what is finished.
    PolishDropped,
    Exported,
    /// The person asked for the pull request to be brought up to date.
    Update,
    /// Pushed, with a pull request open.
    Published,
    /// The person finished a task they took over, and wants it checked and reviewed.
    CheckBack,
    CiPassed,
    Merged,
    Stuck(Need),
    Retried,
    LimitHit {
        until: u64,
    },
    LimitReset,
    Pause,
    Stop,
    TakeOver,
}

impl State {
    /// True while the engine has a step to run on its own.
    pub fn is_running(&self) -> bool {
        !matches!(
            self,
            State::New
                | State::SetupReady
                | State::Ready
                | State::PlanReady
                | State::Done
                | State::Checking { .. }
                | State::PrOpen
                | State::Merged
                | State::NeedsYou { .. }
                | State::Waiting { .. }
                | State::Paused { .. }
                | State::Stopped { .. }
                | State::TakenOver { .. }
        )
    }

    /// The step a task that isn't going was at.
    pub fn stopped_at(&self) -> Option<&State> {
        match self {
            State::NeedsYou { resume, .. }
            | State::Waiting { resume, .. }
            | State::Paused { resume }
            | State::Stopped { resume } => Some(resume),
            _ => None,
        }
    }

    /// Whether there is unfinished work here for the person to take over: the task isn't
    /// going, and it got as far as writing something.
    pub fn can_be_taken_over(&self) -> bool {
        matches!(
            self.stopped_at(),
            Some(
                State::WritingTests { .. }
                    | State::Implementing { .. }
                    | State::Reviewing { .. }
                    | State::Finishing { .. }
                    | State::Updating
                    | State::CheckingBack
                    | State::Checking { .. }
                    | State::PrOpen
            )
        )
    }

    /// True while the task's pull request is being followed on GitHub.
    pub fn is_watched(&self) -> bool {
        matches!(self, State::Checking { .. } | State::PrOpen)
    }

    /// True if the interrupted agent's conversation is continued later rather than started over.
    pub fn keeps_session(&self) -> bool {
        matches!(
            self,
            State::Waiting { .. }
                | State::Paused { .. }
                // a failed run, or one that hit its time limit, is not paid for twice
                | State::NeedsYou {
                    need: Need::Question { .. } | Need::ResumeFailed | Need::StepFailed { .. },
                    ..
                }
        )
    }

    pub fn label(&self, max_rounds: u32) -> String {
        match self {
            State::New => "Not set up".into(),
            State::SettingUp => "Setting up".into(),
            State::SetupReady => "Setup ready for you".into(),
            State::Ready => "Ready".into(),
            State::Preparing => "Preparing".into(),
            State::Planning => "Planning".into(),
            State::PlanReady => "Plan ready for you".into(),
            State::WritingTests { .. } => "Writing tests".into(),
            State::Implementing { round } => {
                format!("Implementing, round {round} of {max_rounds}")
            }
            State::Reviewing { round } => format!("Reviewing, round {round} of {max_rounds}"),
            State::Finishing { .. } => "Finishing".into(),
            State::Updating => "Updating the pull request".into(),
            State::Done => "Branch kept".into(),
            State::Checking { .. } => "Waiting for CI".into(),
            State::PrOpen => "PR ready for you".into(),
            State::Merged => "Merged".into(),
            State::NeedsYou { need, .. } => {
                let why = need.in_a_line(max_rounds);
                match need {
                    Need::TestDisputed { file, .. } => format!("Needs you: {why} ({file})"),
                    _ => format!("Needs you: {why}"),
                }
            }
            State::Waiting { .. } => "Waiting for the usage limit".into(),
            State::Paused { .. } => "Paused by you".into(),
            State::Stopped { .. } => "Stopped by you".into(),
            State::TakenOver { .. } => "Taken over by you".into(),
            State::CheckingBack => "Checking your work".into(),
        }
    }
}

impl Need {
    /// The reason in full, as the panel says it.
    pub fn title(&self, max_rounds: u32) -> String {
        match self {
            Need::SetupFailed { .. } => "Project setup failed".into(),
            Need::BaselineFailing { .. } => "Checks fail before any change".into(),
            Need::NoTestsWritten { .. } => "The tester wrote no tests".into(),
            Need::ConfirmTests { .. } => "Check the test command".into(),
            Need::NewTestsPass => "New tests pass before any change".into(),
            Need::NewTestsFail => "New tests fail although nothing should change".into(),
            Need::TestDisputed { .. } => "Implementer says a test is wrong".into(),
            Need::TestsFailing => format!("Tests still fail after {max_rounds} rounds"),
            Need::ReviewOpen { .. } => "Review changes open, no rounds left".into(),
            Need::Question { .. } => "Agent has a question".into(),
            Need::ResumeFailed => "Didn't resume after the limit".into(),
            Need::Blocked { .. } => "Blocked".into(),
            Need::StepFailed { .. } => "A step failed".into(),
            Need::CiFailing => "CI still fails".into(),
            Need::CiFiles { .. } => "The change edits CI files".into(),
            Need::PrClosed => "Pull request closed without merging".into(),
            Need::OnlyTests { .. } => "Only tests would have changed".into(),
            Need::Outdated { .. } => "The pull request needs updating".into(),
        }
    }

    /// The same, to follow other words: "needs you: a step failed".
    pub fn in_a_line(&self, max_rounds: u32) -> String {
        let title = self.title(max_rounds);
        let mut letters = title.chars();
        match (letters.next(), letters.next()) {
            // "CI still fails" keeps its capitals
            (Some(first), Some(second)) if !second.is_uppercase() => {
                format!("{}{}", first.to_lowercase(), &title[first.len_utf8()..])
            }
            _ => title,
        }
    }

    /// In a few words, for a line of the list.
    pub fn short(&self) -> &'static str {
        match self {
            Need::SetupFailed { .. } => "Setup failed",
            Need::BaselineFailing { .. } => "Checks already fail",
            Need::NoTestsWritten { .. } => "No tests written",
            Need::ConfirmTests { .. } => "Confirm test command",
            Need::NewTestsPass => "New tests already pass",
            Need::NewTestsFail => "New tests fail",
            Need::TestDisputed { .. } => "Test disputed",
            Need::TestsFailing => "Tests still fail",
            Need::ReviewOpen { .. } => "Review still open",
            Need::Question { .. } => "Has a question",
            Need::ResumeFailed => "Didn't resume",
            Need::Blocked { .. } => "Blocked",
            Need::StepFailed { .. } => "A step failed",
            Need::CiFailing => "CI still fails",
            Need::CiFiles { .. } => "CI files changed",
            Need::PrClosed => "Pull request closed",
            Need::OnlyTests { .. } => "Only tests to change",
            Need::Outdated { .. } => "Needs updating",
        }
    }

    /// The longer text behind the label, if there is one.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Need::SetupFailed { output } | Need::BaselineFailing { output } => Some(output),
            Need::Question { text } => Some(text),
            Need::ConfirmTests { command, .. } => Some(command),
            Need::NoTestsWritten { reason, .. } => Some(reason.as_str()).filter(|r| !r.is_empty()),
            Need::CiFiles { files, .. } | Need::OnlyTests { files } => Some(files),
            Need::TestDisputed { reason, .. }
            | Need::Blocked { reason }
            | Need::StepFailed { reason } => Some(reason),
            Need::Outdated { why } => Some(why),
            _ => None,
        }
    }
}

/// Where a stuck task goes when it is tried again.
fn retried(need: &Need, resume: &State) -> State {
    match need {
        Need::SetupFailed { .. } | Need::BaselineFailing { .. } => State::Preparing,
        // a new set of rounds
        Need::ReviewOpen { tests: true } | Need::TestDisputed { .. } => {
            State::WritingTests { round: 1 }
        }
        Need::TestsFailing | Need::ReviewOpen { .. } | Need::CiFailing | Need::OnlyTests { .. } => {
            State::Implementing { round: 1 }
        }
        Need::PrClosed => State::Finishing { round: 1 },
        _ => resume.clone(),
    }
}

/// Test fixes and review fixes share the same rounds.
pub fn transition(state: &State, event: Event, max_rounds: u32) -> Result<State> {
    use State::*;

    let next_round = |round: u32, need: Need| {
        if round < max_rounds {
            Implementing { round: round + 1 }
        } else {
            NeedsYou {
                need,
                resume: Box::new(state.clone()),
            }
        }
    };
    let after_plan = |write_tests: bool| {
        if write_tests {
            WritingTests { round: 1 }
        } else {
            Implementing { round: 1 }
        }
    };

    Ok(match (state, event) {
        (New | SetupReady, Event::SetUp) => SettingUp,
        (SettingUp, Event::SetUpDone) => SetupReady,
        (SetupReady, Event::Confirmed) => Ready,
        (Ready, Event::ChangeSetup) => SetupReady,
        (Ready, Event::Started) => Preparing,
        (Preparing, Event::PreparedUnplanned { write_tests }) => after_plan(write_tests),
        (Preparing, Event::Prepared) => Planning,
        (
            Planning,
            Event::Planned {
                needs_approval: true,
                ..
            },
        ) => PlanReady,
        (Planning, Event::Planned { write_tests, .. }) => after_plan(write_tests),
        (PlanReady, Event::Approved { write_tests }) => after_plan(write_tests),
        (PlanReady, Event::ChangesRequested { .. }) => Planning,
        // a kept branch is worked on again, in a new set of rounds
        (Done, Event::ChangesRequested { tests }) => after_plan(tests),
        (WritingTests { round }, Event::TestsWritten | Event::TestsSkipped) => {
            Implementing { round: *round }
        }
        (Implementing { round }, Event::ChecksPassed) => Reviewing { round: *round },
        // only sent while there is a round left
        (Implementing { round }, Event::Disputed) => WritingTests { round: round + 1 },
        (Implementing { round }, Event::ChecksFailed) => next_round(*round, Need::TestsFailing),
        (Reviewing { round }, Event::ReviewPassed) => Finishing { round: *round },
        (Reviewing { round }, Event::ReviewFailed { tests }) => {
            match next_round(*round, Need::ReviewOpen { tests }) {
                Implementing { round } if tests => WritingTests { round },
                next => next,
            }
        }
        // no round of its own: the change has passed already
        (Reviewing { round }, Event::Polish) => Implementing { round: *round },
        (Implementing { round } | Reviewing { round }, Event::PolishDropped) => {
            Finishing { round: *round }
        }
        (Finishing { .. }, Event::Exported) => Done,
        (Finishing { round }, Event::Published) => Checking { round: *round },
        (Checking { .. }, Event::CiPassed) => PrOpen,
        (Checking { round }, Event::ChecksFailed) => next_round(*round, Need::CiFailing),
        (
            Checking { .. }
            | PrOpen
            | NeedsYou {
                need: Need::CiFailing | Need::OnlyTests { .. } | Need::Outdated { .. },
                ..
            },
            Event::Update,
        ) => Updating,
        // what it merged is checked, and then reviewed like any other change
        (Updating, Event::ChecksPassed) => Reviewing { round: 1 },
        (Updating, Event::ChecksFailed) => Implementing { round: 1 },
        // there was nothing to merge
        (Updating, Event::Published) => Checking { round: 1 },
        // you may merge the pull request whatever the task is doing about it
        (
            Checking { .. } | PrOpen | NeedsYou { .. } | Stopped { .. } | TakenOver { .. },
            Event::Merged,
        ) => Merged,
        // an open pull request, also one that is stuck on what can be said of it
        (
            Checking { .. }
            | PrOpen
            | NeedsYou {
                need:
                    Need::CiFailing
                    | Need::ReviewOpen { .. }
                    | Need::TestsFailing
                    | Need::OnlyTests { .. },
                ..
            },
            Event::ChangesRequested { tests },
        ) => after_plan(tests),
        (state, Event::Stuck(need)) if state.is_running() || state.is_watched() => NeedsYou {
            need,
            resume: Box::new(state.clone()),
        },
        (state, Event::LimitHit { until }) if state.is_running() => Waiting {
            until,
            resume: Box::new(state.clone()),
        },
        (Waiting { resume, .. }, Event::LimitReset) => (**resume).clone(),
        (state, Event::Pause) if state.is_running() => Paused {
            resume: Box::new(state.clone()),
        },
        (Waiting { resume, .. }, Event::Pause) => Paused {
            resume: resume.clone(),
        },
        (Paused { resume } | Waiting { resume, .. }, Event::Stop) => Stopped {
            resume: resume.clone(),
        },
        (NeedsYou { need, resume }, Event::Stop) => Stopped {
            resume: Box::new(retried(need, resume)),
        },
        (state, Event::Stop)
            if !matches!(state, Done | Merged | Stopped { .. } | TakenOver { .. }) =>
        {
            Stopped {
                resume: Box::new(state.clone()),
            }
        }
        (TakenOver { .. }, Event::CheckBack) => CheckingBack,
        // what they wrote is checked, and then reviewed like any other change
        (CheckingBack, Event::ChecksPassed) => Reviewing { round: 1 },
        (CheckingBack, Event::ChecksFailed) => Implementing { round: 1 },
        (state, Event::TakeOver) if state.can_be_taken_over() => TakenOver {
            at: Box::new(state.stopped_at().unwrap_or(state).clone()),
        },
        (NeedsYou { need, resume }, Event::Retried) => retried(need, resume),
        (Paused { resume } | Stopped { resume } | Waiting { resume, .. }, Event::Retried) => {
            (**resume).clone()
        }
        (state, event) => bail!(
            "{event:?} is not possible while {}",
            state.label(max_rounds)
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(state: State, event: Event) -> State {
        transition(&state, event, 3).unwrap()
    }

    fn stuck(need: Need, resume: State) -> State {
        State::NeedsYou {
            need,
            resume: Box::new(resume),
        }
    }

    #[test]
    fn a_plan_that_needs_approval_waits() {
        let planned = Event::Planned {
            needs_approval: true,
            write_tests: true,
        };
        assert_eq!(step(State::Planning, planned), State::PlanReady);
        assert!(!State::PlanReady.is_running());
    }

    #[test]
    fn tests_are_written_first_unless_the_task_type_skips_them() {
        for (write_tests, next) in [
            (true, State::WritingTests { round: 1 }),
            (false, State::Implementing { round: 1 }),
        ] {
            let planned = Event::Planned {
                needs_approval: false,
                write_tests,
            };
            assert_eq!(step(State::Planning, planned), next);
            assert_eq!(
                step(State::PlanReady, Event::Approved { write_tests }),
                next
            );
        }
    }

    #[test]
    fn the_happy_path_ends_done() {
        let mut state = State::New;
        for event in [
            Event::SetUp,
            Event::SetUpDone,
            Event::Confirmed,
            Event::Started,
            Event::Prepared,
            Event::Planned {
                needs_approval: false,
                write_tests: true,
            },
            Event::TestsWritten,
            Event::ChecksPassed,
            Event::ReviewPassed,
            Event::Exported,
        ] {
            state = step(state, event);
        }
        assert_eq!(state, State::Done);
    }

    #[test]
    fn check_failures_and_review_failures_share_the_rounds() {
        let second = step(State::Implementing { round: 1 }, Event::ChecksFailed);
        assert_eq!(second, State::Implementing { round: 2 });
        let failed = Event::ReviewFailed { tests: false };
        let third = step(State::Reviewing { round: 2 }, failed.clone());
        assert_eq!(third, State::Implementing { round: 3 });
        assert_eq!(
            step(third.clone(), Event::ChecksFailed),
            stuck(Need::TestsFailing, third)
        );
        let reviewing = State::Reviewing { round: 3 };
        assert_eq!(
            step(reviewing.clone(), failed),
            stuck(Need::ReviewOpen { tests: false }, reviewing)
        );
    }

    #[test]
    fn a_review_that_asks_for_tests_goes_to_the_tester_and_keeps_the_rounds() {
        let failed = Event::ReviewFailed { tests: true };
        let writing = step(State::Reviewing { round: 1 }, failed.clone());
        assert_eq!(writing, State::WritingTests { round: 2 });
        let implementing = step(writing, Event::TestsWritten);
        assert_eq!(implementing, State::Implementing { round: 2 });
        // out of rounds, a new set starts with the tests
        let reviewing = State::Reviewing { round: 3 };
        let out = step(reviewing.clone(), failed);
        assert_eq!(out, stuck(Need::ReviewOpen { tests: true }, reviewing));
        assert_eq!(step(out, Event::Retried), State::WritingTests { round: 1 });
        // a task saved before rounds were kept there
        let old: State = serde_json::from_str(r#"{"name":"writing_tests"}"#).unwrap();
        assert_eq!(old, State::WritingTests { round: 1 });
    }

    #[test]
    fn fixing_small_findings_uses_no_round_and_can_be_given_up() {
        let last = State::Reviewing { round: 3 };
        let polishing = step(last.clone(), Event::Polish);
        assert_eq!(polishing, State::Implementing { round: 3 });
        for state in [polishing, last] {
            assert_eq!(
                step(state, Event::PolishDropped),
                State::Finishing { round: 3 }
            );
        }
    }

    #[test]
    fn a_stuck_step_is_retried_where_it_stopped() {
        let need = Need::StepFailed {
            reason: String::new(),
        };
        let waiting = step(State::Reviewing { round: 2 }, Event::Stuck(need));
        assert_eq!(step(waiting, Event::Retried), State::Reviewing { round: 2 });
    }

    #[test]
    fn some_retries_go_further_back() {
        let out_of_rounds = stuck(Need::TestsFailing, State::Implementing { round: 3 });
        assert_eq!(
            step(out_of_rounds, Event::Retried),
            State::Implementing { round: 1 }
        );
        let baseline = stuck(
            Need::BaselineFailing {
                output: String::new(),
            },
            State::Preparing,
        );
        assert_eq!(step(baseline, Event::Retried), State::Preparing);
        let disputed = stuck(
            Need::TestDisputed {
                file: "a".into(),
                reason: "b".into(),
            },
            State::Implementing { round: 1 },
        );
        assert_eq!(
            step(disputed, Event::Retried),
            State::WritingTests { round: 1 }
        );
    }

    #[test]
    fn a_usage_limit_waits_and_then_continues() {
        let waiting = step(State::Reviewing { round: 2 }, Event::LimitHit { until: 9 });
        assert!(!waiting.is_running() && waiting.keeps_session());
        assert_eq!(
            step(waiting.clone(), Event::LimitReset),
            State::Reviewing { round: 2 }
        );
        assert_eq!(step(waiting, Event::Retried), State::Reviewing { round: 2 });
    }

    #[test]
    fn pause_and_stop_remember_the_step() {
        let implementing = State::Implementing { round: 2 };
        let paused = step(implementing.clone(), Event::Pause);
        assert!(paused.keeps_session());
        assert_eq!(step(paused.clone(), Event::Retried), implementing);
        let stopped = step(paused, Event::Stop);
        assert!(!stopped.keeps_session());
        assert_eq!(step(stopped, Event::Retried), implementing);
        assert_eq!(
            step(step(State::PlanReady, Event::Stop), Event::Retried),
            State::PlanReady
        );
        // a task stopped while stuck goes on where a retry would have
        let out_of_rounds = stuck(Need::TestsFailing, State::Implementing { round: 3 });
        assert_eq!(
            step(step(out_of_rounds, Event::Stop), Event::Retried),
            State::Implementing { round: 1 }
        );
        assert!(transition(&State::Done, Event::Stop, 3).is_err());
        assert!(transition(&State::PlanReady, Event::Pause, 3).is_err());
    }

    #[test]
    fn a_pull_request_waits_for_ci_and_shares_the_rounds() {
        let finishing = step(State::Reviewing { round: 2 }, Event::ReviewPassed);
        let checking = step(finishing, Event::Published);
        assert_eq!(checking, State::Checking { round: 2 });
        assert!(!checking.is_running() && checking.is_watched());
        assert_eq!(
            step(checking.clone(), Event::ChecksFailed),
            State::Implementing { round: 3 }
        );
        let last = State::Checking { round: 3 };
        let out = step(last.clone(), Event::ChecksFailed);
        assert_eq!(out, stuck(Need::CiFailing, last));
        assert_eq!(step(out, Event::Retried), State::Implementing { round: 1 });
        let open = step(checking, Event::CiPassed);
        assert_eq!(step(open.clone(), Event::Merged), State::Merged);
        let asked = |tests| Event::ChangesRequested { tests };
        assert_eq!(
            step(open.clone(), asked(false)),
            State::Implementing { round: 1 }
        );
        assert_eq!(
            step(open.clone(), asked(true)),
            State::WritingTests { round: 1 }
        );
        let stopped = step(open.clone(), Event::Stop);
        assert_eq!(step(stopped, Event::Retried), open);
        assert!(transition(&State::Merged, Event::Stop, 3).is_err());
    }

    #[test]
    fn an_update_is_checked_and_reviewed_like_any_change() {
        let updating = step(State::PrOpen, Event::Update);
        assert_eq!(updating, State::Updating);
        assert!(updating.is_running());
        assert_eq!(
            step(updating.clone(), Event::ChecksPassed),
            State::Reviewing { round: 1 }
        );
        assert_eq!(
            step(updating.clone(), Event::ChecksFailed),
            State::Implementing { round: 1 }
        );
        assert_eq!(
            step(updating, Event::Published),
            State::Checking { round: 1 }
        );
        assert!(transition(&State::Done, Event::Update, 3).is_err());
    }

    #[test]
    fn nothing_starts_before_it_is_set_up_and_confirmed() {
        assert!(transition(&State::New, Event::Started, 3).is_err());
        assert!(transition(&State::SetupReady, Event::Started, 3).is_err());
        let again = step(State::Ready, Event::ChangeSetup);
        assert_eq!(step(again, Event::SetUp), State::SettingUp);
        assert!(!State::SetupReady.is_running() && !State::Ready.is_running());
    }

    #[test]
    fn a_task_without_a_plan_step_goes_straight_on() {
        for (write_tests, next) in [
            (true, State::WritingTests { round: 1 }),
            (false, State::Implementing { round: 1 }),
        ] {
            let event = Event::PreparedUnplanned { write_tests };
            assert_eq!(step(State::Preparing, event), next);
        }
    }

    #[test]
    fn unfinished_work_can_be_taken_over_and_the_task_ends() {
        let implementing = State::Implementing { round: 3 };
        let held = [
            stuck(Need::TestsFailing, implementing.clone()),
            State::Paused {
                resume: Box::new(implementing.clone()),
            },
            State::Stopped {
                resume: Box::new(implementing.clone()),
            },
            State::Waiting {
                until: 9,
                resume: Box::new(implementing.clone()),
            },
        ];
        for state in held {
            let taken = step(state, Event::TakeOver);
            assert_eq!(
                taken,
                State::TakenOver {
                    at: Box::new(implementing.clone())
                }
            );
            assert!(!taken.is_running() && !taken.can_be_taken_over());
            for event in [Event::Retried, Event::Stop, Event::Pause] {
                assert!(transition(&taken, event, 3).is_err());
            }
            // the person may finish it and merge its pull request
            assert_eq!(step(taken, Event::Merged), State::Merged);
        }
        // nothing is written while planning, and a task that is going isn't to be taken
        let planning = State::Stopped {
            resume: Box::new(State::Planning),
        };
        for state in [planning, implementing, State::PlanReady, State::Done] {
            assert!(transition(&state, Event::TakeOver, 3).is_err());
        }
    }

    #[test]
    fn events_out_of_order_are_refused() {
        assert!(transition(&State::New, Event::ChecksPassed, 3).is_err());
        assert!(transition(&State::Done, Event::Retried, 3).is_err());
        assert!(transition(&State::PlanReady, Event::Stuck(Need::TestsFailing), 3).is_err());
    }
}
