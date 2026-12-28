//! What there is one of: the app's settings, usage limits and spending, and the worker's
//! signs of life.

use anyhow::Result;

use super::Store;
use crate::agent::Usage;
use crate::claude::PlanReading;
use crate::newproject;
use crate::settings::Settings;
use crate::stats::Run;

/// What API credits were spent on, in dollars, as Claude estimates it.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize)]
pub struct Spend {
    pub today: f64,
    pub month: f64,
}

impl Store {
    /// The app's settings; the defaults until something is changed.
    pub fn settings(&self) -> Result<Settings> {
        Ok(match self.value("app")? {
            Some(data) => serde_json::from_str(&data)?,
            None => Settings::default(),
        })
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.set_value("app", &serde_json::to_string(settings)?)
    }

    /// The new project being made, if there is one.
    pub fn new_project(&self) -> Result<Option<newproject::Draft>> {
        let data = self.value("new_project")?;
        Ok(data.map(|data| serde_json::from_str(&data)).transpose()?)
    }

    pub fn save_new_project(&self, draft: Option<&newproject::Draft>) -> Result<()> {
        match draft {
            Some(draft) => self.set_value("new_project", &serde_json::to_string(draft)?),
            None => {
                self.db
                    .execute("DELETE FROM settings WHERE name = 'new_project'", [])?;
                Ok(())
            }
        }
    }

    /// First-run setup is shown until it is finished. Somebody with a project is past it.
    pub fn setup_needed(&self) -> Result<bool> {
        Ok(self.value("set_up")?.is_none() && self.projects()?.is_empty())
    }

    pub fn finish_setup(&self) -> Result<()> {
        self.set_value("set_up", "yes")
    }

    /// Until when no agent should be started, in Unix seconds. The limit is account-wide.
    pub fn limit_until(&self) -> Result<u64> {
        self.number("limit_until")
    }

    pub fn set_limit_until(&self, until: u64) -> Result<()> {
        self.set_value("limit_until", &until.to_string())
    }

    /// Until when the plan is waited for because API credits could not pay, in Unix seconds.
    pub fn credits_refused_until(&self) -> Result<u64> {
        self.number("credits_refused_until")
    }

    pub fn set_credits_refused_until(&self, until: u64) -> Result<()> {
        self.set_value("credits_refused_until", &until.to_string())
    }

    /// What runs on API credits cost today and this month, by local time. It is kept apart from
    /// the runs, which go when their task is deleted.
    pub fn spent(&self, now: u64) -> Result<Spend> {
        Ok(self.db.query_row(
            "SELECT total(usd) FILTER (WHERE date(at, 'unixepoch', 'localtime')
                                          = date(?1, 'unixepoch', 'localtime')),
                    total(usd)
             FROM spend
             WHERE strftime('%Y-%m', at, 'unixepoch', 'localtime')
                 = strftime('%Y-%m', ?1, 'unixepoch', 'localtime')",
            [now as i64],
            |row| {
                Ok(Spend {
                    today: row.get(0)?,
                    month: row.get(1)?,
                })
            },
        )?)
    }

    /// Keeps what claude.ai said the limits were at `at`.
    pub fn save_plan_reading(&self, reading: &PlanReading, at: u64) -> Result<()> {
        let resets_at: Option<i64> =
            self.db
                .query_row("SELECT unixepoch(?1)", [&reading.five_hour_resets], |row| {
                    row.get(0)
                })?;
        let usage = Usage {
            five_hour_start: reading.five_hour,
            five_hour: reading.five_hour,
            seven_day: reading.seven_day,
            resets_at: resets_at.unwrap_or(0).max(0) as u64,
        };
        self.set_value("usage", &serde_json::to_string(&(usage, at))?)
    }

    /// The last reading of the plan's limits, and when it was taken: what claude.ai said, or
    /// what an agent run reported since.
    pub fn last_usage(&self) -> Result<Option<(Usage, u64)>> {
        let asked: Option<(Usage, u64)> = self
            .value("usage")?
            .and_then(|data| serde_json::from_str(&data).ok());
        let ran = self.last_run_usage()?;
        Ok(match (asked, ran) {
            (Some(asked), Some(ran)) if ran.1 > asked.1 => Some(ran),
            (asked, ran) => asked.or(ran),
        })
    }

    fn last_run_usage(&self) -> Result<Option<(Usage, u64)>> {
        let mut query = self
            .db
            .prepare("SELECT data FROM runs ORDER BY rowid DESC LIMIT 20")?;
        let rows = query.query_map([], |row| row.get::<_, String>(0))?;
        for data in rows {
            let run: Run = serde_json::from_str(&data?)?;
            if let Some(usage) = run.usage {
                return Ok(Some((usage, run.at)));
            }
        }
        Ok(None)
    }

    /// Up to when the automatic notes of a kind have been dealt with.
    pub fn note_mark(&self, kind: &str) -> Result<u64> {
        self.number(&format!("note_{kind}"))
    }

    pub fn set_note_mark(&self, kind: &str, at: u64) -> Result<()> {
        self.set_value(&format!("note_{kind}"), &at.to_string())
    }

    /// When a worker last said it was there (Unix seconds).
    pub fn worker_seen(&self) -> Result<u64> {
        self.number("worker_seen")
    }

    pub fn set_worker_seen(&self, at: u64) -> Result<()> {
        self.set_value("worker_seen", &at.to_string())
    }

    /// The tasks the worker is on, listed only while it has no room for another.
    pub fn busy(&self) -> Result<Vec<u64>> {
        Ok(self
            .value("busy")?
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default())
    }

    pub fn set_busy(&self, tasks: &[u64]) -> Result<()> {
        self.set_value("busy", &serde_json::to_string(tasks)?)
    }
}
