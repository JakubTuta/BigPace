//! The app's own settings, and what a new task gets when nobody chose for it: the project's
//! choice, or else the app's.

use std::path::PathBuf;

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::billing::Billing;
use crate::lookup;
use crate::newtask;
use crate::notes::Kind;
use crate::store::clock_time;
use crate::task::{Finish, Project};

pub const MOST_ROUNDS: u32 = 5;
/// Tasks share one plan's limits, so more than a few at once only fills the window sooner.
pub const MOST_PARALLEL: usize = 4;
/// An area is a few words for the planner, not a document.
const LONGEST_AREA: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub plan_first: bool,
    pub finish: Finish,
    pub max_rounds: u32,
    /// Tasks worked on at once, while that is limited.
    pub parallel: usize,
    pub limit_parallel: bool,
    /// A queue stands still after a task in it was stopped.
    pub pause_queue: bool,
    /// A plan that touches one of these waits for approval.
    pub risky_areas: Vec<String>,
    /// The sites agents may read pages from, where a project lets them look things up.
    pub doc_sites: Vec<String>,
    /// The person says usage credits are off in claude.ai. Nothing here can check it.
    pub credits_off: bool,
    /// What agents are paid with.
    pub billing: Billing,
    /// While the plan is at its limit, go on with API credits instead of waiting.
    pub switch_at_limit: bool,
    pub notes: NoteSettings,
}

/// When a kind of meeting note is written by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct When {
    pub on: bool,
    /// Local time, as HH:MM.
    pub time: String,
    /// The weekday of a weekly note (1 is Monday), the day of the month of a monthly one. A
    /// daily note goes by workdays and ignores it.
    pub day: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NoteSettings {
    /// Notes are written by themselves, at the times below. Off: only when asked for.
    pub automatic: bool,
    /// Where the files go; none for `dev-notes` in Documents.
    pub folder: Option<PathBuf>,
    pub daily: When,
    pub weekly: When,
    pub monthly: When,
}

impl Default for NoteSettings {
    fn default() -> Self {
        let first = || When {
            on: true,
            time: "08:30".into(),
            day: 1,
        };
        NoteSettings {
            automatic: false,
            folder: None,
            daily: first(),
            weekly: first(),
            monthly: first(),
        }
    }
}

impl NoteSettings {
    pub fn when(&self, kind: Kind) -> &When {
        match kind {
            Kind::Daily => &self.daily,
            Kind::Weekly => &self.weekly,
            Kind::Monthly => &self.monthly,
        }
    }

    fn cleaned(mut self) -> Result<Self> {
        for when in [&mut self.daily, &mut self.weekly, &mut self.monthly] {
            when.time = clock_time(&when.time)?;
        }
        ensure!((1..=7).contains(&self.weekly.day), "a week has days 1 to 7");
        // every month has these
        ensure!(
            (1..=28).contains(&self.monthly.day),
            "a monthly note is written on day 1 to 28"
        );
        self.folder = self.folder.filter(|folder| !folder.as_os_str().is_empty());
        ensure!(
            self.folder
                .as_ref()
                .is_none_or(|folder| folder.is_absolute()),
            "give the notes folder as a full path"
        );
        Ok(self)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            plan_first: true,
            finish: Finish::PullRequest,
            max_rounds: 3,
            parallel: 2,
            limit_parallel: true,
            pause_queue: true,
            risky_areas: [
                "Authentication and permissions",
                "Payments",
                "Database migrations",
                "Secrets and configuration",
                "CI and deployment files",
                "Deleting data",
            ]
            .map(String::from)
            .to_vec(),
            doc_sites: lookup::DEFAULT_SITES
                .iter()
                .map(|site| site.to_string())
                .collect(),
            credits_off: false,
            billing: Billing::Plan,
            switch_at_limit: false,
            notes: NoteSettings::default(),
        }
    }
}

impl Settings {
    /// How many tasks may be worked on at once.
    pub fn most_at_once(&self) -> usize {
        if self.limit_parallel {
            self.parallel
        } else {
            usize::MAX
        }
    }

    /// Areas trimmed, without empty and repeated ones. Numbers out of range are refused.
    pub fn cleaned(mut self) -> Result<Self> {
        ensure!(
            (1..=MOST_ROUNDS).contains(&self.max_rounds),
            "a task has 1 to {MOST_ROUNDS} rounds"
        );
        ensure!(
            (1..=MOST_PARALLEL).contains(&self.parallel),
            "1 to {MOST_PARALLEL} tasks can be worked on at once"
        );
        let mut areas: Vec<String> = Vec::new();
        for area in &self.risky_areas {
            // one line: each becomes a line of the planner's prompt
            let area = area.split_whitespace().collect::<Vec<_>>().join(" ");
            ensure!(
                area.chars().count() <= LONGEST_AREA,
                "an area is at most {LONGEST_AREA} characters"
            );
            if !area.is_empty() && !areas.iter().any(|a| a.eq_ignore_ascii_case(&area)) {
                areas.push(area);
            }
        }
        self.risky_areas = areas;
        self.doc_sites = sites(&self.doc_sites)?;
        self.notes = self.notes.cleaned()?;
        Ok(self)
    }
}

/// Site names as they are kept: without "https://" or a path, in small letters, each once.
fn sites(written: &[String]) -> Result<Vec<String>> {
    let mut sites: Vec<String> = Vec::new();
    for site in written {
        let site = site.trim().to_ascii_lowercase();
        let site = site.strip_prefix("https://").unwrap_or(&site);
        let site = site.split('/').next().unwrap_or_default();
        let site = site.trim_matches('.');
        if site.is_empty() {
            continue;
        }
        // a name with a dot in it, so that neither a whole ending nor a number gets through
        ensure!(
            site.len() <= 100
                && site.contains('.')
                && site.chars().any(|c| c.is_ascii_alphabetic())
                && site
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'),
            "{site} is not the name of a site"
        );
        if !sites.iter().any(|other| other == site) {
            sites.push(site.into());
        }
    }
    ensure!(sites.len() <= 100, "at most 100 sites");
    Ok(sites)
}

/// What a new task in a project starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Defaults {
    pub finish: Finish,
    pub plan_first: bool,
    pub max_rounds: u32,
}

/// The project's choices, filled in from the app's. An app-wide "When it's done" that a
/// project can't do, such as a pull request without GitHub, gives way to one it can.
pub fn defaults(project: &Project, settings: &Settings) -> Defaults {
    let possible = |finish| {
        newtask::choices(project)
            .iter()
            .any(|choice| choice.value == finish && choice.unavailable.is_none())
    };
    Defaults {
        finish: project.finish.unwrap_or_else(|| {
            [settings.finish, Finish::PullRequest]
                .into_iter()
                .find(|&finish| possible(finish))
                .unwrap_or(Finish::KeepBranch)
        }),
        plan_first: project.plan_first.unwrap_or(settings.plan_first),
        max_rounds: project.max_rounds.unwrap_or(settings.max_rounds),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(github: Option<&str>) -> Project {
        Project {
            github: github.map(Into::into),
            ..Project::example("p")
        }
    }

    #[test]
    fn a_project_follows_the_app_where_it_has_no_choice_of_its_own() {
        let settings = Settings {
            finish: Finish::DevBranch,
            max_rounds: 2,
            ..Settings::default()
        };
        let mut on_github = project(Some("me/p"));
        // no integration branch, so the next best
        assert_eq!(defaults(&on_github, &settings).finish, Finish::PullRequest);
        on_github.dev_branch = Some("dev/me".into());
        assert_eq!(defaults(&on_github, &settings).finish, Finish::DevBranch);
        assert_eq!(
            defaults(&project(None), &settings).finish,
            Finish::KeepBranch
        );

        on_github.plan_first = Some(false);
        on_github.max_rounds = Some(5);
        let got = defaults(&on_github, &settings);
        assert_eq!((got.plan_first, got.max_rounds), (false, 5));
    }

    #[test]
    fn settings_are_tidied_and_checked() {
        let messy = Settings {
            risky_areas: vec![" Payments\n ".into(), "payments".into(), "".into()],
            ..Settings::default()
        };
        assert_eq!(messy.cleaned().unwrap().risky_areas, ["Payments"]);
        let with = |sites: &[&str]| Settings {
            doc_sites: sites.iter().map(|site| site.to_string()).collect(),
            ..Settings::default()
        };
        let written = with(&[" https://Docs.RS/ureq/ ", "docs.rs", "", "react.dev."]);
        assert_eq!(
            written.cleaned().unwrap().doc_sites,
            ["docs.rs", "react.dev"]
        );
        for wrong in ["com", "127.0.0.1", "a b.dev", "me@docs.rs", "docs.rs:8443"] {
            assert!(with(&[wrong]).cleaned().is_err(), "{wrong}");
        }
        let too_many = Settings {
            parallel: 9,
            ..Settings::default()
        };
        assert!(too_many.cleaned().is_err());
    }
}
