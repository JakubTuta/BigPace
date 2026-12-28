//! Rules and skills the person keeps in Big Pace, outside any project. Each says when agents
//! read it, at which steps and for which projects. An imported one is a copy: what its author
//! changes later never reaches the agents.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use yaml_rust2::YamlLoader;

use crate::github;
use crate::guidelines;
use crate::models::Role;
use crate::skills::Skill;
use crate::store::Store;
use crate::task::Project;

/// Every agent reads these on every run, so together they are kept short: in characters.
pub const ALWAYS_LIMIT: usize = 8_000;
const MOST_RULES: usize = 40;
const LONGEST_NAME: usize = 60;
const LONGEST_DESCRIPTION: usize = 300;
const LONGEST_TEXT: usize = 40_000;
const MOST_FILES: usize = 30;
/// What may come with an imported skill. Anything else, scripts above all, is left behind.
const TAKEN: [&str; 8] = [
    "md", "markdown", "txt", "json", "yaml", "yml", "toml", "csv",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    /// In the prompt of every run it is for.
    #[default]
    Always,
    /// Agents see its name and description, and open it if it fits their work.
    Fits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Planning,
    /// Writing the tests and the code.
    Writing,
    Review,
    Chat,
    /// The message copied for Claude Code.
    ClaudeCode,
}

impl Step {
    /// The step an agent in `role` is at; none for the ones no rule is for.
    pub fn of(role: Role) -> Option<Step> {
        match role {
            Role::Planner => Some(Step::Planning),
            Role::Tester | Role::Implementer => Some(Step::Writing),
            Role::Reviewer | Role::Review => Some(Step::Review),
            Role::Chat => Some(Step::Chat),
            Role::Setup | Role::Scout | Role::Notes | Role::Memory | Role::Founder => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rule {
    /// 0 until it is saved.
    pub id: u64,
    pub name: String,
    /// What it is for, in a line: what agents choose it by.
    pub description: String,
    pub text: String,
    pub on: bool,
    pub when: When,
    pub steps: Vec<Step>,
    /// The projects it is for; none for all of them.
    pub projects: Vec<String>,
    /// The other files of an imported skill, by their path inside its folder.
    pub files: BTreeMap<String, String>,
    /// Where it was taken from.
    pub source: Option<String>,
}

impl Rule {
    fn is_for(&self, step: Step, project: &str) -> bool {
        self.on
            && self.steps.contains(&step)
            && (self.projects.is_empty() || self.projects.iter().any(|name| name == project))
    }
}

/// How much of [`ALWAYS_LIMIT`] the rules take.
pub fn always_length(rules: &[Rule]) -> usize {
    rules
        .iter()
        .filter(|rule| rule.on && rule.when == When::Always)
        .map(|rule| rule.text.chars().count())
        .sum()
}

/// Everything the person wrote or chose that is read at `step`, to go into the instructions.
/// Without a step, only their own instructions.
pub fn told(store: &Store, project: &Project, step: Option<Step>) -> Result<Option<String>> {
    let mut text = guidelines::own(&store.settings()?, project).unwrap_or_default();
    if let Some(step) = step {
        let rules = store.rules()?;
        let always = rules
            .iter()
            .filter(|rule| rule.when == When::Always && rule.is_for(step, &project.name));
        for (index, rule) in always.enumerate() {
            if index == 0 {
                text.push_str("\nRules they chose:\n");
            }
            text.push_str(&format!("\n## {}\n\n{}\n", rule.name, rule.text.trim()));
        }
    }
    Ok((!text.is_empty()).then_some(text))
}

/// The rules an agent may open at `step` where they fit its work.
pub fn fitting(store: &Store, project: &Project, step: Option<Step>) -> Result<Vec<Skill>> {
    let Some(step) = step else {
        return Ok(Vec::new());
    };
    Ok(store
        .rules()?
        .into_iter()
        .filter(|rule| rule.when == When::Fits && rule.is_for(step, &project.name))
        .map(|rule| Skill::new(rule.name, rule.description, rule.text, rule.files))
        .collect())
}

/// Checks a new or changed rule and saves it.
pub fn save(store: &Store, mut rule: Rule) -> Result<Rule> {
    rule.name = rule.name.split_whitespace().collect::<Vec<_>>().join(" ");
    let words: Vec<&str> = rule.description.split_whitespace().collect();
    rule.description = words.join(" ");
    rule.text = rule.text.trim().to_string();
    ensure!(
        (1..=LONGEST_NAME).contains(&rule.name.chars().count()),
        "Give it a name of up to {LONGEST_NAME} characters."
    );
    ensure!(!rule.text.is_empty(), "Write what it says.");
    ensure!(
        rule.text.chars().count() <= LONGEST_TEXT,
        "It is longer than {LONGEST_TEXT} characters."
    );
    ensure!(
        rule.description.chars().count() <= LONGEST_DESCRIPTION,
        "The description is longer than {LONGEST_DESCRIPTION} characters."
    );
    ensure!(
        rule.when == When::Always || !rule.description.is_empty(),
        "Say what it is for: agents choose it by that."
    );
    ensure!(!rule.steps.is_empty(), "Choose what it is for.");

    let mut rules = store.rules()?;
    let same = |other: &Rule| other.id != rule.id && other.name.eq_ignore_ascii_case(&rule.name);
    ensure!(
        !rules.iter().any(same),
        "There is one of that name already."
    );
    if rule.id == 0 {
        ensure!(
            rules.len() < MOST_RULES,
            "There can be {MOST_RULES} at most."
        );
    }
    rules.retain(|other| other.id != rule.id);
    rules.push(rule.clone());
    let length = always_length(&rules);
    ensure!(
        length <= ALWAYS_LIMIT || rule.when != When::Always || !rule.on,
        "The rules that are always read would be {length} characters, and {ALWAYS_LIMIT} is the \
         most. Shorten one, or have this one read only when it fits."
    );
    store.save_rule(&mut rule)?;
    Ok(rule)
}

/// What the Rules and skills page shows.
#[derive(Debug, Serialize)]
pub struct Page {
    pub rules: Vec<Rule>,
    /// The ones to add that aren't there yet.
    pub suggestions: Vec<Rule>,
    /// How much the rules that are always read take, of `always_limit` characters.
    pub always_length: usize,
    pub always_limit: usize,
    /// The names of the projects a rule can be for.
    pub projects: Vec<String>,
}

pub fn page(store: &Store) -> Result<Page> {
    let rules = store.rules()?;
    let mut suggestions = suggestions();
    suggestions.retain(|suggested| {
        !rules.iter().any(|rule| {
            rule.name.eq_ignore_ascii_case(&suggested.name)
                || (suggested.source.is_some() && rule.source == suggested.source)
        })
    });
    Ok(Page {
        always_length: always_length(&rules),
        always_limit: ALWAYS_LIMIT,
        projects: store.projects()?.into_iter().map(|one| one.name).collect(),
        rules,
        suggestions,
    })
}

/// A few that have been useful, to add with a press. A link is read when it is chosen.
pub fn suggestions() -> Vec<Rule> {
    let rule = |name: &str, description: &str, text: &str, steps: &[Step]| Rule {
        name: name.into(),
        description: description.into(),
        text: text.into(),
        on: true,
        steps: steps.to_vec(),
        ..Rule::default()
    };
    use Step::{Chat, ClaudeCode, Planning, Review, Writing};
    vec![
        rule(
            "Find the cause before fixing a bug",
            "For bug fixes: reproduce it, name the cause, then fix",
            "When the task fixes something broken: reproduce it first, and say what causes it \
             before you change anything. Fix the cause, not what shows of it, and add a test that \
             fails without the fix. When the task is not a bug fix, this doesn't apply.",
            &[Planning, Writing, ClaudeCode],
        ),
        rule(
            "Short answers",
            "Answers without preamble or recap",
            "Answer in as few words as carry the meaning: no preamble, no repeating the \
             question, no summary of what you are about to do or have just done. Keep code, \
             names, commands and error messages exact.",
            &[Chat, ClaudeCode],
        ),
        Rule {
            name: "Frontend design".into(),
            description: "Anthropic's skill for screens that don't look templated".into(),
            when: When::Fits,
            on: true,
            steps: vec![Planning, Writing, Review, Chat, ClaudeCode],
            source: Some(
                "https://github.com/anthropics/skills/tree/main/skills/frontend-design".into(),
            ),
            ..Rule::default()
        },
    ]
}

/// Where a skill is read from.
pub trait Source {
    /// The names in a folder of it ("" is its own), each with whether it is a folder.
    fn list(&self, folder: &str) -> Result<Vec<(String, bool)>>;
    fn read(&self, file: &str) -> Result<String>;
}

/// A folder on this computer.
pub struct Folder<'a>(pub &'a Path);

impl Source for Folder<'_> {
    fn list(&self, folder: &str) -> Result<Vec<(String, bool)>> {
        let path = self.0.join(folder);
        let mut found = Vec::new();
        for entry in fs::read_dir(&path).with_context(|| format!("{}", path.display()))? {
            let entry = entry?;
            let kind = entry.file_type()?;
            // a link could lead anywhere
            if let Some(name) = entry.file_name().to_str()
                && !kind.is_symlink()
            {
                found.push((name.to_string(), kind.is_dir()));
            }
        }
        found.sort();
        Ok(found)
    }

    fn read(&self, file: &str) -> Result<String> {
        fs::read_to_string(self.0.join(file)).with_context(|| format!("could not read {file}"))
    }
}

/// The folder on GitHub a link points at.
struct OnGitHub<'a>(&'a Link);

impl OnGitHub<'_> {
    fn path(&self, below: &str) -> String {
        let parts = [self.0.folder.as_str(), below];
        let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
        parts.join("/")
    }
}

impl Source for OnGitHub<'_> {
    fn list(&self, folder: &str) -> Result<Vec<(String, bool)>> {
        let path = self.path(folder);
        let listed = github::contents(&self.0.repo, &self.0.version, &path, false)?;
        let listed: Value = serde_json::from_str(&listed)?;
        let entries = listed.as_array().context("that is not a folder")?;
        Ok(entries
            .iter()
            // anything else is a link or another repository
            .filter(|entry| entry["type"] == "file" || entry["type"] == "dir")
            .filter_map(|entry| Some((entry["name"].as_str()?.into(), entry["type"] == "dir")))
            .collect())
    }

    fn read(&self, file: &str) -> Result<String> {
        github::contents(&self.0.repo, &self.0.version, &self.path(file), true)
    }
}

/// Reads the skill at `from`: a folder or a Markdown file on this computer, or a link to one
/// on GitHub.
pub fn read_skill(from: &str) -> Result<Imported> {
    let from = from.trim().trim_matches('"');
    ensure!(!from.is_empty(), "give a folder or a link");
    if from.starts_with("http") {
        let link = link(from)?;
        return import(&OnGitHub(&link), link.file.as_deref(), from);
    }
    let path = Path::new(from);
    if !path.is_file() {
        return import(&Folder(path), None, from);
    }
    let name = path.file_name().and_then(|name| name.to_str());
    let name = name.context("that file can't be read")?;
    ensure!(name.ends_with(".md"), "{name} is not a Markdown file");
    let folder = path.parent().context("that file can't be read")?;
    // a skill's SKILL.md means the whole skill
    let only = (name != "SKILL.md").then_some(name);
    import(&Folder(folder), only, from)
}

/// A skill as it was read, not yet saved.
#[derive(Debug, Serialize)]
pub struct Imported {
    pub rule: Rule,
    /// The files that did not come with it.
    pub left_out: Vec<String>,
}

/// Reads the skill in `source`: its SKILL.md, or the one file named `only`, and what comes
/// with it.
pub fn import(source: &dyn Source, only: Option<&str>, from: &str) -> Result<Imported> {
    let main = only.unwrap_or("SKILL.md");
    let content = source
        .read(main)
        .with_context(|| format!("there is no {main} there"))?;
    let (frontmatter, body) = guidelines::split_frontmatter(&content);
    let yaml = frontmatter.and_then(|text| YamlLoader::load_from_str(text).ok());
    let field = |name: &str| {
        let value = &yaml.as_ref()?.first()?[name];
        value.as_str().map(str::to_string)
    };
    let fallback = || {
        let folder = from.trim_end_matches(['/', '\\']);
        let last = folder.rsplit(['/', '\\']).next().unwrap_or(folder);
        last.trim_end_matches(".md").to_string()
    };
    let described = field("description").unwrap_or_default();
    let words: Vec<&str> = described.split_whitespace().collect();
    let mut rule = Rule {
        name: field("name")
            .unwrap_or_else(fallback)
            .chars()
            .take(LONGEST_NAME)
            .collect(),
        description: words.join(" ").chars().take(LONGEST_DESCRIPTION).collect(),
        text: body.trim().to_string(),
        on: true,
        when: When::Fits,
        steps: vec![
            Step::Planning,
            Step::Writing,
            Step::Review,
            Step::Chat,
            Step::ClaudeCode,
        ],
        source: Some(from.to_string()),
        ..Rule::default()
    };
    ensure!(!rule.text.is_empty(), "{main} says nothing");
    ensure!(
        rule.text.chars().count() <= LONGEST_TEXT,
        "{main} is longer than {LONGEST_TEXT} characters"
    );

    let mut left_out = Vec::new();
    if only.is_none() {
        let mut folders = vec![String::new()];
        while let Some(folder) = folders.pop() {
            for (name, is_folder) in source.list(&folder)? {
                let path = match folder.as_str() {
                    "" => name.clone(),
                    _ => format!("{folder}/{name}"),
                };
                if name.starts_with('.') || path == main {
                    continue;
                }
                if is_folder {
                    // a skill is not deep; past this it is something else
                    match path.matches('/').count() {
                        0 => folders.push(path),
                        _ => left_out.push(path),
                    }
                    continue;
                }
                let taken = Path::new(&name)
                    .extension()
                    .and_then(|end| end.to_str())
                    .is_some_and(|end| TAKEN.contains(&end.to_ascii_lowercase().as_str()));
                let text = (taken && rule.files.len() < MOST_FILES)
                    .then(|| source.read(&path).ok())
                    .flatten()
                    .filter(|text| text.chars().count() <= LONGEST_TEXT);
                match text {
                    Some(text) => {
                        rule.files.insert(path, text);
                    }
                    None => left_out.push(path),
                }
            }
        }
    }
    left_out.sort();
    Ok(Imported { rule, left_out })
}

/// The repository, version and path a link on GitHub points at.
#[derive(Debug, PartialEq, Eq)]
pub struct Link {
    pub repo: String,
    pub version: String,
    /// The folder of the skill, "" for the top one.
    pub folder: String,
    /// The one file the link names, if it isn't a SKILL.md.
    pub file: Option<String>,
}

/// Reads a link to a folder or a file on GitHub.
pub fn link(address: &str) -> Result<Link> {
    let rest = address
        .trim()
        .trim_end_matches('/')
        .strip_prefix("https://github.com/")
        .context("give a folder, or a link that starts with https://github.com/")?;
    let parts: Vec<&str> = rest.split('/').collect();
    let plain = |part: &&str| {
        !part.is_empty()
            && *part != "."
            && *part != ".."
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._- ".contains(c))
    };
    ensure!(parts.iter().all(plain), "that link can't be read");
    let (kind, version, path): (&str, &str, &[&str]) = match parts.as_slice() {
        [_, _] => ("tree", "HEAD", &[]),
        [_, _, kind @ ("tree" | "blob"), version, path @ ..] => (kind, version, path),
        _ => bail!("link to the folder of the skill, or to its SKILL.md"),
    };
    let repo = format!("{}/{}", parts[0], parts[1]);
    let mut path = path.to_vec();
    let mut file = None;
    if kind == "blob" {
        let name = path.pop().context("the link names no file")?;
        if name != "SKILL.md" {
            ensure!(name.ends_with(".md"), "{name} is not a Markdown file");
            file = Some(name.to_string());
        }
    }
    Ok(Link {
        repo,
        version: version.to_string(),
        folder: path.join("/"),
        file,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Store;

    fn store() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        (folder, store)
    }

    fn rule(name: &str, when: When, steps: &[Step]) -> Rule {
        Rule {
            name: name.into(),
            description: format!("what {name} is for"),
            text: format!("the text of {name}"),
            on: true,
            when,
            steps: steps.to_vec(),
            ..Rule::default()
        }
    }

    #[test]
    fn a_rule_reaches_only_its_steps_and_projects() {
        let (_folder, store) = store();
        save(&store, rule("everywhere", When::Always, &[Step::Writing])).unwrap();
        let mut there = rule("there", When::Always, &[Step::Writing]);
        there.projects = vec!["other".into()];
        save(&store, there).unwrap();
        let mut off = rule("off", When::Always, &[Step::Writing]);
        off.on = false;
        save(&store, off).unwrap();
        save(&store, rule("asked", When::Fits, &[Step::Review])).unwrap();

        let project = Project::example("demo");
        let writing = told(&store, &project, Some(Step::Writing))
            .unwrap()
            .unwrap();
        assert!(
            writing.contains("## everywhere\n\nthe text of everywhere"),
            "{writing}"
        );
        assert!(
            !writing.contains("there") && !writing.contains("off"),
            "{writing}"
        );
        assert_eq!(told(&store, &project, Some(Step::Review)).unwrap(), None);
        assert_eq!(told(&store, &project, None).unwrap(), None);
        let asked: Vec<String> = fitting(&store, &project, Some(Step::Review))
            .unwrap()
            .into_iter()
            .map(|skill| skill.name)
            .collect();
        assert_eq!(asked, ["asked"]);
        assert!(
            fitting(&store, &project, Some(Step::Writing))
                .unwrap()
                .is_empty()
        );
        assert_eq!(Step::of(Role::Tester), Some(Step::Writing));
        assert_eq!(Step::of(Role::Setup), None);
    }

    #[test]
    fn what_is_always_read_is_kept_short_and_names_are_not_used_twice() {
        let (_folder, store) = store();
        let mut long = rule("long", When::Always, &[Step::Writing]);
        long.text = "a".repeat(ALWAYS_LIMIT);
        let long = save(&store, long).unwrap();
        let more = rule("more", When::Always, &[Step::Chat]);
        let error = save(&store, more.clone()).unwrap_err().to_string();
        assert!(error.contains("is the most"), "{error}");
        // read only when it fits, or switched off, it costs nothing
        save(
            &store,
            Rule {
                when: When::Fits,
                ..more
            },
        )
        .unwrap();
        // the long one can still be changed and switched off
        save(
            &store,
            Rule {
                on: false,
                ..long.clone()
            },
        )
        .unwrap();
        let twice = save(&store, rule("LONG", When::Fits, &[Step::Chat])).unwrap_err();
        assert!(twice.to_string().contains("already"));
        assert_eq!(store.rules().unwrap().len(), 2);
        store.delete_rule(long.id).unwrap();
        assert_eq!(store.rules().unwrap().len(), 1);
    }

    #[test]
    fn the_suggestions_can_be_saved() {
        let (_folder, store) = store();
        for mut suggestion in suggestions() {
            // the one from a link gets its text when it is chosen
            if suggestion.source.is_some() {
                assert!(link(suggestion.source.as_deref().unwrap()).is_ok());
                suggestion.text = "read".into();
            }
            save(&store, suggestion).unwrap();
        }
        assert!(always_length(&store.rules().unwrap()) < ALWAYS_LIMIT / 4);
    }

    #[test]
    fn a_skill_is_copied_without_its_scripts() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write(
            "SKILL.md",
            "---\nname: pages\ndescription: How a\n  page is made\n---\nDo it so.\n",
        );
        write("template.md", "a page");
        write("examples/one.json", "{}");
        write("scripts/build.py", "print()");
        write("run.sh", "rm -rf /");

        let imported = import(&Folder(folder.path()), None, "C:/skills/pages").unwrap();
        assert_eq!(imported.rule.name, "pages");
        assert_eq!(imported.rule.description, "How a page is made");
        assert_eq!(imported.rule.text, "Do it so.");
        assert_eq!(imported.rule.when, When::Fits);
        let kept: Vec<&str> = imported.rule.files.keys().map(String::as_str).collect();
        assert_eq!(kept, ["examples/one.json", "template.md"]);
        assert_eq!(imported.left_out, ["run.sh", "scripts/build.py"]);

        let one = import(&Folder(folder.path()), Some("template.md"), "x/template.md").unwrap();
        assert_eq!(
            (one.rule.name.as_str(), one.rule.files.len()),
            ("template", 0)
        );
        assert!(import(&Folder(&folder.path().join("scripts")), None, "x").is_err());
    }

    #[test]
    fn a_link_to_a_skill_is_read_and_nothing_else() {
        let found = |repo: &str, version: &str, folder: &str, file: Option<&str>| Link {
            repo: repo.into(),
            version: version.into(),
            folder: folder.into(),
            file: file.map(String::from),
        };
        let read = |address: &str| link(address).unwrap();
        assert_eq!(
            read("https://github.com/a/b/tree/main/skills/x/"),
            found("a/b", "main", "skills/x", None)
        );
        assert_eq!(
            read("https://github.com/a/b/blob/main/skills/x/SKILL.md"),
            found("a/b", "main", "skills/x", None)
        );
        assert_eq!(
            read("https://github.com/a/b/blob/v1/notes.md"),
            found("a/b", "v1", "", Some("notes.md"))
        );
        assert_eq!(
            read("https://github.com/a/b"),
            found("a/b", "HEAD", "", None)
        );
        for no in [
            "https://example.com/a/b",
            "https://github.com/a/b/tree/main/../../x",
            "https://github.com/a/b/blob/main/run.sh",
            "https://github.com/a/b/tree/main/x?ref=other",
            "https://github.com/a/b/pulls",
        ] {
            assert!(link(no).is_err(), "{no}");
        }
    }

    #[test]
    fn a_skill_is_read_from_a_folder_or_from_the_one_file_named() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("SKILL.md"), "the whole skill").unwrap();
        fs::write(folder.path().join("extra.md"), "more").unwrap();
        fs::write(folder.path().join("run.sh"), "true").unwrap();
        let read = |name: &str| {
            let path = folder.path().join(name);
            read_skill(&format!("\"{}\"", path.display())).unwrap()
        };

        for whole in ["", "SKILL.md"] {
            let skill = read(whole);
            assert_eq!(skill.rule.text, "the whole skill");
            assert_eq!(skill.rule.files.keys().collect::<Vec<_>>(), ["extra.md"]);
            assert_eq!(skill.left_out, ["run.sh"]);
        }
        let one = read("extra.md");
        assert_eq!(one.rule.text, "more");
        assert!(one.rule.files.is_empty());
    }

    #[test]
    #[ignore = "needs gh signed in and the network"]
    fn the_suggested_skill_can_be_read_from_github() {
        let suggested = suggestions()
            .into_iter()
            .find_map(|rule| rule.source)
            .unwrap();
        let skill = read_skill(&suggested).unwrap();
        assert_eq!(skill.rule.name, "frontend-design");
        assert!(!skill.rule.text.is_empty());
    }

    #[test]
    fn a_suggestion_already_added_is_not_offered_again() {
        let (_folder, store) = store();
        let offered = |store: &Store| -> Vec<String> {
            let suggested = page(store).unwrap().suggestions;
            suggested.into_iter().map(|rule| rule.name).collect()
        };
        let [cause, short, design] = <[Rule; 3]>::try_from(suggestions()).unwrap();
        assert_eq!(offered(&store).len(), 3);

        save(&store, cause).unwrap();
        // a skill that was read takes its own name: it is known by where it came from
        let read = Rule {
            name: "frontend-design".into(),
            description: "screens".into(),
            text: "do it well".into(),
            ..design
        };
        save(&store, read).unwrap();
        assert_eq!(offered(&store), [short.name]);
        assert!(page(&store).unwrap().always_length > 0);
    }
}
