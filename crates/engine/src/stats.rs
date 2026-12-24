//! What each agent run used, and the totals that help tune prompts, models and rounds.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::agent::{Spent, Usage};
use crate::billing::Billing;
use crate::task::Effort;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
    pub role: String,
    pub model: String,
    /// Not recorded for runs from before it was chosen.
    #[serde(default)]
    pub effort: Option<Effort>,
    /// It gave an answer: not cut off, failed or stopped by the usage limit.
    pub answered: bool,
    pub spent: Option<Spent>,
    pub usage: Option<Usage>,
    /// When it ended (Unix seconds).
    #[serde(default)]
    pub at: u64,
    /// What paid for it.
    #[serde(default)]
    pub billing: Billing,
}

#[derive(Debug, Default, PartialEq)]
pub struct Total {
    pub runs: usize,
    pub unanswered: usize,
    pub seconds: f64,
    pub output_tokens: u64,
    pub cost_usd: f64,
}

impl Total {
    pub fn of<'a>(runs: impl IntoIterator<Item = &'a Run>) -> Self {
        let mut total = Total::default();
        for run in runs {
            total.runs += 1;
            total.unanswered += usize::from(!run.answered);
            if let Some(spent) = run.spent {
                total.seconds += spent.seconds;
                total.output_tokens += spent.output_tokens;
                total.cost_usd += spent.cost_usd;
            }
        }
        total
    }
}

/// How many times the implementer finished a round. `polished`: one of its runs fixed the small
/// findings of a change that had passed, which is no round.
pub fn rounds(runs: &[Run], polished: bool) -> usize {
    let finished = |run: &&Run| run.role == "implementer" && run.answered;
    let count = runs.iter().filter(finished).count();
    match polished && count > 1 {
        true => count - 1,
        false => count,
    }
}

/// Percentage points of the 5-hour window used while these runs, oldest first, were going: in
/// each window, from the first reading to the highest. It includes whatever else used the plan in
/// that time.
pub fn window_points(runs: &[Run]) -> f64 {
    let mut windows = BTreeMap::new();
    for usage in runs.iter().filter_map(|run| run.usage) {
        let (_, highest) = windows
            .entry(usage.resets_at)
            .or_insert((usage.five_hour_start, usage.five_hour));
        *highest = f64::max(*highest, usage.five_hour);
    }
    let used = windows.values().map(|(first, highest)| highest - first);
    used.fold(0.0, |sum, part| sum + part.max(0.0)) * 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(role: &str, answered: bool, window: (u64, f64, f64)) -> Run {
        let (resets_at, five_hour_start, five_hour) = window;
        Run {
            role: role.into(),
            model: "sonnet".into(),
            effort: None,
            answered,
            spent: Some(Spent {
                seconds: 10.0,
                turns: 2,
                input_tokens: 100,
                cached_tokens: 1000,
                output_tokens: 50,
                cost_usd: 0.25,
            }),
            at: 0,
            billing: Default::default(),
            usage: Some(Usage {
                five_hour_start,
                five_hour,
                seven_day: 0.0,
                resets_at,
            }),
        }
    }

    #[test]
    fn runs_add_up_and_each_window_counts_on_its_own() {
        let runs = [
            run("planner", true, (1, 0.90, 0.92)),
            run("implementer", false, (1, 0.92, 0.95)),
            // the window reset in between
            run("implementer", true, (2, 0.01, 0.04)),
        ];
        let total = Total::of(&runs);
        assert_eq!((total.runs, total.unanswered), (3, 1));
        assert_eq!((total.seconds, total.output_tokens), (30.0, 150));
        assert_eq!(total.cost_usd, 0.75);
        assert_eq!(rounds(&runs, false), 1);
        assert_eq!(rounds(&runs, true), 1, "the only one was a round");
        assert_eq!(window_points(&runs).round(), 8.0);
    }
}
