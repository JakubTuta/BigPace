//! Puts the engine together with the real sandbox, Claude and GitHub, for the command line and
//! the app alike.

use std::fs;
use std::io::Write;
use std::path::Path;

use anyhow::Result;

use crate::claude::ClaudeCli;
use crate::github::Gh;
use crate::lookup;
use crate::memory;
use crate::pipeline::Engine;
use crate::process::{Cancel, end_children_with_this_process};
use crate::sandbox::WslSandbox;
use crate::store::{self, Store};
use crate::worker::{Worker, now};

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
        web: &lookup::Http,
        logs: store::logs(data),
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

/// Above this the app's log starts over, keeping the one before.
const LOG_KEPT: u64 = 1024 * 1024;

/// Adds a line to `logs/app.log` in the data folder: the app has no console to say it on.
pub fn log(data: &Path, text: &str) {
    let folder = store::logs(data);
    let file = folder.join("app.log");
    let _ = fs::create_dir_all(&folder);
    if fs::metadata(&file).is_ok_and(|meta| meta.len() > LOG_KEPT) {
        let _ = fs::rename(&file, folder.join("app.old.log"));
    }
    // nowhere left to say that it could not be written
    if let Ok(mut file) = fs::File::options().create(true).append(true).open(file) {
        let _ = writeln!(file, "{} {text}", store::local_time());
    }
}

/// Works on everything that is queued, unless another process already does: then `false`.
pub fn drive(
    data: &Path,
    parallel: Option<usize>,
    watch: bool,
    say: &dyn Fn(&str),
    failed: &dyn Fn(&str),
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
        remember: &|due| {
            with_engine(data, Cancel::default(), progress, |engine| {
                let Engine {
                    store,
                    sandbox,
                    agent,
                    logs,
                    ..
                } = engine;
                memory::write(store, *sandbox, *agent, due, logs, now())
            })
        },
        say,
        failed,
    }
    .run()?;
    Ok(true)
}
