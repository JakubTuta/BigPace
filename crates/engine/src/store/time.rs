//! Dates and times as SQLite works them out, which knows the local time zone.

use anyhow::{Context, Result};
use rusqlite::{Connection, params};

use super::Store;

/// The local date and time, for a log. Empty if it can't be told.
pub fn local_time() -> String {
    Connection::open_in_memory()
        .and_then(|db| db.query_row("SELECT datetime('now', 'localtime')", [], |row| row.get(0)))
        .unwrap_or_default()
}

/// A time of day as `HH:MM`, or an error.
pub fn clock_time(time: &str) -> Result<String> {
    let (hours, minutes) = time.split_once(':').context("give a time as HH:MM")?;
    let number = |text: &str, under: u32| {
        text.parse::<u32>()
            .ok()
            .filter(|&number| number < under && text.len() == 2)
            .context("give a time as HH:MM")
    };
    Ok(format!(
        "{:02}:{:02}",
        number(hours, 24)?,
        number(minutes, 60)?
    ))
}

/// A day of the local calendar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day {
    /// As `YYYY-MM-DD`.
    pub date: String,
    /// 1 is Monday.
    pub weekday: u32,
    pub month: u32,
    /// Of the month.
    pub day: u32,
}

impl Store {
    /// A Unix time as local hours and minutes.
    pub fn clock(&self, unix: u64) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT strftime('%H:%M', ?1, 'unixepoch', 'localtime')",
            [unix as i64],
            |row| row.get(0),
        )?)
    }

    /// A Unix time as it is said: hours and minutes, with the day if it isn't today.
    pub fn when(&self, unix: u64) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT CASE date(?1, 'unixepoch', 'localtime')
                 WHEN date('now', 'localtime') THEN ''
                 WHEN date('now', 'localtime', '+1 day') THEN 'tomorrow '
                 ELSE strftime('%d.%m ', ?1, 'unixepoch', 'localtime')
             END || strftime('%H:%M', ?1, 'unixepoch', 'localtime')",
            [unix as i64],
            |row| row.get(0),
        )?)
    }

    /// The next moment the clock shows `time`, given as `HH:MM`: today, or else tomorrow.
    pub fn next_time(&self, time: &str, now: u64) -> Result<u64> {
        let time = clock_time(time)?;
        for day in ["+0 day", "+1 day"] {
            let unix: i64 = self.db.query_row(
                "SELECT CAST(strftime('%s', date(?3, 'unixepoch', 'localtime', ?2) || ' ' || ?1,
                                      'utc') AS INTEGER)",
                params![time, day, now as i64],
                |row| row.get(0),
            )?;
            if unix as u64 > now {
                return Ok(unix as u64);
            }
        }
        anyhow::bail!("that time can't be worked out")
    }

    /// The local day `back` days before the one `unix` falls on.
    pub fn day(&self, unix: u64, back: u32) -> Result<Day> {
        let date: String = self.db.query_row(
            "SELECT date(?1, 'unixepoch', 'localtime', ?2)",
            params![unix as i64, format!("-{back} days")],
            |row| row.get(0),
        )?;
        self.on_date(&date)
    }

    pub fn on_date(&self, date: &str) -> Result<Day> {
        Ok(self.db.query_row(
            "SELECT date(?1), CAST(strftime('%u', ?1) AS INTEGER),
                    CAST(strftime('%m', ?1) AS INTEGER), CAST(strftime('%d', ?1) AS INTEGER)",
            [date],
            |row| {
                Ok(Day {
                    date: row.get(0)?,
                    weekday: row.get(1)?,
                    month: row.get(2)?,
                    day: row.get(3)?,
                })
            },
        )?)
    }

    /// The same day a month earlier, or that month's last day if it is shorter.
    pub fn month_before(&self, date: &str) -> Result<String> {
        Ok(self
            .db
            .query_row("SELECT date(?1, '-1 month', 'floor')", [date], |row| {
                row.get(0)
            })?)
    }

    /// The moment a local date and time of day stand for, in Unix seconds.
    pub fn moment(&self, date: &str, time: &str) -> Result<u64> {
        let unix: i64 = self.db.query_row(
            "SELECT CAST(strftime('%s', ?1 || ' ' || ?2, 'utc') AS INTEGER)",
            [date, time],
            |row| row.get(0),
        )?;
        Ok(unix.max(0) as u64)
    }

    /// A Unix time the way GitHub takes it.
    pub fn utc(&self, unix: u64) -> Result<String> {
        Ok(self.db.query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', ?1, 'unixepoch')",
            [unix as i64],
            |row| row.get(0),
        )?)
    }
}
