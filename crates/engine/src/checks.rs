//! Finding a project's check commands and running them.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::Result;
use serde_json::Value;

use crate::ci;
use crate::sandbox::{Profile, Sandbox};
use crate::task::{Check, Checks};
use crate::tools::{self, Manager};

/// Output kept from a failing check. The end is where the errors usually are.
const KEPT: usize = 4000;

/// Which file each command was found in, by name: "setup", "test", "lint" and so on.
pub type Sources = BTreeMap<String, String>;

/// A suggestion from the project's files, which the user confirms when adding the project.
/// What the project's CI runs wins over what its manifest suggests.
pub fn detect(repo: &Path) -> (Checks, Sources) {
    let mut checks = from_manifest(repo);
    let mut sources = Sources::new();
    let manifest = [
        "package.json",
        "Cargo.toml",
        "pyproject.toml",
        "requirements.txt",
    ]
    .into_iter()
    .find(|file| repo.join(file).exists());
    if let Some(file) = manifest {
        let named = checks.others.iter().map(|check| check.name.as_str());
        let setup = checks.setup.as_ref().map(|_| "setup");
        let test = (!checks.test.is_empty()).then_some("test");
        for name in setup.into_iter().chain(test).chain(named) {
            sources.insert(name.into(), file.into());
        }
    }

    for found in ci::commands(repo) {
        sources.insert(found.name.into(), found.file);
        let command = found.command;
        match found.name {
            "setup" => checks.setup = Some(command),
            "test" => checks.test = command,
            name => match checks.others.iter_mut().find(|check| check.name == name) {
                Some(check) => check.command = command,
                None => checks.others.push(Check {
                    name: name.into(),
                    command,
                }),
            },
        }
    }

    // checks have no network: crates have to be fetched by the setup, also in a mixed project
    let uses_cargo = std::iter::once(&checks.test)
        .chain(checks.others.iter().map(|check| &check.command))
        .any(|command| command.starts_with("cargo "));
    if uses_cargo && repo.join("Cargo.toml").exists() {
        checks.setup = Some(match checks.setup.take() {
            None => "cargo fetch".into(),
            Some(setup) if setup.contains("cargo fetch") => setup,
            Some(setup) => format!("{setup} && cargo fetch"),
        });
    }
    (checks, sources)
}

fn from_manifest(repo: &Path) -> Checks {
    let read = |name: &str| fs::read_to_string(repo.join(name)).ok();
    let exists = |name: &str| repo.join(name).exists();
    let mut checks = Checks::default();
    let other = |name: &str, command: &str| Check {
        name: name.into(),
        command: command.into(),
    };

    if let Some(package) = read("package.json") {
        let package: Value = serde_json::from_str(&package).unwrap_or_default();
        let script = |name: &str| {
            package["scripts"][name]
                .as_str()
                .filter(|s| !s.contains("no test specified"))
        };
        let has_dependencies = ["dependencies", "devDependencies"]
            .iter()
            .any(|key| package[key].as_object().is_some_and(|d| !d.is_empty()));
        let manager = tools::manager(&read, &package);
        let (name, install) = match &manager {
            Manager::Npm if exists("package-lock.json") => ("npm", "npm ci"),
            Manager::Npm => ("npm", "npm install"),
            Manager::Pnpm(_) if exists("pnpm-lock.yaml") => {
                ("pnpm", "pnpm install --frozen-lockfile")
            }
            Manager::Pnpm(_) => ("pnpm", "pnpm install"),
            Manager::Yarn(_) if !exists("yarn.lock") => ("yarn", "yarn install"),
            _ if manager.is_classic_yarn() => ("yarn", "yarn install --frozen-lockfile"),
            Manager::Yarn(_) => ("yarn", "yarn install --immutable"),
        };
        // the root of a workspace may have no dependencies of its own
        let workspace = !package["workspaces"].is_null() || exists("pnpm-workspace.yaml");
        if has_dependencies || workspace {
            checks.setup = Some(install.into());
        }
        if script("test").is_some() {
            checks.test = format!("{name} test");
        }
        for script_name in ["lint", "typecheck", "build"] {
            if script(script_name).is_some() {
                let command = format!("{name} run {script_name}");
                checks.others.push(other(script_name, &command));
            }
        }
    } else if exists("Cargo.toml") {
        checks.setup = Some("cargo fetch".into());
        checks.test = "cargo test --offline".into();
        checks
            .others
            .push(other("clippy", "cargo clippy --offline -- -D warnings"));
    } else if exists("pyproject.toml") || exists("requirements.txt") {
        checks.setup = Some(if exists("uv.lock") {
            "uv sync && uv pip install -q pytest".into()
        } else if exists("poetry.lock") {
            "poetry install && .venv/bin/pip install -q pytest".into()
        } else {
            let install = if exists("requirements.txt") {
                "-r requirements.txt"
            } else {
                "-e ."
            };
            format!("python3 -m venv .venv && .venv/bin/pip install -q {install} pytest")
        });
        checks.test = ".venv/bin/python -m pytest -q".into();
    }
    checks
}

pub struct Outcome {
    pub passed: bool,
    /// One line per check, and the output of each failing one.
    pub report: String,
    /// The names of the checks that failed.
    pub failed: Vec<String>,
}

/// Whether the test command is among what failed in a report. It always comes first there.
pub(crate) fn tests_failed(report: &str) -> bool {
    report.starts_with("test: FAILED")
}

pub(crate) fn tail(text: &str) -> &str {
    let mut start = text.len().saturating_sub(KEPT);
    while !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

/// Runs the test command and then the other checks. A failing one is run once more, so a
/// flaky test doesn't cost a round.
pub fn run(sandbox: &dyn Sandbox, task: &str, checks: &Checks) -> Result<Outcome> {
    let mut passed = true;
    let mut report = String::new();
    let mut failed = Vec::new();
    let all = std::iter::once(("test", checks.test.as_str())).chain(
        checks
            .others
            .iter()
            .map(|c| (c.name.as_str(), c.command.as_str())),
    );
    for (name, command) in all.filter(|(_, command)| !command.is_empty()) {
        let mut result = sandbox.run(task, Profile::Checks, command)?;
        if !result.ok {
            result = sandbox.run(task, Profile::Checks, command)?;
        }
        if result.ok {
            report.push_str(&format!("{name}: passed (`{command}`)\n"));
        } else {
            passed = false;
            failed.push(match name {
                "test" => "tests".to_string(),
                other => other.to_string(),
            });
            let output = tail(&result.output);
            report.push_str(&format!("{name}: FAILED (`{command}`)\n{output}\n"));
        }
    }
    Ok(Outcome {
        passed,
        report,
        failed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detect_from(files: &[(&str, &str)]) -> Checks {
        let folder = tempfile::tempdir().unwrap();
        for (name, content) in files {
            fs::write(folder.path().join(name), content).unwrap();
        }
        detect(folder.path()).0
    }

    #[test]
    fn node_scripts_become_checks() {
        let checks = detect_from(&[(
            "package.json",
            r#"{"scripts":{"test":"node --test","lint":"eslint ."},"devDependencies":{"eslint":"1"}}"#,
        )]);
        assert_eq!(checks.test, "npm test");
        assert_eq!(checks.setup.as_deref(), Some("npm install"));
        assert_eq!(checks.others[0].command, "npm run lint");
    }

    #[test]
    fn the_projects_own_package_manager_is_used() {
        let package = r#"{"scripts":{"test":"t","lint":"l"},"devDependencies":{"a":"1"}}"#;
        let checks = detect_from(&[
            ("package.json", package),
            ("pnpm-lock.yaml", "lockfileVersion: '9.0'"),
        ]);
        assert_eq!(
            checks.setup.as_deref(),
            Some("pnpm install --frozen-lockfile")
        );
        assert_eq!(
            (checks.test.as_str(), checks.others[0].command.as_str()),
            ("pnpm test", "pnpm run lint")
        );
        let checks = detect_from(&[("package.json", package), ("yarn.lock", "__metadata:")]);
        assert_eq!(checks.setup.as_deref(), Some("yarn install --immutable"));
        let checks = detect_from(&[("pyproject.toml", ""), ("uv.lock", "")]);
        assert_eq!(
            checks.setup.as_deref(),
            Some("uv sync && uv pip install -q pytest")
        );
    }

    #[test]
    fn no_dependencies_means_no_setup_and_the_npm_placeholder_is_not_a_test() {
        let checks = detect_from(&[(
            "package.json",
            r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#,
        )]);
        assert_eq!(checks.setup, None);
        assert_eq!(checks.test, "");
    }

    #[test]
    fn rust_and_python_are_recognised() {
        assert_eq!(
            detect_from(&[("Cargo.toml", "")]).test,
            "cargo test --offline"
        );
        let python = detect_from(&[("requirements.txt", "")]);
        assert!(python.setup.unwrap().contains("-r requirements.txt"));
    }

    #[test]
    fn what_ci_runs_wins_and_says_where_it_was_found() {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path();
        fs::write(repo.join("Cargo.toml"), "").unwrap();
        let workflows = repo.join(".github/workflows");
        fs::create_dir_all(&workflows).unwrap();
        let ci = "on: push\njobs:\n  a:\n    steps:\n      - run: npm ci\n      - run: cargo test --locked\n      - run: cargo fmt --check\n";
        fs::write(workflows.join("ci.yml"), ci).unwrap();
        let (checks, sources) = detect(repo);
        assert_eq!(checks.test, "cargo test --locked --offline");
        assert_eq!(checks.setup.as_deref(), Some("npm ci && cargo fetch"));
        let names: Vec<&str> = checks.others.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["clippy", "format"]);
        assert_eq!(sources["test"], ".github/workflows/ci.yml");
        assert_eq!(sources["clippy"], "Cargo.toml");
    }

    #[test]
    fn long_output_keeps_its_end() {
        let text = format!("{}END", "é".repeat(5000));
        assert!(tail(&text).ends_with("END"));
        assert!(tail(&text).len() <= KEPT);
    }
}
