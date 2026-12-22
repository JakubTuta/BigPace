//! A file of test values in the project folder that git ignores, such as `.env.test`. It is
//! copied into each task so that tests can read it. Agents can read it too, which is why the
//! person has to name it, and it is never committed.

use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, ensure};

use crate::process::{self, Cancel, capture};

/// Settings are a few lines.
const LARGEST: u64 = 64 * 1024;

/// The path as it is kept: from the project folder, with forward slashes.
pub fn clean(path: &str) -> Result<String> {
    let path = path.trim().replace('\\', "/");
    let path = path.strip_prefix("./").unwrap_or(&path);
    let inside = !path.contains(':')
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.eq_ignore_ascii_case(".git"));
    ensure!(
        inside,
        "give a file inside the project folder, such as .env.test"
    );
    Ok(path.to_string())
}

fn git_says(repo: &Path, args: &[&str]) -> Result<bool> {
    let mut command = process::command("git");
    command.arg("-C").arg(repo).args(args);
    let limit = Duration::from_secs(60);
    Ok(capture(command, b"", limit, &Cancel::default())?.0.ok())
}

/// What the file holds, if it may be given to a task.
pub fn read(repo: &Path, path: &str) -> Result<Vec<u8>> {
    let path = clean(path)?;
    let file = repo.join(&path);
    let found = fs::symlink_metadata(&file)
        .ok()
        .with_context(|| format!("{path} isn't in the project folder"))?;
    ensure!(found.is_file(), "{path} is not a plain file");
    ensure!(
        file.canonicalize()?.starts_with(repo.canonicalize()?),
        "{path} leads outside the project folder"
    );
    ensure!(
        found.len() <= LARGEST,
        "{path} is too large for a file of settings"
    );
    let literal = format!(":(literal){path}");
    ensure!(
        !git_says(repo, &["ls-files", "--error-unmatch", "--", &literal])?,
        "git tracks {path}, so tasks have it already"
    );
    ensure!(
        git_says(repo, &["check-ignore", "-q", "--", &path])?,
        "git doesn't ignore {path}. Add it to .gitignore first, so that it can't be committed \
         by mistake"
    );
    Ok(fs::read(file)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_ignored_file_inside_the_folder_is_given_out() {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path();
        assert!(git_says(repo, &["init", "-q"]).unwrap());
        fs::write(repo.join(".gitignore"), ".env*\n").unwrap();
        fs::write(repo.join(".env.test"), "A=1").unwrap();
        fs::write(repo.join("plain.txt"), "x").unwrap();
        assert_eq!(read(repo, r".\.env.test").unwrap(), b"A=1");
        for path in [
            "plain.txt",
            ".env.missing",
            "../up",
            "C:/x",
            "/etc/x",
            ".git/config",
            "",
        ] {
            assert!(read(repo, path).is_err(), "{path}");
        }
        fs::write(repo.join(".env.big"), vec![b'x'; 70_000]).unwrap();
        assert!(read(repo, ".env.big").is_err());
        assert!(git_says(repo, &["add", "-f", ".env.test"]).unwrap());
        assert!(read(repo, ".env.test").is_err(), "tracked");
    }
}
