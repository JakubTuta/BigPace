//! Check commands found in a project's GitHub Actions workflows: what has to pass there is
//! the best guess at what should pass here. Only a command that can run as it is written is
//! taken, and the person confirms it like any other.

use std::fs;
use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader};

/// A workflow is a page or two.
const LARGEST: u64 = 256 * 1024;
const FOLDER: &str = ".github/workflows";

#[derive(Debug, PartialEq, Eq)]
pub struct Found {
    /// "setup", "test", "lint", "typecheck", "build", "clippy" or "format".
    pub name: &'static str,
    pub command: String,
    /// The workflow it is in, from the project folder.
    pub file: String,
}

/// The best command of each kind, from the workflows that run on pushes and pull requests.
pub fn commands(repo: &Path) -> Vec<Found> {
    // a lower rank is a better command for its name
    let mut all: Vec<((bool, u8), Found)> = Vec::new();
    for (file, workflow) in workflows(repo) {
        for (other_system, run) in runs(&workflow) {
            for (name, rank, command) in run.lines().filter_map(classify) {
                let found = Found {
                    name,
                    command,
                    file: file.clone(),
                };
                // checks run on Linux, so what CI runs there is the better guess
                all.push(((other_system, rank), found));
            }
        }
    }
    // stable: among equals, the one that comes first wins
    all.sort_by_key(|(rank, _)| *rank);
    let mut best: Vec<Found> = Vec::new();
    for (_, found) in all {
        if !best.iter().any(|kept| kept.name == found.name) {
            best.push(found);
        }
    }
    best
}

/// The workflows that check changes, those for pull requests first.
fn workflows(repo: &Path) -> Vec<(String, Yaml)> {
    let Ok(entries) = fs::read_dir(repo.join(FOLDER)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| {
            entry
                .metadata()
                .is_ok_and(|data| data.is_file() && data.len() <= LARGEST)
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(".yml") || name.ends_with(".yaml"))
        .collect();
    names.sort();
    let mut found: Vec<(bool, String, Yaml)> = Vec::new();
    for name in names {
        let Ok(text) = fs::read_to_string(repo.join(FOLDER).join(&name)) else {
            continue;
        };
        let Some(workflow) = YamlLoader::load_from_str(&text)
            .ok()
            .and_then(|documents| documents.into_iter().next())
        else {
            continue;
        };
        let pull = runs_on_event(&workflow, "pull_request");
        if pull || runs_on_event(&workflow, "push") {
            found.push((!pull, format!("{FOLDER}/{name}"), workflow));
        }
    }
    found.sort_by_key(|(after, ..)| *after);
    found
        .into_iter()
        .map(|(_, file, workflow)| (file, workflow))
        .collect()
}

fn runs_on_event(workflow: &Yaml, event: &str) -> bool {
    match &workflow["on"] {
        Yaml::String(one) => one == event,
        Yaml::Array(list) => list.iter().any(|one| one.as_str() == Some(event)),
        Yaml::Hash(events) => events.contains_key(&Yaml::String(event.into())),
        _ => false,
    }
}

/// The scripts of the steps that run at the top of the project, and whether each is for
/// another system than Linux. A plain tool command is the same on those.
fn runs(workflow: &Yaml) -> Vec<(bool, &str)> {
    let elsewhere = |value: &Yaml| !value["defaults"]["run"]["working-directory"].is_badvalue();
    if elsewhere(workflow) {
        return Vec::new();
    }
    let other_system = |value: &Yaml| {
        let text = value.as_str().unwrap_or_default().to_lowercase();
        text.contains("windows") || text.contains("macos")
    };
    let mut found = Vec::new();
    for (_, job) in workflow["jobs"].as_hash().into_iter().flatten() {
        if elsewhere(job) {
            continue;
        }
        for step in job["steps"].as_vec().into_iter().flatten() {
            if !step["working-directory"].is_badvalue() {
                continue;
            }
            if let Some(run) = step["run"].as_str() {
                // after a change of folder, the lines that follow don't run at the top
                let moves = |line: &str| {
                    let line = line.trim_start();
                    line.starts_with("cd ") || line.starts_with("pushd ")
                };
                if !run.lines().any(moves) {
                    let other = other_system(&job["runs-on"]) || other_system(&step["if"]);
                    found.push((other, run));
                }
            }
        }
    }
    found
}

/// What one line of a script checks, if it is a command that can be taken as it is.
fn classify(line: &str) -> Option<(&'static str, u8, String)> {
    let line = line.trim();
    // variables, matrix values, pipes and chains need more than the one command
    let needs_more = ["$", "&", "|", ";", ">", "<", "`", " +"]
        .iter()
        .any(|sign| line.contains(sign));
    if line.starts_with('#') || line.ends_with('\\') || needs_more {
        return None;
    }
    let words: Vec<&str> = line.split_whitespace().collect();
    let flags_only = |rest: &[&str]| {
        rest.iter()
            .all(|word| word.starts_with('-') && !matches!(*word, "-g" | "--global"))
    };
    let (name, rank) = match words.as_slice() {
        ["npm", "ci" | "install" | "i", rest @ ..] if flags_only(rest) => ("setup", 0),
        ["pnpm" | "yarn", "install", rest @ ..] if flags_only(rest) => ("setup", 0),
        ["yarn", "--frozen-lockfile" | "--immutable"] => ("setup", 0),
        ["uv", "sync", ..] | ["poetry", "install", ..] | ["cargo", "fetch", ..] => ("setup", 0),
        ["npm", "test" | "t", ..] => ("test", 0),
        ["npm", "run", script, ..] => of_script(script)?,
        ["pnpm" | "yarn", "run", script, ..] | ["pnpm" | "yarn", script, ..] => of_script(script)?,
        ["cargo", "test", rest @ ..] if !rest.contains(&"--no-run") => ("test", 0),
        ["cargo", "clippy", ..] => ("clippy", 0),
        ["cargo", "build", ..] => ("build", 0),
        ["cargo", "fmt", rest @ ..] if rest.contains(&"--check") => ("format", 0),
        ["uv" | "poetry", "run", rest @ ..] => {
            let mut rest = rest.iter().skip_while(|word| word.starts_with('-'));
            match *rest.next()? {
                "pytest" => ("test", 0),
                "mypy" | "pyright" => ("typecheck", 0),
                "ruff" => match *rest.next()? {
                    "check" if !rest.any(|word| *word == "--fix") => ("lint", 0),
                    "format" if rest.any(|word| *word == "--check") => ("format", 0),
                    _ => return None,
                },
                _ => return None,
            }
        }
        _ => return None,
    };
    let command = match words.as_slice() {
        ["cargo", sub, ..] if *sub != "fmt" && *sub != "fetch" => offline(&words),
        _ => words.join(" "),
    };
    Some((name, rank, command))
}

/// A package.json script by its name. Ones that need a browser, or never end, are left.
fn of_script(script: &str) -> Option<(&'static str, u8)> {
    Some(match script {
        "test" => ("test", 0),
        "lint" => ("lint", 0),
        "typecheck" | "type-check" | "check-types" => ("typecheck", 0),
        "build" => ("build", 0),
        "format:check" | "fmt:check" => ("format", 0),
        other => {
            let kind = other.strip_prefix("test:")?;
            let unfit = ["e2e", "integration", "watch", "ui"];
            if unfit.iter().any(|word| kind.contains(word)) {
                return None;
            }
            ("test", 1)
        }
    })
}

/// Checks have no network, so cargo must not look for one.
fn offline(words: &[&str]) -> String {
    let mut words = words.to_vec();
    if !words.iter().any(|w| matches!(*w, "--offline" | "--frozen")) {
        let end = words.iter().position(|w| *w == "--").unwrap_or(words.len());
        words.insert(end, "--offline");
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(files: &[(&str, &str)]) -> Vec<(&'static str, String)> {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir_all(folder.path().join(FOLDER)).unwrap();
        for (name, content) in files {
            fs::write(folder.path().join(FOLDER).join(name), content).unwrap();
        }
        let mut found: Vec<_> = commands(folder.path())
            .into_iter()
            .map(|one| (one.name, one.command))
            .collect();
        found.sort();
        found
    }

    #[test]
    fn the_commands_of_a_pull_request_workflow_are_found() {
        let ci = r#"
on:
  push: { branches: [main] }
  pull_request:
jobs:
  check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: npm ci --legacy-peer-deps
      - run: |
          # the fast ones first
          npm run test:e2e
          npm run test:unit
          npm run lint
      - run: npm test
      - run: cargo clippy --all-targets -- -D warnings
      - run: cargo fmt --all --check
"#;
        let want = [
            (
                "clippy",
                "cargo clippy --all-targets --offline -- -D warnings",
            ),
            ("format", "cargo fmt --all --check"),
            ("lint", "npm run lint"),
            ("setup", "npm ci --legacy-peer-deps"),
            ("test", "npm test"),
        ];
        assert_eq!(
            from(&[("ci.yml", ci)]),
            want.map(|(n, c)| (n, c.to_string()))
        );
    }

    #[test]
    fn what_could_not_run_as_written_is_left() {
        let ci = r#"
on: [push]
jobs:
  sub:
    runs-on: ubuntu-latest
    steps:
      - run: npm test
        working-directory: web
      - run: |
          cd api
          cargo test
      - run: npm test -- --shard=${{ matrix.shard }}
      - run: npm ci && npm test
      - run: npm install -g pnpm
      - run: pytest
      - run: uv run --frozen ruff check --fix
"#;
        let release = "on: release\njobs:\n  a:\n    steps:\n      - run: npm test\n";
        assert_eq!(from(&[("ci.yml", ci), ("release.yml", release)]), []);
        assert_eq!(from(&[("broken.yml", "on: [push\n")]), []);
    }

    #[test]
    fn a_linux_job_is_preferred_to_one_on_windows() {
        let ci = "on: push\njobs:\n  a:\n    runs-on: windows-latest\n    steps:\n      - run: cargo test --features win\n      - run: cargo fmt --check\n  b:\n    runs-on: ubuntu-latest\n    steps:\n      - run: cargo test\n";
        let want = [
            ("format", "cargo fmt --check"),
            ("test", "cargo test --offline"),
        ];
        assert_eq!(
            from(&[("ci.yml", ci)]),
            want.map(|(n, c)| (n, c.to_string()))
        );
    }

    #[test]
    fn python_tools_are_taken_when_run_through_their_manager() {
        let ci = "on: pull_request\njobs:\n  a:\n    steps:\n      - run: uv sync --all-extras\n      - run: uv run --frozen pytest -q\n      - run: uv run mypy src\n";
        let want = [
            ("setup", "uv sync --all-extras"),
            ("test", "uv run --frozen pytest -q"),
            ("typecheck", "uv run mypy src"),
        ];
        assert_eq!(
            from(&[("ci.yaml", ci)]),
            want.map(|(n, c)| (n, c.to_string()))
        );
    }
}
