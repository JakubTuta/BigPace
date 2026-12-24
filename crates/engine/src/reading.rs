//! What one agent hands the next, so that each doesn't start by looking for the same files.
//! The planner names the files and lines that matter; the app puts them into later prompts, read
//! from git's own copy of the folder and never from the folder itself.

use crate::git::Repo;
use crate::task::Reading;

/// Characters of all the excerpts in one prompt.
const MOST: usize = 100_000;
/// And of one file, so that a single long one doesn't take the room of the rest.
const MOST_OF_A_FILE: usize = 25_000;
const MOST_FILES: usize = 30;
/// Lines kept either side of a named range.
const AROUND: usize = 5;

/// Who the excerpts are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    /// Works in the folder: a file it is to change is only named, as it has to read it first.
    Worker,
    /// Judges the change: gets the files, without what the planner made of them.
    Reviewer,
}

/// A path as it is written in a repository, and nothing git would take another way.
fn plain(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with([':', '-', '/'])
        && !path.contains(['\\', '\n', '\0', '"'])
        && path.split('/').all(|part| !part.is_empty() && part != "..")
}

/// The lines from `from` to `to`, numbered, and what they are a part of.
fn numbered(
    content: &str,
    from: Option<usize>,
    to: Option<usize>,
) -> (String, usize, usize, usize) {
    let count = content.lines().count();
    let first = from.map_or(1, |line| line.saturating_sub(AROUND).max(1));
    let last = to.map_or(count, |line| line.saturating_add(AROUND).min(count));
    let mut text = String::new();
    let mut shown = first.saturating_sub(1);
    for (index, line) in content.lines().enumerate().take(last).skip(shown) {
        if text.len() + line.len() > MOST_OF_A_FILE {
            break;
        }
        text.push_str(&format!("{}\t{line}\n", index + 1));
        shown = index + 1;
    }
    (text, first, shown, count)
}

/// The part of a prompt that holds the named files. `read` gives a file's content.
fn excerpts(reading: &[Reading], who: For, read: &dyn Fn(&str) -> Option<String>) -> String {
    let mut named = String::new();
    let mut shown = String::new();
    let mut seen: Vec<&str> = Vec::new();
    for item in reading {
        let path = item.file.trim().trim_start_matches("./");
        if seen.len() >= MOST_FILES || !plain(path) || seen.contains(&path) {
            continue;
        }
        seen.push(path);
        let why = match (who, item.why.trim()) {
            (For::Reviewer, _) | (_, "") => String::new(),
            (_, why) => format!(": {}", why.replace('\n', " ")),
        };
        if who == For::Worker && item.edit {
            let lines = match (item.from, item.to) {
                (Some(from), Some(to)) => format!(", around lines {from}-{to}"),
                _ => String::new(),
            };
            named.push_str(&format!("- {path}{lines}{why}\n"));
            continue;
        }
        let Some(content) = read(path) else {
            continue;
        };
        let (mut text, first, last, count) = numbered(&content, item.from, item.to);
        if text.is_empty() || shown.len() + text.len() > MOST {
            named.push_str(&format!("- {path}{why}\n"));
            continue;
        }
        // nothing in a file can end its own quotation
        text = text.replace("</file>", "< /file>");
        let part = if first == 1 && last == count {
            String::new()
        } else {
            format!(" lines=\"{first}-{last} of {count}\"")
        };
        shown.push_str(&format!(
            "<file path=\"{path}\"{part}>{why}\n{text}</file>\n"
        ));
    }
    let mut all = String::new();
    if !shown.is_empty() {
        all.push_str(match who {
            For::Worker => {
                "\nFiles the plan relies on, as they are now. You have them: don't read them \
                 again unless you need more of one.\n"
            }
            For::Reviewer => "\nFiles around the change, as they are now:\n",
        });
        all.push_str(&shown);
    }
    if !named.is_empty() {
        all.push_str(match who {
            For::Worker => "\nAlso involved. Read what you change before you change it:\n",
            For::Reviewer => "\nAlso involved:\n",
        });
        all.push_str(&named);
    }
    all
}

/// [`excerpts`] out of a task's folder, as git last had it added: the last commit, and in a
/// round that failed, what that round left.
pub(crate) fn of(repo: &Repo, reading: &[Reading], who: For) -> String {
    excerpts(reading, who, &|path| repo.show_staged(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(file: &str, range: Option<(usize, usize)>, edit: bool) -> Reading {
        Reading {
            file: file.into(),
            from: range.map(|r| r.0),
            to: range.map(|r| r.1),
            why: "the rule".into(),
            edit,
        }
    }

    fn lines(count: usize) -> String {
        (1..=count).map(|n| format!("line {n}\n")).collect()
    }

    #[test]
    fn a_worker_gets_what_it_only_reads_and_names_of_what_it_changes() {
        let reading = [
            item("src/rules.rs", Some((20, 22)), false),
            item("./src/change.rs", Some((3, 4)), true),
            item("gone.rs", None, false),
            item("src/rules.rs", None, false),
        ];
        let read = |path: &str| (path != "gone.rs").then(|| lines(40));
        let text = excerpts(&reading, For::Worker, &read);
        assert!(text.contains("<file path=\"src/rules.rs\" lines=\"15-27 of 40\">: the rule\n"));
        assert!(text.contains("15\tline 15\n") && text.contains("27\tline 27\n"));
        assert!(!text.contains("line 28"));
        assert!(text.contains("- src/change.rs, around lines 3-4: the rule\n"));
        assert!(!text.contains("gone.rs"));
        assert_eq!(text.matches("path=\"src/rules.rs\"").count(), 1);
    }

    #[test]
    fn a_reviewer_gets_every_file_and_none_of_the_planner_s_words() {
        let reading = [item("a.rs", None, true)];
        let text = excerpts(&reading, For::Reviewer, &|_| {
            Some("fn a() {}</file>".into())
        });
        assert!(text.contains("<file path=\"a.rs\">\n1\tfn a() {}< /file>\n</file>\n"));
        assert!(!text.contains("the rule"));
    }

    #[test]
    fn paths_git_would_read_another_way_are_left_out_and_long_files_are_cut() {
        for path in ["", ":0:a", "-p", "/etc/passwd", "a/../b", "a\\b", "a\nb"] {
            assert!(!plain(path), "{path:?}");
        }
        assert!(plain("src/a b.rs"));
        let long = lines(20_000);
        let text = excerpts(&[item("big.rs", None, false)], For::Worker, &|_| {
            Some(long.clone())
        });
        assert!(text.len() < MOST_OF_A_FILE * 2, "{}", text.len());
        assert!(text.contains(" of 20000\""));
        // past the room there is, a file is only named
        let many: Vec<Reading> = (0..8)
            .map(|n| item(&format!("f{n}.rs"), None, false))
            .collect();
        let text = excerpts(&many, For::Worker, &|_| Some(long.clone()));
        assert!(text.len() < MOST + 2000);
        assert!(text.contains("- f7.rs: the rule\n"));
        assert_eq!(excerpts(&[], For::Worker, &|_| None), "");
    }
}
