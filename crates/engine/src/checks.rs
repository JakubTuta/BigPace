//! Finding a project's check commands and running them.

use std::fs;
use std::path::Path;

use anyhow::Result;
use serde_json::Value;

use crate::sandbox::{Profile, Sandbox};
use crate::task::{Check, Checks};

/// Output kept from a failing check. The end is where the errors usually are.
const KEPT: usize = 4000;

/// A suggestion from the project's files. The user confirms it when adding the project.
pub fn detect(repo: &Path) -> Checks {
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
        if has_dependencies {
            checks.setup = Some(if exists("package-lock.json") {
                "npm ci".into()
            } else {
                "npm install".into()
            });
        }
        if script("test").is_some() {
            checks.test = "npm test".into();
        }
        for name in ["lint", "typecheck", "build"] {
            if script(name).is_some() {
                checks.others.push(other(name, &format!("npm run {name}")));
            }
        }
    } else if exists("Cargo.toml") {
        checks.setup = Some("cargo fetch".into());
        checks.test = "cargo test --offline".into();
        checks
            .others
            .push(other("clippy", "cargo clippy --offline -- -D warnings"));
    } else if exists("pyproject.toml") || exists("requirements.txt") {
        let install = if exists("requirements.txt") {
            "-r requirements.txt"
        } else {
            "-e ."
        };
        checks.setup = Some(format!(
            "python3 -m venv .venv && .venv/bin/pip install -q {install} pytest"
        ));
        checks.test = ".venv/bin/python -m pytest -q".into();
    }
    checks
}

pub struct Outcome {
    pub passed: bool,
    /// One line per check, and the output of each failing one.
    pub report: String,
}

fn tail(text: &str) -> &str {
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
    let all = std::iter::once(("test", checks.test.as_str())).chain(
        checks
            .others
            .iter()
            .map(|c| (c.name.as_str(), c.command.as_str())),
    );
    for (name, command) in all {
        let mut result = sandbox.run(task, Profile::Checks, command)?;
        if !result.ok {
            result = sandbox.run(task, Profile::Checks, command)?;
        }
        if result.ok {
            report.push_str(&format!("{name}: passed (`{command}`)\n"));
        } else {
            passed = false;
            let output = tail(&result.output);
            report.push_str(&format!("{name}: FAILED (`{command}`)\n{output}\n"));
        }
    }
    Ok(Outcome { passed, report })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn detect_from(files: &[(&str, &str)]) -> Checks {
        let folder = tempfile::tempdir().unwrap();
        for (name, content) in files {
            fs::write(folder.path().join(name), content).unwrap();
        }
        detect(folder.path())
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
    fn long_output_keeps_its_end() {
        let text = format!("{}END", "é".repeat(5000));
        assert!(tail(&text).ends_with("END"));
        assert!(tail(&text).len() <= KEPT);
    }
}
