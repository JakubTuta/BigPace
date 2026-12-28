//! What agent runs are paid with: the claude.ai plan, or pre-paid API credits. The person
//! chooses in Settings, and code decides for each run by that choice.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::agent::{AgentEnd, AgentReport, AgentRequest, AgentRunner};
use crate::stats::Run;
use crate::store::Store;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Billing {
    #[default]
    Plan,
    /// Pre-paid API credits, through a key from the Claude Console.
    Credits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pay {
    With(Billing),
    /// The plan is at its limit until then, and nothing else may pay.
    Wait(u64),
}

/// What a run started at `now` is paid with.
pub fn pay(store: &Store, now: u64) -> Result<Pay> {
    let settings = store.settings()?;
    if settings.billing == Billing::Credits {
        return Ok(Pay::With(Billing::Credits));
    }
    let until = store.limit_until()?;
    Ok(if until <= now {
        Pay::With(Billing::Plan)
    } else if settings.switch_at_limit && store.credits_refused_until()? <= now {
        Pay::With(Billing::Credits)
    } else {
        Pay::Wait(until)
    })
}

pub enum Ran {
    Done {
        billing: Billing,
        report: AgentReport,
    },
    /// Nothing can run it before then. `why` says what is wrong with the credits, if it is that.
    Wait { until: u64, why: Option<String> },
}

/// Runs an agent on whatever pays for it at `now`, and records every attempt under `task`. A run
/// that the plan's limit stops goes on with credits, if the person asked for that.
///
/// `request` is asked for each attempt, so that the second can continue the first one's
/// conversation. `started` gets each session's id.
pub fn run<'a>(
    store: &Store,
    agent: &dyn AgentRunner,
    task: u64,
    now: u64,
    request: &mut dyn FnMut(Billing) -> Result<AgentRequest<'a>>,
    started: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<Ran> {
    loop {
        let billing = match pay(store, now)? {
            Pay::With(billing) => billing,
            Pay::Wait(until) => return Ok(Ran::Wait { until, why: None }),
        };
        let request = request(billing)?;
        let mut saved = Ok(());
        let report = agent.run(&request, &mut |session| saved = started(session))?;
        saved?;
        // a run takes minutes: what it says about the limit is as old as its end
        let ended = crate::worker::now().max(now);
        store.save_run(
            task,
            &Run {
                role: request.role.name().into(),
                model: request.model.into(),
                effort: Some(request.effort),
                answered: matches!(report.end, AgentEnd::Ok(_)),
                spent: report.spent,
                usage: report.usage,
                at: ended,
                billing,
            },
        )?;
        // whether it is the plan the person chose, and this run left it by itself
        let switched = billing == Billing::Credits && store.settings()?.billing == Billing::Plan;
        match report.end {
            AgentEnd::UsageLimit { resets_at } => {
                // a minute's margin, and never a busy loop on a reset time that has passed
                store.set_limit_until((resets_at + 60).max(ended + 300))?;
                if billing == Billing::Plan && pay(store, ended)? == Pay::With(Billing::Credits) {
                    continue;
                }
            }
            // the plan will be back: waiting for it beats asking the person for help
            AgentEnd::Unpaid(why) if switched => {
                let until = store.limit_until()?;
                store.set_credits_refused_until(until)?;
                return Ok(Ran::Wait {
                    until,
                    why: Some(why),
                });
            }
            _ => {}
        }
        return Ok(Ran::Done { billing, report });
    }
}

/// For a run somebody is waiting on: says when to try again if nothing can pay for it now.
pub fn pay_now(store: &Store, now: u64) -> Result<()> {
    if let Pay::Wait(until) = pay(store, now)? {
        bail!(
            "the usage limit is reached: try again after {}",
            store.clock(until)?
        );
    }
    Ok(())
}

impl Ran {
    /// The report of a run somebody is waiting on, or when to try again.
    pub fn or_try_later(self, store: &Store) -> Result<AgentReport> {
        match self {
            Ran::Done { report, .. } => Ok(report),
            Ran::Wait { until, why } => bail!(
                "{}: try again after {}",
                why.as_deref().unwrap_or("the usage limit is reached"),
                store.clock(until)?
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::Spent;
    use crate::models::Role;
    use crate::settings::Settings;
    use crate::task::Effort;

    fn run_at(at: u64, billing: Billing, cost_usd: f64) -> Run {
        Run {
            role: "planner".into(),
            model: "sonnet".into(),
            effort: None,
            answered: true,
            spent: Some(Spent {
                seconds: 1.0,
                turns: 1,
                input_tokens: 1,
                cached_tokens: 0,
                output_tokens: 1,
                cost_usd,
            }),
            usage: None,
            at,
            billing,
        }
    }

    #[test]
    fn only_credit_runs_count_as_spent_today_and_this_month() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        // midday, so that no time zone moves it to another month
        let now = 1_797_508_800; // 15 December 2026, 12:00 UTC
        let day = 24 * 3600;
        for (at, billing, cost) in [
            (now, Billing::Credits, 0.5),
            (now, Billing::Plan, 100.0),
            (now - 5 * day, Billing::Credits, 2.0),
            (now - 40 * day, Billing::Credits, 4.0),
        ] {
            store.save_run(1, &run_at(at, billing, cost)).unwrap();
        }
        let spent = store.spent(now).unwrap();
        assert_eq!((spent.today, spent.month), (0.5, 2.5));
    }

    #[test]
    fn a_run_counts_from_when_it_ends() {
        struct Limited;
        impl AgentRunner for Limited {
            fn run(&self, _: &AgentRequest, _: &mut dyn FnMut(&str)) -> Result<AgentReport> {
                Ok(AgentReport {
                    end: AgentEnd::UsageLimit { resets_at: 0 },
                    usage: None,
                    spent: None,
                    looked_up: Vec::new(),
                    unreached: Vec::new(),
                })
            }
        }
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        // one that has taken an hour
        let started = crate::worker::now() - 3600;
        let mut request = |billing| {
            Ok(AgentRequest {
                task: "t-1".into(),
                role: Role::Planner,
                model: "sonnet",
                effort: Effort::Medium,
                prompt: String::new(),
                instructions: String::new(),
                schema: serde_json::Value::Null,
                log: folder.path().join("log"),
                resume: None,
                billing,
                reach: Default::default(),
                install: None,
            })
        };
        run(&store, &Limited, 1, started, &mut request, &mut |_| Ok(())).unwrap();
        assert!(store.runs(1).unwrap()[0].at >= started + 3600);
        assert!(store.limit_until().unwrap() >= started + 3600 + 300);
    }

    #[test]
    fn what_pays_follows_the_choice_and_the_limit() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        let choose = |billing, switch_at_limit| {
            let settings = Settings {
                billing,
                switch_at_limit,
                ..Settings::default()
            };
            store.save_settings(&settings).unwrap();
        };
        let paid = |now| pay(&store, now).unwrap();
        store.set_limit_until(100).unwrap();

        // the default never spends money
        assert_eq!(paid(50), Pay::Wait(100));
        assert_eq!(paid(100), Pay::With(Billing::Plan));
        choose(Billing::Plan, true);
        assert_eq!(paid(50), Pay::With(Billing::Credits));
        assert_eq!(paid(100), Pay::With(Billing::Plan));
        // credits could not pay: back to waiting
        store.set_credits_refused_until(100).unwrap();
        assert_eq!(paid(50), Pay::Wait(100));
        choose(Billing::Credits, false);
        assert_eq!(paid(50), Pay::With(Billing::Credits));
    }
}
