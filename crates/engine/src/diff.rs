//! The diff a reviewer is shown: every changed file by name, and as many whole patches as fit.
//! A diff cut at a byte count loses the end of a change without saying which files that was.

use crate::protect;

/// Bytes of patches put into a prompt.
const LIMIT: usize = 120_000;

pub struct Shown {
    pub text: String,
    /// Whether a patch was left out for its length.
    pub cut: bool,
}

/// One file's part of a diff.
struct File<'a> {
    name: &'a str,
    patch: &'a str,
    added: usize,
    removed: usize,
    binary: bool,
}

/// `command` shows one left-out file, for a reader who can run it: the file's name goes after.
pub fn shown(diff: &str, command: Option<&str>) -> Shown {
    let files = files(diff);
    let mut list = format!("Changed files ({}):\n", files.len());
    let mut patches = String::new();
    let mut left_out = Vec::new();
    for file in &files {
        let counts = match file.binary {
            true => "binary".to_string(),
            false => format!("+{} -{}", file.added, file.removed),
        };
        // long, and written by a tool: the manifest says what was asked for
        let why = if protect::is_lock_file(file.name) {
            "  (lock file: not shown)"
        } else if patches.len() + file.patch.len() > LIMIT {
            left_out.push(file.name);
            "  (too long: not shown)"
        } else {
            patches.push_str(file.patch);
            ""
        };
        list.push_str(&format!("  {}  {counts}{why}\n", file.name));
    }
    let mut text = format!("{list}\n{patches}");
    if !left_out.is_empty() {
        let see = match command {
            Some(command) => format!(", or see their changes with `{command} <file>`"),
            None => String::new(),
        };
        text.push_str(&format!(
            "\nNot shown because of their length: {}. Read those files{see}.\n",
            left_out.join(", ")
        ));
    }
    Shown {
        text,
        cut: !left_out.is_empty(),
    }
}

/// Splits git's output at the line that starts each file.
fn files(diff: &str) -> Vec<File<'_>> {
    const START: &str = "diff --git ";
    let mut starts: Vec<usize> = diff
        .match_indices(START)
        .map(|(at, _)| at)
        // inside a patch every line has a mark before it
        .filter(|&at| at == 0 || diff.as_bytes()[at - 1] == b'\n')
        .collect();
    starts.push(diff.len());
    starts
        .windows(2)
        .map(|at| file(&diff[at[0]..at[1]]))
        .collect()
}

fn file(patch: &str) -> File<'_> {
    let mut lines = patch.lines();
    let first = lines.next().unwrap_or_default();
    let (mut renamed, mut new, mut old) = (None, None, None);
    let (mut added, mut removed, mut binary, mut hunks) = (0, 0, false, false);
    for line in lines {
        if line.starts_with("@@") {
            hunks = true;
        } else if hunks {
            added += usize::from(line.starts_with('+'));
            removed += usize::from(line.starts_with('-'));
        } else if let Some(name) = line.strip_prefix("rename to ") {
            renamed = Some(name);
        } else if let Some(name) = line.strip_prefix("+++ b/") {
            new = Some(name);
        } else if let Some(name) = line.strip_prefix("--- a/") {
            old = Some(name);
        } else if line.starts_with("Binary files ") {
            binary = true;
        }
    }
    // a file that is only renamed, or only its mode, or binary, has no ---/+++ lines
    let from_first = first.rsplit_once(" b/").map(|(_, name)| name);
    let name = renamed.or(new).or(old).or(from_first).unwrap_or(first);
    File {
        // git puts a tab after a name with a space in it
        name: name.trim_end_matches('\t'),
        patch,
        added,
        removed,
        binary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patch(name: &str, lines: usize) -> String {
        format!(
            "diff --git a/{name} b/{name}\nindex 1..2 100644\n--- a/{name}\n+++ b/{name}\n\
             @@ -1 +1,{lines} @@\n-old\n{}",
            "+a line of code\n".repeat(lines)
        )
    }

    #[test]
    fn a_long_diff_names_every_file_and_keeps_whole_patches() {
        let diff = [
            patch("src/a.rs", 2),
            patch("Cargo.lock", 3),
            patch("src/huge.rs", 10_000),
            patch("src/b.rs", 1),
        ]
        .concat();
        let shown = shown(&diff, Some("git diff abc HEAD --"));
        assert!(shown.cut);
        assert!(
            shown.text.starts_with(
                "Changed files (4):\n  src/a.rs  +2 -1\n  Cargo.lock  +3 -1  (lock file: not \
                 shown)\n  src/huge.rs  +10000 -1  (too long: not shown)\n  src/b.rs  +1 -1\n"
            ),
            "{}",
            &shown.text[..300]
        );
        // what fits after a long file is still shown
        assert!(shown.text.contains(&patch("src/b.rs", 1)));
        assert!(!shown.text.contains("diff --git a/Cargo.lock"));
        assert!(!shown.text.contains("diff --git a/src/huge.rs"));
        assert!(shown.text.ends_with(
            "Not shown because of their length: src/huge.rs. Read those files, or see their \
             changes with `git diff abc HEAD -- <file>`.\n"
        ));
    }

    #[test]
    fn a_short_diff_is_shown_whole() {
        let diff = [
            patch("a b.txt\t", 1).replace("a b.txt\t b/a b.txt\t", "a b.txt b/a b.txt"),
            "diff --git a/old.png b/new.png\nsimilarity index 90%\nrename from old.png\nrename to \
             new.png\nBinary files a/old.png and b/new.png differ\n"
                .into(),
            "diff --git a/run.sh b/run.sh\nold mode 100644\nnew mode 100755\n".into(),
        ]
        .concat();
        let shown = shown(&diff, None);
        assert!(!shown.cut);
        for line in [
            "  a b.txt  +1 -1\n",
            "  new.png  binary\n",
            "  run.sh  +0 -0\n",
        ] {
            assert!(shown.text.contains(line), "{line:?} in {}", shown.text);
        }
        assert!(shown.text.ends_with(&diff));
    }
}
