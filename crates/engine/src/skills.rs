//! The project's skills and commands: the step-by-step instructions it keeps under `.claude/`
//! for Claude Code. An agent launched as ours are loads none of them, so the app lists them and
//! opens one when it is asked for, out of a commit like the other instructions.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Result;
use serde_json::{Value, json};
use yaml_rust2::{Yaml, YamlLoader};

use crate::git::Repo;
use crate::guidelines::{self, NOT_OURS, Reader};
use crate::mcp::{self, Reply, Tools};

/// The name agents see the tool under.
pub const SERVER: &str = "skills";
const OPEN: &str = "open";
/// More would crowd out the task, and each file takes a moment to read.
const MOST_SKILLS: usize = 40;
const MOST_FILES: usize = 60;
const LONGEST_FILE: usize = 40_000;
const LONGEST_DESCRIPTION: usize = 300;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    /// What it is for, and where in the project, in a line.
    pub description: String,
    /// The folder of a skill, from the top of the repository. A command has none.
    folder: Option<String>,
    text: String,
    /// The other files of its folder, by their path inside it.
    files: BTreeMap<String, String>,
}

impl Skill {
    /// One that is not of the project: the person keeps it in the app.
    pub fn new(
        name: String,
        description: String,
        text: String,
        files: BTreeMap<String, String>,
    ) -> Self {
        Self {
            name,
            description,
            folder: None,
            text: shortened(text),
            files,
        }
    }
}

impl Skill {
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Where a file of `.claude/` is: the folder of the project it is for, and its path under
/// `.claude/<kind>/`.
fn under<'a>(path: &'a str, kind: &str) -> Option<(&'a str, &'a str)> {
    let marker = format!(".claude/{kind}/");
    let at = path.find(&marker)?;
    let (folder, rest) = (&path[..at], &path[at + marker.len()..]);
    let folder = match folder {
        "" => "",
        folder => folder.strip_suffix('/')?,
    };
    let ours = !folder.split('/').any(|part| NOT_OURS.contains(&part));
    ours.then_some((folder, rest))
}

/// The skills and commands of `commit`.
pub fn read(repo: &Repo, commit: &str) -> Result<Vec<Skill>> {
    let reader = Reader::new(repo, commit)?;
    // the name it goes by, the project folder it is for, its file, and a skill's own folder
    let mut found = Vec::new();
    for path in reader.paths() {
        if let Some((folder, rest)) = under(path, "skills") {
            if let Some((name, "SKILL.md")) = rest.split_once('/') {
                let own = path.strip_suffix("/SKILL.md").map(String::from);
                found.push((name.to_string(), folder, path.to_string(), own));
            }
        } else if let Some((folder, rest)) = under(path, "commands")
            && let Some(name) = rest.strip_suffix(".md")
        {
            found.push((name.replace('/', ":"), folder, path.to_string(), None));
        }
    }

    // skills first: they win a name a command has too, and aren't the ones left out
    found.sort_by_key(|(.., own)| own.is_none());
    let mut skills = Vec::new();
    let mut names = BTreeSet::new();
    let mut files_left = MOST_FILES;
    for (name, folder, path, own) in found {
        if skills.len() == MOST_SKILLS {
            break;
        }
        let Some(content) = reader.text(&path)? else {
            continue;
        };
        let (frontmatter, body) = guidelines::split_frontmatter(&content);
        let yaml = frontmatter.and_then(|text| YamlLoader::load_from_str(text).ok());
        let field = |name: &str| {
            let value = &yaml.as_ref()?.first()?[name];
            value.as_str().map(str::to_string)
        };
        let only_asked_for = yaml
            .as_ref()
            .and_then(|all| all.first())
            .is_some_and(|yaml| yaml["disable-model-invocation"] == Yaml::Boolean(true));
        // one the project wants a person to start is not an agent's to pick up
        if only_asked_for {
            continue;
        }
        let name = match own {
            Some(_) => field("name").unwrap_or(name),
            None => name,
        };
        let name = match folder {
            "" => name,
            folder => format!("{folder}:{name}"),
        };
        if !names.insert(name.clone()) {
            continue;
        }
        let described = field("description").or_else(|| {
            let first = body.lines().map(str::trim);
            first
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(String::from)
                .next()
        });
        let mut described = described.unwrap_or_default();
        if let Some(when) = field("when_to_use") {
            described = format!("{described} {when}");
        }
        let words: Vec<&str> = described.split_whitespace().collect();
        let mut description: String = words.join(" ").chars().take(LONGEST_DESCRIPTION).collect();
        if !folder.is_empty() {
            description = format!("(for work under {folder}/) {description}");
        }

        let mut files = BTreeMap::new();
        if let Some(own) = &own {
            let inside = format!("{own}/");
            for other in reader.paths().filter(|other| *other != path) {
                let Some(short) = other.strip_prefix(&inside) else {
                    continue;
                };
                if files_left == 0 {
                    break;
                }
                files_left -= 1;
                if let Some(text) = reader.text(other)? {
                    files.insert(short.to_string(), shortened(text));
                }
            }
        }
        skills.push(Skill {
            name,
            description,
            folder: own,
            text: shortened(body.trim().to_string()),
            files,
        });
    }
    skills.sort_by(|one, other| one.name.cmp(&other.name));
    Ok(skills)
}

fn shortened(text: String) -> String {
    match text.char_indices().nth(LONGEST_FILE) {
        Some((at, _)) => format!("{}\n[cut here: it is too long]", &text[..at]),
        None => text,
    }
}

/// Serves them to one run.
pub struct Server<'a>(pub &'a [Skill]);

impl Server<'_> {
    /// A skill, or one of its files, and what to note.
    fn open(&self, arguments: &Value) -> (Value, Option<String>) {
        let name = arguments["name"].as_str().unwrap_or_default();
        let Some(skill) = self.0.iter().find(|skill| skill.name == name) else {
            return (
                mcp::said(format!("there is no skill called {name}"), true),
                None,
            );
        };
        if let Some(file) = arguments["file"].as_str().filter(|file| !file.is_empty()) {
            return match skill.files.get(file) {
                Some(text) => (mcp::said(text.as_str(), false), None),
                None => (mcp::said(format!("{name} has no file {file}"), true), None),
            };
        }
        let mut text = skill.text.clone();
        if !skill.files.is_empty() {
            let files: Vec<&str> = skill.files.keys().map(String::as_str).collect();
            let whose = match &skill.folder {
                Some(folder) => {
                    format!("Its folder is {folder}/ in the project. Other files there")
                }
                None => "Other files of it".into(),
            };
            text.push_str(&format!(
                "\n\n{whose}, which this tool opens with `file`: {}",
                files.join(", ")
            ));
        }
        (mcp::said(text, false), Some(format!("the skill {name}")))
    }
}

impl Tools for Server<'_> {
    fn server(&self) -> &str {
        SERVER
    }

    fn names(&self) -> Vec<String> {
        vec![format!("mcp__{SERVER}__{OPEN}")]
    }

    fn answer(&self, message: &Value) -> Reply {
        mcp::serve(
            message,
            SERVER,
            || {
                json!([{
                    "name": OPEN,
                    "description": "Open a skill: instructions for a kind of work, listed in \
                                    your instructions.",
                    "inputSchema": {"type": "object", "required": ["name"], "properties": {
                        "name": {"type": "string"},
                        "file": {"type": "string",
                                 "description": "Another file of the skill's folder"},
                    }},
                }])
            },
            |_, arguments| self.open(arguments),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::tests::repository_with;

    #[test]
    fn skills_and_commands_are_listed_and_opened_from_the_commit() {
        let skills = repository_with(
            &[
                (
                    ".claude/skills/migrate/SKILL.md",
                    "---\nname: migrate\ndescription: Add a\n  database migration\n---\nRun it.\n",
                ),
                (".claude/skills/migrate/template.sql", "create table x;"),
                (
                    "web/.claude/skills/page/SKILL.md",
                    "# Pages\n\nHow a page is added.\n",
                ),
                (".claude/commands/db/seed.md", "Seed the database."),
                (
                    ".claude/skills/release/SKILL.md",
                    "---\ndisable-model-invocation: true\n---\nShip it.\n",
                ),
                (".claude/commands/migrate.md", "An older way."),
                ("node_modules/x/.claude/skills/theirs/SKILL.md", "No"),
            ],
            &[],
            |repo| read(repo, "HEAD"),
        )
        .unwrap();
        let listed: Vec<(&str, &str)> = skills
            .iter()
            .map(|skill| (skill.name.as_str(), skill.description.as_str()))
            .collect();
        assert_eq!(
            listed,
            [
                ("db:seed", "Seed the database."),
                ("migrate", "Add a database migration"),
                ("web:page", "(for work under web/) How a page is added."),
            ]
        );

        let server = Server(&skills);
        let open = |arguments: Value| {
            let (result, note) = server.open(&arguments);
            (
                result["content"][0]["text"].as_str().unwrap().to_string(),
                note,
            )
        };
        let (text, note) = open(json!({"name": "migrate"}));
        assert!(
            text.starts_with("Run it.") && text.contains("template.sql"),
            "{text}"
        );
        assert_eq!(note.as_deref(), Some("the skill migrate"));
        let (text, _) = open(json!({"name": "migrate", "file": "template.sql"}));
        assert_eq!(text, "create table x;");
        // only what was listed, never a path of the caller's choosing
        let (text, _) = open(json!({"name": "migrate", "file": "../../../secret"}));
        assert_eq!(text, "migrate has no file ../../../secret");
    }
}
