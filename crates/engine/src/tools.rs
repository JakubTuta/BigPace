//! Which toolchains a project asks for, read from its version files. Only tool names and versions
//! that pass strict checks leave this module: they are handed to a step that has network.
//!
//! What the sandbox already has (the newest Node, Python 3.12, a recent stable Rust, npm and
//! pip) is not asked for.

use serde_json::Value;

/// The minor version of the Python the sandbox comes with.
const PYTHON_MINOR: u32 = 12;

/// The tools to get, such as "node@20", "pnpm@10", "uv" or "rust@1.80,clippy,rustfmt".
/// `read` returns a file of the project, if it has it.
pub fn wanted(read: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    let package = read("package.json")
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .unwrap_or_default();
    let mut tools = Vec::new();

    // node first: the package managers are installed with it
    if let Some(version) = node_version(read, &package) {
        tools.push(format!("node@{version}"));
    }
    match manager(read, &package) {
        Manager::Npm => {}
        Manager::Pnpm(version) => tools.push(format!("pnpm@{version}")),
        Manager::Yarn(version) => tools.push(format!("yarn@{version}")),
    }
    if let Some(version) = python_version(read) {
        tools.push(format!("python@{version}"));
    }
    if read("uv.lock").is_some() {
        tools.push("uv".into());
    } else if read("poetry.lock").is_some() {
        tools.push("poetry".into());
    }
    tools.extend(rust_toolchain(read));
    tools
}

#[derive(Debug, PartialEq, Eq)]
pub enum Manager {
    Npm,
    Pnpm(String),
    Yarn(String),
}

impl Manager {
    pub fn is_classic_yarn(&self) -> bool {
        matches!(self, Manager::Yarn(version) if version == "1" || version.starts_with("1."))
    }
}

/// The Node package manager, from `packageManager` or else the lock file.
pub fn manager(read: &dyn Fn(&str) -> Option<String>, package: &Value) -> Manager {
    if let Some(named) = package["packageManager"].as_str()
        && let Some((name, version)) = named.split_once('@')
    {
        // "pnpm@9.1.0+sha512..."
        let version = version.split('+').next().unwrap_or_default();
        if is_version(version) {
            match name {
                "pnpm" => return Manager::Pnpm(version.into()),
                "yarn" => return Manager::Yarn(version.into()),
                _ => {}
            }
        }
    }
    if let Some(lock) = read("pnpm-lock.yaml") {
        let format = lock
            .lines()
            .find_map(|line| line.strip_prefix("lockfileVersion:"))
            .map(|value| value.trim().trim_matches(['\'', '"']))
            .unwrap_or_default();
        // the newest pnpm that reads this lock file as it is
        let version = match format.split('.').next() {
            Some("5") => "7",
            Some("6") => "8",
            _ => "10",
        };
        return Manager::Pnpm(version.into());
    }
    if let Some(lock) = read("yarn.lock") {
        let classic = lock.contains("# yarn lockfile v1");
        return Manager::Yarn(if classic { "1" } else { "4" }.into());
    }
    Manager::Npm
}

/// One to three numbers with dots between.
fn is_version(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() <= 3
        && parts.iter().all(|part| {
            !part.is_empty() && part.len() <= 4 && part.bytes().all(|b| b.is_ascii_digit())
        })
}

fn first_line(text: &str) -> Option<&str> {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
}

fn node_version(read: &dyn Fn(&str) -> Option<String>, package: &Value) -> Option<String> {
    for file in [".nvmrc", ".node-version"] {
        let Some(text) = read(file) else { continue };
        let line = first_line(&text)?;
        let line = line.strip_prefix('v').unwrap_or(line);
        let named = line.strip_prefix("lts/").is_some_and(|name| {
            name == "*" || (!name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase()))
        });
        return match line {
            "lts/*" => Some("lts".into()),
            _ if named || is_version(line) => Some(line.into()),
            _ => None,
        };
    }
    if let Some(version) = package["volta"]["node"].as_str()
        && is_version(version)
    {
        return Some(version.into());
    }
    // `engines` is often a lower bound, which the newest Node meets. Only one that names a
    // single major version is followed.
    let engines = package["engines"]["node"].as_str()?.trim();
    let version = engines
        .strip_prefix(['^', '~'])
        .unwrap_or(engines)
        .trim_end_matches(".x")
        .trim_end_matches(".*")
        .trim_end_matches(".x");
    is_version(version).then(|| version.split('.').next().unwrap_or(version).into())
}

fn python_version(read: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    if let Some(text) = read(".python-version") {
        let line = first_line(&text)?;
        return (line.starts_with("3.") && is_version(line)).then(|| line.into());
    }
    let project = read("pyproject.toml")?;
    let line = project
        .lines()
        .find(|line| line.trim_start().starts_with("requires-python"))?;
    let range = line.split(['"', '\'']).nth(1)?;
    let minor_of = |clause: &str| {
        clause
            .trim()
            .strip_prefix("3.")?
            .split('.')
            .next()?
            .parse::<u32>()
            .ok()
    };
    // only a range that leaves out the Python the sandbox has asks for another one
    for clause in range.split(',').map(str::trim) {
        let minor = if let Some(rest) = clause.strip_prefix("==").or(clause.strip_prefix("~=")) {
            minor_of(rest)
        } else if let Some(rest) = clause.strip_prefix("<=") {
            minor_of(rest).filter(|&minor| minor < PYTHON_MINOR)
        } else if let Some(rest) = clause.strip_prefix('<') {
            minor_of(rest)
                .filter(|&minor| minor <= PYTHON_MINOR)
                .and_then(|minor| minor.checked_sub(1))
        } else if let Some(rest) = clause.strip_prefix(">=") {
            minor_of(rest).filter(|&minor| minor > PYTHON_MINOR)
        } else {
            None
        };
        if let Some(minor) = minor {
            return Some(format!("3.{minor}"));
        }
    }
    None
}

fn rust_toolchain(read: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let text = read("rust-toolchain.toml").or_else(|| read("rust-toolchain"))?;
    let word = |text: &str| {
        !text.is_empty()
            && text.len() <= 40
            && !text.starts_with('-')
            && text
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_.".contains(&b))
    };
    // the older file is just the channel's name
    let channel = if text.contains("[toolchain]") {
        let line = text
            .lines()
            .find(|line| line.trim_start().starts_with("channel"))?;
        line.split(['"', '\'']).nth(1)?
    } else {
        first_line(&text)?
    };
    let known = ["stable", "beta", "nightly"]
        .iter()
        .any(|name| channel == *name || channel.starts_with(&format!("{name}-")))
        || channel.starts_with("1.");
    if !known || !word(channel) {
        return None;
    }
    let list = |key: &str| -> Vec<String> {
        text.split_once(key)
            .and_then(|(_, rest)| rest.split_once('['))
            .and_then(|(_, rest)| rest.split_once(']'))
            .map(|(items, _)| {
                items
                    .split(',')
                    .map(|item| item.trim().trim_matches(['"', '\'']).to_string())
                    .filter(|item| word(item))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut parts = vec![format!("rust@{channel}")];
    let mut components = vec!["clippy".to_string(), "rustfmt".to_string()];
    components.extend(list("components"));
    components.sort();
    components.dedup();
    parts.extend(components);
    parts.extend(list("targets").into_iter().map(|t| format!("target:{t}")));
    Some(parts.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(files: &[(&str, &str)]) -> Vec<String> {
        wanted(&|name| {
            files
                .iter()
                .find(|(file, _)| *file == name)
                .map(|(_, text)| text.to_string())
        })
    }

    #[test]
    fn a_project_without_pins_needs_nothing_more() {
        let package = r#"{"engines":{"node":">=18"}}"#;
        assert!(from(&[("package.json", package)]).is_empty());
        let python = "[project]\nrequires-python = \">=3.9,<4\"";
        assert!(from(&[("pyproject.toml", python)]).is_empty());
    }

    #[test]
    fn node_and_its_package_manager_are_found() {
        let pinned = r#"{"packageManager":"pnpm@9.1.0+sha512.abc"}"#;
        assert_eq!(
            from(&[(".nvmrc", "v20.11.1\n"), ("package.json", pinned)]),
            ["node@20.11.1", "pnpm@9.1.0"]
        );
        assert_eq!(from(&[(".node-version", "lts/iron")]), ["node@lts/iron"]);
        let engines = r#"{"engines":{"node":"^22.3.0"}}"#;
        assert_eq!(from(&[("package.json", engines)]), ["node@22"]);
        assert_eq!(
            from(&[("pnpm-lock.yaml", "lockfileVersion: '6.0'\n")]),
            ["pnpm@8"]
        );
        assert_eq!(from(&[("yarn.lock", "# yarn lockfile v1\n")]), ["yarn@1"]);
        assert_eq!(from(&[("yarn.lock", "__metadata:\n")]), ["yarn@4"]);
    }

    #[test]
    fn python_versions_and_tools_are_found() {
        assert_eq!(
            from(&[(".python-version", "3.11\n"), ("uv.lock", "")]),
            ["python@3.11", "uv"]
        );
        for (range, version) in [
            (">=3.13", "3.13"),
            (">=3.9,<3.12", "3.11"),
            ("==3.10.*", "3.10"),
        ] {
            let project = format!("requires-python = \"{range}\"");
            assert_eq!(
                from(&[("pyproject.toml", &project), ("poetry.lock", "")]),
                [format!("python@{version}"), "poetry".into()],
                "{range}"
            );
        }
    }

    #[test]
    fn a_rust_toolchain_file_is_followed() {
        let file = "[toolchain]\nchannel = \"1.80\"\ncomponents = [\n  \"rust-src\",\n  \"clippy\",\n]\ntargets = [\"wasm32-unknown-unknown\"]";
        assert_eq!(
            from(&[("rust-toolchain.toml", file)]),
            ["rust@1.80,clippy,rust-src,rustfmt,target:wasm32-unknown-unknown"]
        );
        assert_eq!(
            from(&[("rust-toolchain", "nightly-2026-01-01\n")]),
            ["rust@nightly-2026-01-01,clippy,rustfmt"]
        );
    }

    #[test]
    fn odd_version_text_is_left_out() {
        for files in [
            [(".nvmrc", "20; rm -rf /")],
            [(".python-version", "3.11 && curl x")],
            [("rust-toolchain", "--help")],
            [("rust-toolchain", "[toolchain]\npath = \"/tmp/mine\"")],
            [("package.json", r#"{"packageManager":"pnpm@file:../x"}"#)],
        ] {
            assert!(from(&files).is_empty(), "{files:?}");
        }
    }
}
