//! What has happened to a task, and what its agent is doing now.

use std::path::Path;

use anyhow::Result;
use serde::Serialize;

use crate::activity;
use crate::state::State;
use crate::store::Entry;

/// Things the agent did last, shown while it works.
const ACTIVITY_SHOWN: usize = 3;

#[derive(Debug, Serialize)]
pub struct Moment {
    pub when: String,
    pub text: String,
    pub tone: Tone,
}

/// What kind of thing happened, so that the timeline can be read at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// It waited for the person.
    Needs,
    /// Something failed.
    Failed,
    /// Something to look at.
    Caution,
    /// Something passed or finished.
    Passed,
    /// An agent or a step at work.
    Working,
    Waiting,
    /// The person did or said something.
    You,
    Plain,
}

/// The tone of a line of the history, going by the words the engine writes.
pub(super) fn tone(text: &str) -> Tone {
    let starts = |words: &[&str]| words.iter().any(|word| text.starts_with(word));
    // a round's result: "Round 2: tests failed"
    if text.starts_with("Round ") {
        return match text {
            _ if text.ends_with("passed") || text.ends_with("passed review") => Tone::Passed,
            _ => Tone::Failed,
        };
    }
    if starts(&["Needs you:", "Plan ready", "PR ready", "Setup ready"]) {
        Tone::Needs
    } else if starts(&["CI failed", "could not"]) {
        Tone::Failed
    } else if text == "on GitHub: Approved" {
        Tone::Passed
    } else if starts(&[
        "on GitHub:",
        "undid ",
        "no CI ran",
        "not merging",
        "the pull request was changed",
    ]) {
        Tone::Caution
    } else if starts(&["Branch kept", "Merged", "opened "]) {
        Tone::Passed
    } else if starts(&[
        "Waiting for the usage limit",
        "Paused",
        "queued in",
        "scheduled for",
    ]) {
        Tone::Waiting
    } else if starts(&["you ", "Stopped by you"]) {
        Tone::You
    } else if starts(&[
        "Setting up",
        "Preparing",
        "Planning",
        "Writing tests",
        "Implementing",
        "Reviewing",
        "Finishing",
        "Waiting for CI",
        "getting ",
    ]) || text.contains(" started (")
        || text.contains(" continued (")
    {
        Tone::Working
    } else {
        Tone::Plain
    }
}

pub(crate) fn ago(seconds: u64) -> String {
    let minutes = seconds / 60;
    match minutes {
        0 => "Just now".into(),
        1..60 => format!("{minutes} min ago"),
        60..1440 => match minutes % 60 {
            0 => format!("{} h ago", minutes / 60),
            rest => format!("{} h {rest} min ago", minutes / 60),
        },
        1440..2880 => "1 day ago".into(),
        _ => format!("{} days ago", minutes / 1440),
    }
}

pub(crate) fn timeline(history: &[Entry], working: bool, now: u64) -> Vec<Moment> {
    history
        .iter()
        .rev()
        // the header shows usage
        .filter(|entry| !entry.text.starts_with("usage: "))
        .enumerate()
        .map(|(index, entry)| {
            let mut letters = entry.text.chars();
            let text = match letters.next() {
                Some(first) => first.to_uppercase().chain(letters).collect(),
                None => String::new(),
            };
            Moment {
                tone: tone(&entry.text),
                when: match index {
                    0 if working => "Now".into(),
                    _ => ago(now.saturating_sub(entry.unix)),
                },
                text,
            }
        })
        .collect()
}

/// The agent that works in this state.
pub(super) fn role_of(state: &State) -> Option<&'static str> {
    match state {
        State::SettingUp => Some("setup"),
        State::Planning => Some("planner"),
        State::WritingTests { .. } => Some("tester"),
        State::Implementing { .. } => Some("implementer"),
        State::Reviewing { .. } => Some("reviewer"),
        _ => None,
    }
}

/// What the latest run of this role did last, from its log.
pub(super) fn working_lines(folder: &Path, role: &str, task: &str) -> Vec<String> {
    let ending = format!("-{role}.jsonl");
    let latest = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|file| file.file_name().to_string_lossy().ends_with(&ending))
        .filter_map(|file| Some((file.metadata().ok()?.modified().ok()?, file.path())))
        .max();
    let Some((_, path)) = latest else {
        return Vec::new();
    };
    let mut done = activity::lines(&path, task);
    done.split_off(done.len().saturating_sub(ACTIVITY_SHOWN))
}
