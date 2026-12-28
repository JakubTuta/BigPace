//! Notes for the daily, weekly and monthly meeting. Code gathers the facts and says what each
//! one is; a small agent only words them. A note is a Markdown file the person can change.

mod facts;
mod files;
mod schedule;
mod write;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::agent::AgentRunner;
use crate::github::Pull;
use crate::sandbox::Sandbox;

use self::facts::cut;
use self::facts::gather;
use self::facts::start;
use self::files::FOLDER;
use self::files::file;
pub use self::files::folder;
pub use self::files::list;
pub use self::files::read;
pub use self::files::save;
pub use self::schedule::Automatic;
pub use self::schedule::Told;
pub use self::schedule::due;
pub use self::schedule::rescheduled;
pub use self::write::write;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Daily,
    Weekly,
    Monthly,
}

/// What a fact is about. Where one line covers several, the last of them in this order counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Section {
    Done,
    Left,
    Held,
}

struct Fact {
    section: Section,
    project: String,
    /// "task 12", "PR #41".
    named: Vec<String>,
    /// A title or a commit's subject: written by anyone.
    what: String,
    /// Where it stands, in the app's words.
    status: String,
    more: Option<String>,
}

#[derive(Default)]
struct Gathered {
    facts: Vec<Fact>,
    /// What couldn't be read, so that nobody takes the note for complete.
    missing: Vec<String>,
}

/// What writing a note needs from outside.
pub struct Outside<'a> {
    pub sandbox: &'a dyn Sandbox,
    pub agent: &'a dyn AgentRunner,
    /// A repository's pull requests: those open, and those merged since a time.
    pub pulls: &'a dyn Fn(&str, &str) -> Result<Vec<Pull>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Written {
    Wrote(String),
    /// There is a note of this kind for that day, and it was left alone.
    Exists(String),
}

/// A note there is a file of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub kind: Kind,
    /// As `YYYY-MM-DD`.
    pub date: String,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Daily, Kind::Weekly, Kind::Monthly];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Daily => "daily",
            Kind::Weekly => "weekly",
            Kind::Monthly => "monthly",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Kind::Daily => "Daily",
            Kind::Weekly => "Weekly",
            Kind::Monthly => "Monthly",
        }
    }
}

impl Section {
    const ALL: [Section; 3] = [Section::Done, Section::Left, Section::Held];

    fn title(self) -> &'static str {
        match self {
            Section::Done => "Done",
            Section::Left => "Left to do",
            Section::Held => "Held up",
        }
    }
}

#[cfg(test)]
mod tests;
