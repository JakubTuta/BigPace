//! The project's own formatter, run by the app on what agents write: a command never forgets,
//! where a prompt might. Only where the untouched code already passes its check, so that a
//! change never comes with a reformatting of everything else.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::task::Checks;
use crate::tools::{self, Manager};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formatter {
    /// Passes where the code is formatted.
    pub check: String,
    /// Formats it.
    pub fix: String,
}

fn formatter(check: &str, fix: &str) -> Formatter {
    Formatter {
        check: check.into(),
        fix: fix.into(),
    }
}

const PRETTIER: [&str; 8] = [
    ".prettierrc",
    ".prettierrc.json",
    ".prettierrc.yaml",
    ".prettierrc.yml",
    ".prettierrc.js",
    ".prettierrc.cjs",
    "prettier.config.js",
    "prettier.config.mjs",
];

/// The formatters of a project: its own "format" check where the command that fixes it is
/// plain, or else what the files of the commit say. `files` are those of the commit, and `read`
/// gives one.
pub fn find(
    checks: &Checks,
    files: &BTreeMap<String, bool>,
    read: &dyn Fn(&str) -> Option<String>,
) -> Vec<Formatter> {
    let has = |name: &str| files.contains_key(name);
    let read_if_there = |name: &str| if has(name) { read(name) } else { None };
    let package: Value = read_if_there("package.json")
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let script = |name: &str| package["scripts"][name].is_string();

    if let Some(check) = checks.others.iter().find(|check| check.name == "format")
        && let Some(fix) = fix_of(&check.command, &script)
    {
        return vec![formatter(&check.command, &fix)];
    }

    let mut found = Vec::new();
    if has("Cargo.toml") {
        found.push(formatter("cargo fmt --all --check", "cargo fmt --all"));
    }

    if !package.is_null() {
        let manager = tools::manager(&read_if_there, &package);
        let (run, exec) = match manager {
            Manager::Npm => ("npm run", "npx --no-install"),
            Manager::Pnpm(_) => ("pnpm run", "pnpm exec"),
            Manager::Yarn(_) => ("yarn run", "yarn exec"),
        };
        let installed = |name: &str| {
            ["dependencies", "devDependencies"]
                .iter()
                .any(|kind| package[kind][name].is_string())
        };
        let pair = [("format:check", "format"), ("fmt:check", "fmt")]
            .into_iter()
            .find(|(check, fix)| script(check) && script(fix));
        if let Some((check, fix)) = pair {
            found.push(formatter(
                &format!("{run} {check}"),
                &format!("{run} {fix}"),
            ));
        } else if installed("prettier")
            && (PRETTIER.iter().any(|name| has(name)) || !package["prettier"].is_null())
        {
            found.push(formatter(
                &format!("{exec} prettier --check ."),
                &format!("{exec} prettier --write ."),
            ));
        } else if installed("@biomejs/biome") && (has("biome.json") || has("biome.jsonc")) {
            found.push(formatter(
                &format!("{exec} biome format ."),
                &format!("{exec} biome format --write ."),
            ));
        }
    }

    let pyproject = read_if_there("pyproject.toml").unwrap_or_default();
    // the environment the setup command makes
    let python = ".venv/bin/python -m";
    if pyproject.contains("[tool.black]") {
        found.push(formatter(
            &format!("{python} black --check ."),
            &format!("{python} black ."),
        ));
    } else if pyproject.contains("[tool.ruff") || has("ruff.toml") || has(".ruff.toml") {
        found.push(formatter(
            &format!("{python} ruff format --check ."),
            &format!("{python} ruff format ."),
        ));
    }
    found
}

/// The command that formats what `check` checks, where that can be told from its words.
fn fix_of(check: &str, script: &dyn Fn(&str) -> bool) -> Option<String> {
    // more than one command: not one to take apart
    if check.contains(['&', ';', '|', '>']) {
        return None;
    }
    let words: Vec<&str> = check.split_whitespace().collect();
    let has = |wanted: &str| {
        words
            .iter()
            .any(|word| *word == wanted || word.ends_with(&format!("/{wanted}")))
    };
    let without = |dropped: &[&str]| {
        let kept: Vec<&str> = words
            .iter()
            .filter(|word| !dropped.contains(word))
            .copied()
            .collect();
        (kept.len() < words.len()).then(|| kept.join(" "))
    };
    if (has("cargo") && has("fmt")) || (has("ruff") && has("format")) || has("black") {
        return without(&["--check", "--diff"]);
    }
    if has("prettier") {
        let asks = ["--check", "-c", "--list-different", "-l"];
        let fix: Vec<&str> = words
            .iter()
            .map(|word| if asks.contains(word) { "--write" } else { word })
            .collect();
        return fix.contains(&"--write").then(|| fix.join(" "));
    }
    let name = words.last()?.strip_suffix(":check")?;
    let is_format = matches!(name, "format" | "fmt");
    (is_format && script(name)).then(|| check.trim_end().trim_end_matches(":check").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::Check;

    fn found(files: &[(&str, &str)], format_check: Option<&str>) -> Vec<String> {
        let held: BTreeMap<&str, &str> = files.iter().copied().collect();
        let listed = held.keys().map(|name| (name.to_string(), false)).collect();
        let checks = Checks {
            others: format_check
                .map(|command| Check {
                    name: "format".into(),
                    command: command.into(),
                })
                .into_iter()
                .collect(),
            ..Checks::default()
        };
        find(&checks, &listed, &|name| {
            held.get(name).map(|text| text.to_string())
        })
        .into_iter()
        .map(|formatter| formatter.fix)
        .collect()
    }

    #[test]
    fn a_projects_formatters_are_found_from_its_files() {
        assert_eq!(found(&[("Cargo.toml", "")], None), ["cargo fmt --all"]);
        let package = r#"{"devDependencies":{"prettier":"3"}}"#;
        assert_eq!(
            found(&[("package.json", package), (".prettierrc", "{}")], None),
            ["npx --no-install prettier --write ."]
        );
        // installed but never set up: not the project's way
        assert!(found(&[("package.json", package)], None).is_empty());
        let scripts = r#"{"scripts":{"format":"x","format:check":"y"}}"#;
        assert_eq!(
            found(&[("package.json", scripts), ("pnpm-lock.yaml", "")], None),
            ["pnpm run format"]
        );
        assert_eq!(
            found(&[("pyproject.toml", "[tool.ruff.format]\n")], None),
            [".venv/bin/python -m ruff format ."]
        );
        let both = [("Cargo.toml", ""), ("ruff.toml", "")];
        assert_eq!(found(&both, None).len(), 2);
        assert!(found(&[("readme.md", "")], None).is_empty());
    }

    #[test]
    fn the_projects_own_format_check_says_how_to_fix_it() {
        let scripts = r#"{"scripts":{"fmt":"x","fmt:check":"y"}}"#;
        let files = [("package.json", scripts), ("Cargo.toml", "")];
        for (check, fix) in [
            ("cargo fmt --all --check", "cargo fmt --all"),
            ("cargo +nightly fmt -- --check", "cargo +nightly fmt --"),
            ("uv run ruff format --check src", "uv run ruff format src"),
            ("npx prettier --check src", "npx prettier --write src"),
            ("npm run fmt:check", "npm run fmt"),
        ] {
            assert_eq!(found(&files, Some(check)), [fix], "{check}");
        }
        // what can't be taken apart leaves it to the files
        assert_eq!(
            found(&files, Some("cargo fmt --check && ./other.sh")),
            ["cargo fmt --all", "npm run fmt"]
        );
    }
}
