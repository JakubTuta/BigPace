//! "Open in VS Code": a copy of a task's branch in which everything the task changed shows as
//! not yet committed, so that the editor's own comparison view lists it. What the person edits
//! there can be sent back to the agents as a change request.
//!
//! The copy is a clone in the app's data folder, so nothing in the person's repository or
//! folder changes. No hook runs in making it, and it can't be pushed from.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};

use crate::commands;
use crate::process::{self, Cancel, capture};
use crate::state::State;
use crate::store::Store;
use crate::task::Task;

const LIMIT: Duration = Duration::from_secs(300);
/// Edits longer than this, in bytes, are too much to put in a request.
const LONGEST: usize = 60_000;
/// Git looks for hooks here, and there are none.
const NO_HOOKS: &str = "core.hooksPath=/dev/null";

/// Where the copy of task `id` is, and the commit it shows.
struct Place {
    folder: PathBuf,
    shown: PathBuf,
}

impl Place {
    fn of(data: &Path, id: u64) -> Self {
        let looks = data.join("looks");
        Self {
            folder: looks.join(format!("t-{id}")),
            shown: looks.join(format!("t-{id}.head")),
        }
    }

    /// Moves a copy that holds nothing of the person's to another commit, without removing it:
    /// the editor may have it open.
    fn update(&self, head: &str, base: &str) -> Result<()> {
        let folder = &self.folder;
        git(folder, None, &["checkout", "-q", "-f", "--detach", head])?;
        git(folder, None, &["clean", "-q", "-f", "-d"])?;
        git(folder, None, &["reset", "-q", base])?;
        Ok(())
    }

    /// The commit the copy was made from; nothing if there is no whole copy.
    fn head(&self) -> Option<String> {
        let head = fs::read_to_string(&self.shown).ok()?;
        self.folder
            .join(".git")
            .is_dir()
            .then(|| head.trim().into())
    }

    fn remove(&self) -> Result<()> {
        let _ = fs::remove_file(&self.shown);
        if self.folder.exists() {
            fs::remove_dir_all(&self.folder)
                .with_context(|| format!("{} could not be removed", self.folder.display()))?;
        }
        Ok(())
    }
}

fn git(folder: &Path, index: Option<&Path>, args: &[&str]) -> Result<String> {
    let mut command = process::command("git");
    command.arg("-C").arg(folder).args(["-c", NO_HOOKS]);
    command.args(args);
    if let Some(index) = index {
        command.env("GIT_INDEX_FILE", index);
    }
    let (finished, output) = capture(command, b"", LIMIT, &Cancel::default())?;
    ensure!(finished.ok(), "{}", finished.stderr.trim());
    Ok(String::from_utf8_lossy(&output).into_owned())
}

/// Makes the copy of task `id`, or finds it as it was left, and says where it is.
pub fn open(data: &Path, store: &Store, id: u64) -> Result<PathBuf> {
    // one that can't be removed is no reason not to open another
    let _ = tidy(data, store);
    let task = store.task(id)?;
    let project = store.project(&task.project)?;
    let repo = &project.repo;
    let branch = format!("refs/heads/{}", task.branch);
    let head = git(repo, None, &["rev-parse", "--verify", "-q", &branch])
        .map(|head| head.trim().to_string())
        .map_err(|_| anyhow::anyhow!("{} is not in your repository", task.branch))?;
    let place = Place::of(data, id);
    match place.head() {
        Some(shown) if shown == head => return Ok(place.folder),
        Some(_) => ensure!(
            edits(data, id)?.is_empty(),
            "{} has changed since you edited the copy in {}. Send your edits, or delete that \
             folder to drop them.",
            task.branch,
            place.folder.display()
        ),
        None => {}
    }
    let base = shown_from(repo, &task, &project.base, &head)?;
    if place.folder.join(".git").is_dir() && place.update(&head, &base).is_ok() {
        fs::write(&place.shown, &head)?;
        return Ok(place.folder);
    }
    place.remove()?;

    let looks = place.folder.parent().context("the copy has no folder")?;
    fs::create_dir_all(looks)?;
    let from = repo.to_str().context("the repository's path is not text")?;
    let into = place
        .folder
        .to_str()
        .context("the data folder is not text")?;
    let clone = ["clone", "-q", "--shared", "--no-checkout", from, into];
    git(looks, None, &clone)?;
    git(&place.folder, None, &["checkout", "-q", "--detach", &head])?;
    // the files stay as the branch has them, and the history goes back to where it started
    git(&place.folder, None, &["reset", "-q", &base])?;
    git(&place.folder, None, &["remote", "remove", "origin"])?;
    fs::write(&place.shown, &head)?;
    Ok(place.folder)
}

/// The commit the task's changes are counted from.
fn shown_from(repo: &Path, task: &Task, onto: &str, head: &str) -> Result<String> {
    let base = task
        .base_commit
        .clone()
        .context("nothing has been written for it yet")?;
    // where the base branch was merged in since, what it brought is not the task's change
    let onto = format!("refs/heads/{onto}");
    let Ok(parted) = git(repo, None, &["merge-base", &onto, head]) else {
        return Ok(base);
    };
    let parted = parted.trim();
    let newer = ["merge-base", "--is-ancestor", &base, parted];
    match git(repo, None, &newer) {
        Ok(_) => Ok(parted.into()),
        Err(_) => Ok(base),
    }
}

/// Whether a copy of task `id` has been made, and what was edited in it not yet sent.
pub fn has_copy(data: &Path, id: u64) -> bool {
    Place::of(data, id).head().is_some()
}

/// What the person has changed in the copy, as a diff; empty if nothing, or if there is none.
pub fn edits(data: &Path, id: u64) -> Result<String> {
    let place = Place::of(data, id);
    let Some(shown) = place.head() else {
        return Ok(String::new());
    };
    // an index of its own, so that what the editor shows as staged stays as it is
    let index = place.folder.join(".git/bigpace-index");
    git(&place.folder, Some(&index), &["read-tree", &shown])?;
    git(&place.folder, Some(&index), &["add", "-A"])?;
    let diff = [
        "diff",
        "--cached",
        "--no-ext-diff",
        "--no-textconv",
        &shown,
        "--",
    ];
    git(&place.folder, Some(&index), &diff)
}

/// Gives the person's edits to the agents as a change request, with anything they added.
pub fn send(data: &Path, store: &Store, id: u64, comment: &str) -> Result<Task> {
    let diff = edits(data, id)?;
    ensure!(
        !diff.is_empty(),
        "You haven't changed anything in the copy yet."
    );
    if diff.len() > LONGEST {
        bail!("that is too much to send at once: send fewer edits");
    }
    let mut text = String::from(
        "I edited the code myself, as in the diff below. Make these edits, and what else follows \
         from them. Where a comment I added asks for something, do that and leave the comment \
         out.",
    );
    if !comment.trim().is_empty() {
        text.push_str(&format!("\n{}", comment.trim()));
    }
    text.push_str(&format!("\n```diff\n{}\n```", diff.trim_end()));
    let task = commands::send_edits(store, id, &text)?;
    // What is in the copy has been sent. It stays as it is until it is next opened.
    fs::remove_file(Place::of(data, id).shown)?;
    Ok(task)
}

/// Removes the copies of tasks that are merged or deleted, unless the person edited one.
pub fn tidy(data: &Path, store: &Store) -> Result<()> {
    let Ok(entries) = fs::read_dir(data.join("looks")) else {
        return Ok(());
    };
    for entry in entries {
        let name = entry?.file_name();
        let id = name.to_str().and_then(|name| name.strip_prefix("t-"));
        let Some(id) = id.and_then(|id| id.parse().ok()) else {
            continue;
        };
        let over = match store.task(id) {
            Ok(task) => task.state == State::Merged,
            Err(_) => true,
        };
        if over && edits(data, id)?.is_empty() {
            // one that the editor has open goes next time
            let _ = Place::of(data, id).remove();
        }
    }
    Ok(())
}
