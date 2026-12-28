//! When notes are due, and writing them then.

use std::collections::HashMap;

use anyhow::Result;

use super::Kind;
use super::Written;
use crate::billing::{self, Pay};
use crate::settings::{NoteSettings, When};
use crate::store::Store;

/// How often an automatic note is tried, and how long in between, in seconds.
const TRIES: u32 = 3;

const RETRY: u64 = 10 * 60;

/// The last moment at or before `now` that a note of this kind was due.
fn latest(store: &Store, kind: Kind, when: &When, now: u64) -> Result<Option<u64>> {
    // far enough back for a month's
    for back in 0..=40 {
        let day = store.day(now, back)?;
        let fits = match kind {
            Kind::Daily => day.weekday <= 5,
            Kind::Weekly => day.weekday == when.day,
            Kind::Monthly => day.day == when.day,
        };
        if fits {
            let moment = store.moment(&day.date, &when.time)?;
            if moment <= now {
                return Ok(Some(moment));
            }
        }
    }
    Ok(None)
}

/// The automatic notes that are to be written now, each with the moment it was due. A daily one
/// that was missed is only caught up on its own day; the others until the next is due.
pub fn due(store: &Store, settings: &NoteSettings, now: u64) -> Result<Vec<(Kind, u64)>> {
    let mut due = Vec::new();
    if !settings.automatic {
        return Ok(due);
    }
    for kind in Kind::ALL {
        let when = settings.when(kind);
        if !when.on {
            continue;
        }
        let Some(moment) = latest(store, kind, when, now)? else {
            continue;
        };
        let stale = kind == Kind::Daily && store.day(moment, 0)?.date != store.day(now, 0)?.date;
        if moment > store.note_mark(kind.name())? && !stale {
            due.push((kind, moment));
        }
    }
    Ok(due)
}

/// Called when the settings are saved: a time that has passed by then is not caught up.
pub fn rescheduled(
    store: &Store,
    before: &NoteSettings,
    after: &NoteSettings,
    now: u64,
) -> Result<()> {
    for kind in Kind::ALL {
        let active = |settings: &NoteSettings| settings.automatic && settings.when(kind).on;
        if active(after) && (!active(before) || before.when(kind) != after.when(kind)) {
            store.set_note_mark(kind.name(), now)?;
        }
    }
    Ok(())
}

/// What the person is told about an automatic note.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    Ready(Kind),
    Failed(Kind, String),
}

/// Writing notes at their times, and trying again where that fails.
#[derive(Default)]
pub struct Automatic {
    /// Tries so far, and when the next one is.
    failed: HashMap<(Kind, u64), (u32, u64)>,
}

impl Automatic {
    pub fn tick(
        &mut self,
        store: &Store,
        settings: &NoteSettings,
        now: u64,
        write: &mut dyn FnMut(Kind) -> Result<Written>,
    ) -> Result<Vec<Told>> {
        let mut told = Vec::new();
        for (kind, moment) in due(store, settings, now)? {
            // waiting out the limit is no failure
            if matches!(billing::pay(store, now)?, Pay::Wait(_)) {
                break;
            }
            let key = (kind, moment);
            if self.failed.get(&key).is_some_and(|&(_, next)| next > now) {
                continue;
            }
            match write(kind) {
                Ok(written) => {
                    store.set_note_mark(kind.name(), moment)?;
                    self.failed.remove(&key);
                    if matches!(written, Written::Wrote(_)) {
                        told.push(Told::Ready(kind));
                    }
                }
                Err(_) if matches!(billing::pay(store, now)?, Pay::Wait(_)) => break,
                Err(error) => {
                    let (tries, next) = self.failed.entry(key).or_default();
                    *tries += 1;
                    *next = now + RETRY;
                    if *tries >= TRIES {
                        store.set_note_mark(kind.name(), moment)?;
                        self.failed.remove(&key);
                        told.push(Told::Failed(kind, format!("{error:#}")));
                    }
                }
            }
        }
        Ok(told)
    }
}
