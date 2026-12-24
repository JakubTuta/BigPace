//! The instructions a project gives its agents. Claude Code's own loading is switched off for
//! them (see docs/architecture.md), so the app reads the files by Claude Code's rules and passes
//! them on. Everything comes out of one commit, never out of a folder, where a task's code could
//! have changed a file or left a link to a secret.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context, Result};
use yaml_rust2::{Yaml, YamlLoader};

use crate::git::Repo;
use crate::models::Role;
use crate::settings::Settings;
use crate::task::Project;

const CLAUDE: [&str; 3] = ["CLAUDE.md", ".claude/CLAUDE.md", "CLAUDE.local.md"];
const AGENTS: [&str; 2] = ["AGENTS.md", ".claude/AGENTS.md"];
/// What a project wrote for people or for other tools: read where it has nothing for Claude.
const ELSEWHERE: [&str; 5] = [
    ".cursorrules",
    ".github/copilot-instructions.md",
    "CONTRIBUTING.md",
    ".github/CONTRIBUTING.md",
    "docs/CONTRIBUTING.md",
];
/// Cursor's rule files.
const CURSOR_RULES: &str = ".cursor/rules/";
/// The longest of those that is put in the prompt whole: they say much that isn't for agents.
const LONGEST_ELSEWHERE: usize = 20_000;
/// Folders of other people's code, whose instructions are not this project's.
const NOT_OURS: [&str; 3] = ["node_modules", "vendor", "third_party"];
/// How many imports deep a file is followed, as in Claude Code.
const IMPORT_HOPS: usize = 4;
/// How much text that applies to only a part of the project goes into the prompt. What is past it
/// is named instead, so that a large repository can't crowd out the task.
const PART_LIMIT: usize = 60_000;

/// What the project tells an agent in `role` at `commit`, if anything.
pub fn read(repo: &Repo, commit: &str, role: Role) -> Result<Option<String>> {
    let reader = Reader {
        repo,
        commit,
        files: repo.files(commit)?,
    };
    let mut files = Vec::new();
    for (folder, path) in find(&reader.files) {
        let Some(mut file) = reader.load(&path)? else {
            continue;
        };
        let mut globs = None;
        if rules_folder(&path).is_some() {
            let (body, only) = frontmatter(&file.text);
            (file.text, globs) = (body.to_string(), only);
        }
        files.push((scope(&folder, globs), file));
    }
    // What is for the whole project goes first, so that a file it imports isn't said only under a
    // part that imports it too.
    files.sort_by_key(|(scope, _)| scope.is_some());

    let (mut whole, mut parts, mut left_out) = (String::new(), String::new(), Vec::new());
    let mut seen = BTreeSet::new();
    // nothing for Claude at the top: what was written for others still says how code is written
    if !find(&reader.files)
        .iter()
        .any(|(folder, _)| folder.is_empty())
    {
        let mut elsewhere = String::new();
        for path in other_files(&reader.files) {
            let Some(mut file) = reader.load(&path)? else {
                continue;
            };
            let mut only = None;
            if path.starts_with(CURSOR_RULES) {
                let (body, globs) = cursor_rule(&file.text);
                (file.text, only) = (body.to_string(), globs);
            }
            if file.text.len() > LONGEST_ELSEWHERE {
                left_out.push(format!("- {}\n", file.path));
                continue;
            }
            // no imports: an @ there is as likely a person's name
            let scope = scope("", only);
            reader.add(
                &file,
                scope.as_deref(),
                None,
                IMPORT_HOPS,
                &mut seen,
                &mut elsewhere,
            )?;
        }
        if !elsewhere.is_empty() {
            whole.push_str(
                "\nThe project has no CLAUDE.md or AGENTS.md. What follows was written for people \
                 and for other tools: follow what it says about the code.\n",
            );
            whole.push_str(&elsewhere);
        }
    }
    for (scope, file) in files {
        let Some(scope) = scope else {
            reader.add(&file, None, None, 0, &mut seen, &mut whole)?;
            continue;
        };
        let before = seen.clone();
        let mut text = String::new();
        reader.add(&file, Some(&scope), None, 0, &mut seen, &mut text)?;
        if parts.len() + text.len() > PART_LIMIT {
            seen = before;
            left_out.push(format!("- {} ({scope})\n", file.path));
        } else {
            parts.push_str(&text);
        }
    }

    let mut text = whole;
    if !parts.is_empty() || !left_out.is_empty() {
        text.push_str("\nWhere a part below names a folder or files, it applies only there.\n");
        text.push_str(&parts);
    }
    if !left_out.is_empty() {
        // a review reads someone else's pull request: its folder is not to be taken at its word
        let and = match role {
            Role::Review => "",
            _ => ". Read the ones for what you work on",
        };
        text.push_str(&format!("\nNot included here for length{and}:\n"));
        text.extend(left_out);
    }
    Ok((!text.is_empty()).then_some(text))
}

/// What the person wrote in Big Pace for the agents of every project, and of this one.
pub fn own(settings: &Settings, project: &Project) -> Option<String> {
    let text: String = [
        ("For every project", &settings.instructions),
        ("For this project", &project.instructions),
    ]
    .into_iter()
    .filter(|(_, written)| !written.is_empty())
    .map(|(which, written)| format!("\n{which}:\n\n{written}\n"))
    .collect();
    (!text.is_empty()).then_some(text)
}

/// The instruction files of a commit, each with the folder it is for, the top one ("") first.
fn find(files: &BTreeMap<String, bool>) -> Vec<(String, String)> {
    // Claude Code reads AGENTS.md only in a project that has no CLAUDE.md at its top
    let agents = !CLAUDE.iter().any(|name| files.contains_key(*name));
    let folders: BTreeSet<&str> = files
        .keys()
        .filter_map(|path| folder_of(path))
        .filter(|folder| !folder.split('/').any(|part| NOT_OURS.contains(&part)))
        .collect();
    let mut found = Vec::new();
    for folder in folders {
        let at = |name: &&str| match folder {
            "" => name.to_string(),
            _ => format!("{folder}/{name}"),
        };
        let present = |names: &[&str]| -> Vec<String> {
            let paths = names.iter().map(at);
            paths.filter(|path| files.contains_key(path)).collect()
        };
        let mut own = present(&CLAUDE);
        if own.is_empty() && agents {
            own = present(&AGENTS);
        }
        let rules = files.keys().filter(|p| rules_folder(p) == Some(folder));
        own.extend(rules.cloned());
        found.extend(own.into_iter().map(|path| (folder.to_string(), path)));
    }
    found
}

/// The instruction files that are not for Claude, those at the top only.
fn other_files(files: &BTreeMap<String, bool>) -> Vec<String> {
    let named = ELSEWHERE.iter().filter(|path| files.contains_key(**path));
    let cursor = files
        .keys()
        .filter(|path| path.starts_with(CURSOR_RULES) && path.ends_with(".mdc"));
    named
        .map(|path| path.to_string())
        .chain(cursor.cloned())
        .collect()
}

/// A Cursor rule's text, and the files it is kept to. Its frontmatter is often not YAML, such
/// as `globs: *.ts`, so it is read line by line.
fn cursor_rule(content: &str) -> (&str, Option<String>) {
    let opened = content.strip_prefix("---\n");
    let Some(rest) = opened.or_else(|| content.strip_prefix("---\r\n")) else {
        return (content, None);
    };
    let (mut end, mut globs, mut always) = (0, None, false);
    for line in rest.split_inclusive('\n') {
        if line.trim_end() == "---" {
            let globs = globs.filter(|_| !always);
            return (&rest[end + line.len()..], globs);
        }
        end += line.len();
        if let Some(value) = line.strip_prefix("globs:") {
            let value = value.trim().trim_matches(['"', '\'', '[', ']']);
            globs = (!value.is_empty()).then(|| value.to_string());
        }
        always |= line.starts_with("alwaysApply:") && line.contains("true");
    }
    (content, None)
}

/// The folder whose instructions `path` is part of, if it is an instruction file.
fn folder_of(path: &str) -> Option<&str> {
    if let Some(folder) = rules_folder(path) {
        return Some(folder);
    }
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    match name {
        "CLAUDE.local.md" => Some(folder),
        "CLAUDE.md" | "AGENTS.md" => Some(match folder {
            ".claude" => "",
            _ => folder.strip_suffix("/.claude").unwrap_or(folder),
        }),
        _ => None,
    }
}

/// The folder a file under `.claude/rules/` is a rule of.
fn rules_folder(path: &str) -> Option<&str> {
    if !path.ends_with(".md") {
        None
    } else if path.starts_with(".claude/rules/") {
        Some("")
    } else {
        let parted = path.split_once("/.claude/rules/");
        parted.map(|(folder, _)| folder)
    }
}

/// What a file applies to, in words. Nothing where that is the whole project.
fn scope(folder: &str, globs: Option<String>) -> Option<String> {
    match (folder, globs) {
        ("", None) => None,
        ("", Some(globs)) => Some(format!("for files matching {globs}")),
        (folder, None) => Some(format!("for files under {folder}/")),
        (folder, Some(globs)) => Some(format!("for files under {folder}/ matching {globs}")),
    }
}

/// A file of the commit: the name it was found by, where its text is, and the text.
struct File {
    path: String,
    at: String,
    text: String,
}

struct Reader<'a> {
    repo: &'a Repo<'a>,
    commit: &'a str,
    /// Every file of the commit, and whether it is a link.
    files: BTreeMap<String, bool>,
}

impl Reader<'_> {
    fn blob(&self, path: &str) -> Result<String> {
        self.repo
            .show(self.commit, path)
            .with_context(|| format!("could not read {path} from the commit {}", self.commit))
    }

    /// The file `path` stands for, links in the commit followed. Nothing where that leads out of
    /// the repository or to no file, or where the file isn't text.
    fn load(&self, path: &str) -> Result<Option<File>> {
        let mut at = path.to_string();
        for _ in 0..8 {
            let Some(&link) = self.files.get(&at) else {
                break;
            };
            let text = self.blob(&at)?;
            if !link {
                return Ok((!text.contains('\0')).then(|| File {
                    path: path.to_string(),
                    at,
                    text,
                }));
            }
            let Some(next) = join(folder(&at), text.trim_end()) else {
                break;
            };
            at = next;
        }
        Ok(None)
    }

    /// Puts a file into `out`, and after it what the file imports.
    fn add(
        &self,
        file: &File,
        scope: Option<&str>,
        imported_by: Option<&str>,
        hops: usize,
        seen: &mut BTreeSet<String>,
        out: &mut String,
    ) -> Result<()> {
        // a CLAUDE.md that links to AGENTS.md, or a file imported twice, is said once
        if !seen.insert(file.at.clone()) {
            return Ok(());
        }
        let (shown, imports) = markdown(&file.text);
        let by = imported_by.map(|by| format!("imported by {by}"));
        let about: Vec<&str> = by.as_deref().into_iter().chain(scope).collect();
        let about = match about.is_empty() {
            true => String::new(),
            false => format!(" ({})", about.join(", ")),
        };
        out.push_str(&format!("\nContents of {}{about}:\n\n{shown}", file.path));
        if hops == IMPORT_HOPS {
            return Ok(());
        }
        for import in imports {
            // "see @docs/style.md." ends a sentence, it doesn't name a file ending in a dot
            let ended = import.trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
            let path = [import.as_str(), ended]
                .into_iter()
                .filter_map(|name| join(folder(&file.at), name))
                .find(|path| self.files.contains_key(path));
            if let Some(path) = path
                && let Some(next) = self.load(&path)?
            {
                self.add(&next, scope, Some(&file.path), hops + 1, seen, out)?;
            }
        }
        Ok(())
    }
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// `relative` as seen from `folder`, or nothing where it isn't inside the repository.
fn join(folder: &str, relative: &str) -> Option<String> {
    if relative.starts_with(['/', '~']) {
        return None;
    }
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// A rule file's text, and the files its frontmatter keeps it to.
fn frontmatter(content: &str) -> (&str, Option<String>) {
    let opened = content.strip_prefix("---\n");
    let Some(rest) = opened.or_else(|| content.strip_prefix("---\r\n")) else {
        return (content, None);
    };
    let mut end = 0;
    for line in rest.split_inclusive('\n') {
        if line.trim_end() != "---" {
            end += line.len();
            continue;
        }
        let yaml = YamlLoader::load_from_str(&rest[..end]).ok();
        let paths = yaml.as_ref().and_then(|all| all.first());
        let globs = match paths.map(|yaml| &yaml["paths"]) {
            Some(Yaml::String(one)) => Some(one.clone()),
            Some(Yaml::Array(all)) => {
                let all: Vec<&str> = all.iter().filter_map(Yaml::as_str).collect();
                (!all.is_empty()).then(|| all.join(", "))
            }
            _ => None,
        };
        return (&rest[end + line.len()..], globs);
    }
    (content, None)
}

/// A file as an agent gets it, without the maintainers' HTML comments, and the paths it imports
/// with `@`. What is in a code block or a code span is neither.
fn markdown(content: &str) -> (String, Vec<String>) {
    let (mut shown, mut imports) = (String::new(), Vec::new());
    // the ``` or ~~~ that opened the code block we are in
    let mut fence = "";
    let mut comment = false;
    for mut line in content.lines() {
        let mut cut = false;
        // only a comment that starts its line: one inside a sentence stays
        while fence.is_empty() && (comment || line.trim_start().starts_with("<!--")) {
            cut = true;
            match line.split_once("-->") {
                Some((_, rest)) => (comment, line) = (false, rest),
                None => {
                    (comment, line) = (true, "");
                    break;
                }
            }
        }
        if cut && line.trim().is_empty() {
            continue;
        }
        let start = line.trim_start();
        let run = |mark: char| start.len() - start.trim_start_matches(mark).len();
        if !fence.is_empty() {
            let closes = start.strip_prefix(fence).is_some_and(|rest| {
                rest.trim_start_matches(|c| fence.starts_with(c))
                    .trim()
                    .is_empty()
            });
            if closes {
                fence = "";
            }
        } else if let Some(mark) = ['`', '~']
            .into_iter()
            .find(|&mark| run(mark) >= 3 && (mark == '~' || !start[run(mark)..].contains('`')))
        {
            fence = &start[..run(mark)];
        } else {
            imports.extend(imports_on(line));
        }
        shown.push_str(line);
        shown.push('\n');
    }
    (shown, imports)
}

/// The `@path`s on a line, outside code spans. A space in a path is written `\ `.
fn imports_on(line: &str) -> Vec<String> {
    without_code_spans(line)
        .replace("\\ ", "\u{1}")
        .split_whitespace()
        .filter_map(|word| word.strip_prefix('@'))
        .map(|path| path.split('#').next().unwrap_or_default())
        .filter(|path| !path.is_empty())
        .map(|path| path.replace('\u{1}', " "))
        .collect()
}

fn without_code_spans(line: &str) -> String {
    let ticks = |text: &str| text.len() - text.trim_start_matches('`').len();
    let mut kept = String::new();
    let mut rest = line;
    while let Some(start) = rest.find('`') {
        let length = ticks(&rest[start..]);
        let after = &rest[start + length..];
        kept.push_str(&rest[..start]);
        // the span ends at the next run of as many backticks
        let mut at = 0;
        let end = loop {
            let Some(next) = after[at..].find('`') else {
                break None;
            };
            let run = ticks(&after[at + next..]);
            at += next + run;
            if run == length {
                break Some(at);
            }
        };
        match end {
            Some(end) => {
                kept.push(' ');
                rest = &after[end..];
            }
            None => {
                kept.push_str(&rest[start..start + length]);
                rest = after;
            }
        }
    }
    kept + rest
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::pipeline::tests::LocalSandbox;
    use crate::sandbox::Sandbox;

    /// What an agent is told in a repository that holds `files`, and `links` to other files.
    fn told(files: &[(&str, &str)], links: &[(&str, &str)]) -> String {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("t");
        fs::create_dir_all(&folder).unwrap();
        let sandbox = LocalSandbox::new(root.path().into());
        let git = |args: &[&str]| sandbox.git("t", args).unwrap();
        git(&["init", "-q"]);
        for (path, content) in files {
            let file = folder.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        git(&["add", "-A"]);
        // made in git alone: Windows may not let a test make a real link
        for (path, target) in links {
            fs::write(folder.join(".git/link"), target).unwrap();
            let blob = git(&["hash-object", "-w", "--no-filters", ".git/link"]);
            let entry = format!("120000,{},{path}", blob.trim());
            git(&["update-index", "--add", "--cacheinfo", &entry]);
        }
        let who = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        git(&[&who[..], &["commit", "-qm", "x", "--no-gpg-sign"]].concat());
        let repo = Repo {
            sandbox: &sandbox,
            task: "t".into(),
            keep_out: Vec::new(),
        };
        read(&repo, "HEAD", Role::Implementer)
            .unwrap()
            .unwrap_or_default()
    }

    #[test]
    fn what_was_written_for_others_is_read_where_there_is_nothing_for_claude() {
        let others: &[(&str, &str)] = &[
            (".cursorrules", "Prefer classes"),
            (".github/copilot-instructions.md", "Ask @alice"),
            ("CONTRIBUTING.md", "Two spaces"),
            (
                ".cursor/rules/ts.mdc",
                "---\nglobs: *.ts\nalwaysApply: false\n---\nNo any",
            ),
        ];
        let said = told(others, &[]);
        assert!(said.contains("has no CLAUDE.md or AGENTS.md"));
        assert!(said.contains("Contents of .cursorrules:\n\nPrefer classes"));
        assert!(said.contains("Contents of .github/copilot-instructions.md:\n\nAsk @alice"));
        assert!(said.contains("Contents of CONTRIBUTING.md:\n\nTwo spaces"));
        assert!(said.contains("Contents of .cursor/rules/ts.mdc (for files matching *.ts):"));
        assert!(said.contains("No any") && !said.contains("alwaysApply"));

        let mut with = others.to_vec();
        with.push(("CLAUDE.md", "Only this"));
        assert_eq!(told(&with, &[]), "\nContents of CLAUDE.md:\n\nOnly this\n");

        // one that is very long is named, not put in
        let long = "x".repeat(LONGEST_ELSEWHERE + 1);
        let said = told(&[("CONTRIBUTING.md", &long)], &[]);
        assert!(
            said.contains("- CONTRIBUTING.md\n") && said.len() < 1000,
            "{said}"
        );
    }

    #[test]
    fn agents_md_is_read_only_where_there_is_no_claude_md() {
        let alone = told(
            &[("AGENTS.md", "Use tabs"), ("web/AGENTS.md", "Use hooks")],
            &[],
        );
        assert!(
            alone.contains("Contents of AGENTS.md:\n\nUse tabs"),
            "{alone}"
        );
        assert!(
            alone.contains("web/AGENTS.md (for files under web/)"),
            "{alone}"
        );

        let both = told(
            &[
                (".claude/CLAUDE.md", "Use spaces"),
                ("AGENTS.md", "Use tabs"),
                ("web/AGENTS.md", "Use hooks"),
            ],
            &[],
        );
        assert!(both.contains("Use spaces"), "{both}");
        assert!(
            !both.contains("Use tabs") && !both.contains("Use hooks"),
            "{both}"
        );
        assert_eq!(told(&[("readme.md", "Hello")], &[]), "");
    }

    #[test]
    fn a_linked_file_is_followed_inside_the_repository_only() {
        let linked = told(&[("AGENTS.md", "Use tabs")], &[("CLAUDE.md", "AGENTS.md")]);
        assert_eq!(linked, "\nContents of CLAUDE.md:\n\nUse tabs\n");

        let out = told(&[("a.txt", "a")], &[("CLAUDE.md", "../outside.md")]);
        assert_eq!(out, "");
        let absolute = told(&[("a.txt", "a")], &[("CLAUDE.md", "/a.txt")]);
        assert_eq!(absolute, "");
    }

    #[test]
    fn imports_are_read_from_the_folder_of_the_file_that_names_them() {
        let said = told(
            &[
                (
                    "CLAUDE.md",
                    "Read @docs/one.md.\nNot `@code.md` or user@code.md or @nothing.\n\
                     ```\n@code.md\n```\nAlso @My\\ Notes.md and @AGENTS.md",
                ),
                ("docs/one.md", "One, then @two.md"),
                ("docs/two.md", "Two, then @three.md"),
                ("docs/three.md", "Three, then @four.md"),
                ("docs/four.md", "Four, then @five.md"),
                ("docs/five.md", "Too deep"),
                ("code.md", "Only mentioned"),
                ("My Notes.md", "Spaced out"),
                ("AGENTS.md", "Use tabs"),
            ],
            &[],
        );
        for part in ["One,", "Two,", "Three,", "Four,", "Spaced out", "Use tabs"] {
            assert!(said.contains(part), "{part}: {said}");
        }
        assert!(said.contains("Contents of docs/two.md (imported by docs/one.md):"));
        assert!(!said.contains("Too deep") && !said.contains("Only mentioned"));
    }

    #[test]
    fn what_is_for_a_part_of_the_project_says_which() {
        let said = told(
            &[
                ("CLAUDE.md", "Everywhere"),
                (".claude/rules/plain.md", "Always"),
                (
                    ".claude/rules/api/style.md",
                    "---\npaths:\n  - \"src/api/**\"\n  - \"*.proto\"\n---\nFor the API",
                ),
                ("web/CLAUDE.md", "In the web app, see @notes.md"),
                ("web/notes.md", "Web notes"),
                ("node_modules/x/CLAUDE.md", "Somebody else's"),
            ],
            &[],
        );
        assert!(said.contains("Contents of .claude/rules/plain.md:\n\nAlways"));
        assert!(
            said.contains("(for files matching src/api/**, *.proto):\n\nFor the API"),
            "{said}"
        );
        assert!(said.contains("Contents of web/CLAUDE.md (for files under web/):"));
        assert!(said.contains("(imported by web/CLAUDE.md, for files under web/)"));
        assert!(!said.contains("Somebody else's"), "{said}");
        // what is for all of it comes first
        assert!(said.find("Always") < said.find("For the API"));
    }

    #[test]
    fn a_file_the_whole_project_imports_is_not_kept_to_a_part() {
        let said = told(
            &[
                (
                    ".claude/rules/a.md",
                    "---\npaths: \"src/**\"\n---\nSee @../../style.md",
                ),
                (".claude/rules/b.md", "See @../../style.md"),
                ("style.md", "Short names"),
            ],
            &[],
        );
        assert!(
            said.contains("Contents of style.md (imported by .claude/rules/b.md):"),
            "{said}"
        );
        assert_eq!(said.matches("Short names").count(), 1);
    }

    #[test]
    fn past_the_limit_a_part_is_named_and_not_included() {
        let long = "x".repeat(PART_LIMIT);
        let said = told(
            &[
                ("CLAUDE.md", &long),
                ("a/CLAUDE.md", "Short"),
                ("b/CLAUDE.md", &long),
            ],
            &[],
        );
        // the top file is never left out
        assert!(said.len() > PART_LIMIT && said.len() < 2 * PART_LIMIT);
        assert!(said.contains("Short"));
        assert!(said.ends_with(
            "Read the ones for what you work on:\n- b/CLAUDE.md (for files under b/)\n"
        ));
    }

    #[test]
    fn a_maintainers_comment_is_left_out() {
        let (shown, imports) = markdown(
            "<!-- old: @old.md -->\nKeep <!-- this -->\n<!--\nUse tabs\n--> After\n\
             ~~~\n<!-- in code -->\n~~~",
        );
        assert_eq!(
            shown,
            "Keep <!-- this -->\n After\n~~~\n<!-- in code -->\n~~~\n"
        );
        assert!(imports.is_empty());
    }
}
