//! The task state machine: a pure function from (state, event) to the next state.
//! It does no I/O, so every rule can be tested instantly and without an agent.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "name", rename_all = "snake_case")]
pub enum State {
    New,
    Preparing,
    Planning,
    PlanReady,
    WritingTests,
    Implementing {
        round: u32,
    },
    Reviewing {
        round: u32,
    },
    Finishing,
    Done,
    /// Waiting for a person. `resume` is the step that got stuck.
    NeedsYou {
        need: Need,
        resume: Box<State>,
    },
}

/// Why a task needs a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Need {
    SetupFailed { output: String },
    BaselineFailing { output: String },
    NoTestsWritten,
    NewTestsPass,
    TestDisputed { file: String, reason: String },
    TestsFailing,
    ReviewOpen,
    UsageLimit { resets_at: u64 },
    Blocked { reason: String },
    StepFailed { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Started,
    Prepared,
    Planned {
        needs_approval: bool,
        write_tests: bool,
    },
    Approved {
        write_tests: bool,
    },
    ChangesRequested,
    TestsWritten,
    ChecksPassed,
    ChecksFailed,
    ReviewPassed,
    ReviewFailed,
    Exported,
    Stuck(Need),
    Retried,
}

impl State {
    /// True while the engine has a step to run on its own.
    pub fn is_running(&self) -> bool {
        !matches!(
            self,
            State::New | State::PlanReady | State::Done | State::NeedsYou { .. }
        )
    }

    pub fn label(&self, max_rounds: u32) -> String {
        match self {
            State::New => "New".into(),
            State::Preparing => "Preparing".into(),
            State::Planning => "Planning".into(),
            State::PlanReady => "Plan ready for you".into(),
            State::WritingTests => "Writing tests".into(),
            State::Implementing { round } => {
                format!("Implementing, round {round} of {max_rounds}")
            }
            State::Reviewing { round } => format!("Reviewing, round {round} of {max_rounds}"),
            State::Finishing => "Finishing".into(),
            State::Done => "Branch kept".into(),
            State::NeedsYou { need, .. } => format!("Needs you: {}", need.label()),
        }
    }
}

impl Need {
    pub fn label(&self) -> String {
        match self {
            Need::SetupFailed { .. } => "project setup failed".into(),
            Need::BaselineFailing { .. } => "checks fail before any change".into(),
            Need::NoTestsWritten => "the tester wrote no tests".into(),
            Need::NewTestsPass => "the new tests pass before any change".into(),
            Need::TestDisputed { file, .. } => format!("a test is disputed ({file})"),
            Need::TestsFailing => "checks still fail, no rounds left".into(),
            Need::ReviewOpen => "review changes open, no rounds left".into(),
            Need::UsageLimit { .. } => "usage limit reached".into(),
            Need::Blocked { .. } => "blocked".into(),
            Need::StepFailed { .. } => "a step failed".into(),
        }
    }

    /// The longer text behind the label, if there is one.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Need::SetupFailed { output } | Need::BaselineFailing { output } => Some(output),
            Need::TestDisputed { reason, .. }
            | Need::Blocked { reason }
            | Need::StepFailed { reason } => Some(reason),
            _ => None,
        }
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
            WritingTests
        } else {
            Implementing { round: 1 }
        }
    };

    Ok(match (state, event) {
        (New, Event::Started) => Preparing,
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
        (PlanReady, Event::ChangesRequested) => Planning,
        (WritingTests, Event::TestsWritten) => Implementing { round: 1 },
        (Implementing { round }, Event::ChecksPassed) => Reviewing { round: *round },
        (Implementing { round }, Event::ChecksFailed) => next_round(*round, Need::TestsFailing),
        (Reviewing { .. }, Event::ReviewPassed) => Finishing,
        (Reviewing { round }, Event::ReviewFailed) => next_round(*round, Need::ReviewOpen),
        (Finishing, Event::Exported) => Done,
        (state, Event::Stuck(need)) if state.is_running() => NeedsYou {
            need,
            resume: Box::new(state.clone()),
        },
        (NeedsYou { need, resume }, Event::Retried) => match need {
            Need::SetupFailed { .. } | Need::BaselineFailing { .. } => Preparing,
            // a new set of rounds
            Need::TestsFailing | Need::ReviewOpen => Implementing { round: 1 },
            Need::TestDisputed { .. } => WritingTests,
            _ => (**resume).clone(),
        },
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
            (true, State::WritingTests),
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
        let third = step(State::Reviewing { round: 2 }, Event::ReviewFailed);
        assert_eq!(third, State::Implementing { round: 3 });
        assert_eq!(
            step(third.clone(), Event::ChecksFailed),
            stuck(Need::TestsFailing, third)
        );
        let reviewing = State::Reviewing { round: 3 };
        assert_eq!(
            step(reviewing.clone(), Event::ReviewFailed),
            stuck(Need::ReviewOpen, reviewing)
        );
    }

    #[test]
    fn a_stuck_step_is_retried_where_it_stopped() {
        let need = Need::UsageLimit { resets_at: 1 };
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
        assert_eq!(step(disputed, Event::Retried), State::WritingTests);
    }

    #[test]
    fn events_out_of_order_are_refused() {
        assert!(transition(&State::New, Event::ChecksPassed, 3).is_err());
        assert!(transition(&State::Done, Event::Retried, 3).is_err());
        assert!(transition(&State::PlanReady, Event::Stuck(Need::TestsFailing), 3).is_err());
    }
}
