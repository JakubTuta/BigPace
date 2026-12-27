//! The git operations the pipeline needs, all through the sandbox.

use std::collections::BTreeMap;

use anyhow::{Context, Result};

use crate::pipeline::literal_pattern;
use crate::sandbox::Sandbox;

/// A change between a commit and what is staged.
#[derive(Debug, PartialEq)]
pub struct Change {
    /// Git's letter: A added, M modified, D deleted, T type changed.
    pub status: char,
    pub path: String,
}

pub struct Repo<'a> {
    pub sandbox: &'a dyn Sandbox,
    pub task: String,
    /// Files in the folder that are never staged, whatever .gitignore has come to say.
    pub keep_out: Vec<String>,
}

/// Reads what `--name-status -z` lists.
fn changes(listing: &str) -> Result<Vec<Change>> {
    let mut parts = listing.split('\0').filter(|part| !part.is_empty());
    let mut changes = Vec::new();
    while let Some(status) = parts.next() {
        changes.push(Change {
            status: status.chars().next().context("empty status")?,
            path: parts.next().context("a status without a path")?.to_string(),
        });
    }
    Ok(changes)
}

impl Repo<'_> {
    fn git(&self, args: &[&str]) -> Result<String> {
        self.sandbox.git(&self.task, args)
    }

    pub fn head(&self) -> Result<String> {
        Ok(self.git(&["rev-parse", "HEAD"])?.trim().to_string())
    }

    /// Stages the folder and lists what differs from `commit`.
    pub fn stage_and_compare(&self, commit: &str) -> Result<Vec<Change>> {
        self.git(&["add", "-A"])?;
        for path in &self.keep_out {
            self.git(&["reset", "-q", "--", &format!(":(literal){path}")])?;
        }
        let listing = self.git(&[
            "diff",
            "--cached",
            "--name-status",
            "--no-renames",
            "-z",
            commit,
        ])?;
        changes(&listing)
    }

    /// Takes paths out of what is staged, leaving the folder as it is.
    pub fn unstage(&self, paths: &[String]) -> Result<()> {
        for path in paths {
            self.git(&["reset", "-q", "--", &format!(":(literal){path}")])?;
        }
        Ok(())
    }

    /// Stages these paths, deleted ones too.
    pub fn stage(&self, paths: &[String]) -> Result<()> {
        for path in paths {
            self.git(&["add", "-A", "--", &format!(":(literal){path}")])?;
        }
        Ok(())
    }

    /// Puts the folder back to the last commit. The files kept out of the task stay.
    pub fn as_committed(&self) -> Result<()> {
        self.git(&["reset", "-q", "--hard", "HEAD"])?;
        // the test values stay, whatever .gitignore has come to say about them
        let kept: Vec<String> = self
            .keep_out
            .iter()
            .map(|path| format!("--exclude={}", literal_pattern(path).trim_end()))
            .collect();
        let mut clean = vec!["clean", "-fdq"];
        clean.extend(kept.iter().map(String::as_str));
        self.git(&clean)?;
        Ok(())
    }

    /// Puts one path back to how it was at `commit`.
    pub fn restore(&self, commit: &str, change: &Change) -> Result<()> {
        // `:(literal)` stops a file name being read as a pattern
        let path = format!(":(literal){}", change.path);
        if change.status == 'A' {
            self.git(&["rm", "-qrf", "--", &path])?;
        } else {
            self.git(&["checkout", "-q", commit, "--", &path])?;
        }
        Ok(())
    }

    /// Commits what is staged. Returns false if there was nothing to commit. A merge that is
    /// under way is committed even if it changes no file.
    pub fn commit(&self, author: (&str, &str), message: &str) -> Result<bool> {
        if !self.merging()
            && self
                .git(&["diff", "--cached", "--name-only", "HEAD"])?
                .is_empty()
        {
            return Ok(false);
        }
        let name = format!("user.name={}", author.0);
        let email = format!("user.email={}", author.1);
        self.git(&["-c", &name, "-c", &email, "commit", "-q", "-m", message])?;
        Ok(true)
    }

    /// The commit a name stands for.
    pub fn resolve(&self, name: &str) -> Result<String> {
        let spec = format!("{name}^{{commit}}");
        Ok(self
            .git(&["rev-parse", "--verify", &spec])?
            .trim()
            .to_string())
    }

    /// Where two branches parted.
    pub fn merge_base(&self, one: &str, other: &str) -> Result<String> {
        Ok(self.git(&["merge-base", one, other])?.trim().to_string())
    }

    /// Moves the branch back to `commit`, leaving the folder as it is.
    pub fn uncommit(&self, commit: &str) -> Result<()> {
        self.git(&["reset", "-q", commit])?;
        Ok(())
    }

    /// Whether the branch holds nothing that `commit` doesn't have.
    pub fn within(&self, commit: &str) -> bool {
        self.git(&["merge-base", "--is-ancestor", "HEAD", commit])
            .is_ok()
    }

    /// Whether `commit` is in the history of the branch.
    pub fn contains(&self, commit: &str) -> bool {
        self.git(&["merge-base", "--is-ancestor", commit, "HEAD"])
            .is_ok()
    }

    pub fn merging(&self) -> bool {
        self.git(&["rev-parse", "-q", "--verify", "MERGE_HEAD"])
            .is_ok()
    }

    /// Merges `from` without committing, and returns the files git could not combine. With
    /// `forward`, a branch that is only behind is just moved up.
    pub fn start_merge(
        &self,
        author: (&str, &str),
        from: &str,
        forward: bool,
    ) -> Result<Vec<String>> {
        let name = format!("user.name={}", author.0);
        let email = format!("user.email={}", author.1);
        let how = if forward { "--ff" } else { "--no-ff" };
        let merged = self.git(&["-c", &name, "-c", &email, "merge", how, "--no-commit", from]);
        let Err(error) = merged else {
            return Ok(Vec::new());
        };
        let listing = self.git(&["diff", "--name-only", "--diff-filter=U", "-z"])?;
        let conflicts: Vec<String> = listing
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(String::from)
            .collect();
        // it failed for another reason
        if conflicts.is_empty() {
            return Err(error);
        }
        Ok(conflicts)
    }

    pub fn abort_merge(&self) -> Result<()> {
        self.git(&["merge", "--abort"])?;
        Ok(())
    }

    /// Stages everything, conflicts as they stand, and names the tree that makes.
    pub fn staged_tree(&self) -> Result<String> {
        self.git(&["add", "-A"])?;
        Ok(self.git(&["write-tree"])?.trim().to_string())
    }

    /// The tree that merging two commits makes, without touching the folder. Where both changed
    /// the same lines, `other` wins. Fails where git can't combine them even so.
    pub fn merged_tree(&self, one: &str, other: &str) -> Result<String> {
        let tree = self.git(&[
            "merge-tree",
            "--write-tree",
            "--no-messages",
            "-X",
            "theirs",
            one,
            other,
        ])?;
        Ok(tree.trim().to_string())
    }

    /// A file as it was at `commit`, never as it is in the folder, where it could be a link.
    pub fn show(&self, commit: &str, path: &str) -> Option<String> {
        self.git(&["show", &format!("{commit}:{path}")]).ok()
    }

    /// Every file of `commit`, and whether it is a link.
    pub fn files(&self, commit: &str) -> Result<BTreeMap<String, bool>> {
        let listing = self.git(&["ls-tree", "-r", "-z", "--full-tree", commit])?;
        Ok(listing
            .split('\0')
            .filter_map(|entry| {
                // "<mode> <type> <name>\t<path>"
                let (about, path) = entry.split_once('\t')?;
                let mut about = about.split(' ');
                let (mode, kind) = (about.next()?, about.next()?);
                (kind == "blob").then(|| (path.to_string(), mode == "120000"))
            })
            .collect())
    }

    /// A file as it is staged.
    pub fn show_staged(&self, path: &str) -> Option<String> {
        self.git(&["show", &format!(":{path}")]).ok()
    }

    pub fn diff(&self, from: &str) -> Result<String> {
        // names as they are, not in escapes, as they are shown to a reviewer
        let plainly = ["-c", "core.quotePath=false"];
        let diff = ["diff", "--no-ext-diff", "--no-textconv", from, "HEAD"];
        self.git(&[&plainly[..], &diff[..]].concat())
    }

    /// What differs between `from` and the last commit, and how.
    pub fn committed(&self, from: &str) -> Result<Vec<Change>> {
        changes(&self.git(&["diff", "--name-status", "--no-renames", "-z", from, "HEAD"])?)
    }

    /// The paths that differ between `from` and the last commit.
    pub fn changed(&self, from: &str) -> Result<Vec<String>> {
        let listing = self.git(&["diff", "--name-only", "--no-renames", "-z", from, "HEAD"])?;
        Ok(listing
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(String::from)
            .collect())
    }

    /// Files git would add that aren't tracked, folders collapsed, separated by NUL.
    pub fn untracked(&self) -> Result<String> {
        // -z: names with non-ASCII characters are otherwise printed quoted
        self.git(&[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--directory",
        ])
    }
}
