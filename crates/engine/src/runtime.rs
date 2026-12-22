//! Puts the engine together with the real sandbox, Claude and GitHub, for the command line and
//! the app alike.

use std::path::Path;

use anyhow::Result;

use crate::claude::ClaudeCli;
use crate::github::Gh;
use crate::pipeline::Engine;
use crate::process::{Cancel, end_children_with_this_process};
use crate::sandbox::WslSandbox;
use crate::store::{self, Store};
use crate::worker::Worker;

/// Shows a line about a task.
pub type Progress = dyn Fn(u64, &str) + Sync;

/// Runs `work` with an engine of its own, as each thread needs.
fn with_engine<T>(
    data: &Path,
    cancel: Cancel,
    progress: &Progress,
    work: impl FnOnce(&Engine) -> Result<T>,
) -> Result<T> {
    let store = Store::open(&store::database(data))?;
    let sandbox = WslSandbox {
        temp: data.join("temp"),
        cancel: cancel.clone(),
    };
    let agent = ClaudeCli { cancel };
    work(&Engine {
        store: &store,
        sandbox: &sandbox,
        agent: &agent,
        forge: &Gh,
        logs: data.join("logs"),
        progress: &|id, text| progress(id, text),
    })
}

/// The sandbox, for what a button does outside a step.
pub fn sandbox(data: &Path) -> WslSandbox {
    WslSandbox {
        temp: data.join("temp"),
        cancel: Cancel::default(),
    }
}

/// Works on everything that is queued, unless another process already does: then `false`.
pub fn drive(
    data: &Path,
    parallel: Option<usize>,
    watch: bool,
    say: &dyn Fn(&str),
    progress: &Progress,
) -> Result<bool> {
    let Some(_lock) = store::try_lock(data)? else {
        return Ok(false);
    };
    end_children_with_this_process()?;
    let store = Store::open(&store::database(data))?;
    Worker {
        store: &store,
        parallel,
        watch,
        advance: &|id, cancel| {
            with_engine(data, cancel, progress, |engine| {
                engine.advance(id).map(drop)
            })
        },
        follow: &|all| {
            with_engine(data, Cancel::default(), progress, |engine| {
                engine.watch(all)
            })
        },
        say,
    }
    .run()?;
    Ok(true)
}
