//! Whether the tools Big Pace needs are there and signed in.

use std::process::Command;
use std::time::Duration;

use serde::Serialize;

use crate::claude::ClaudeCli;
use crate::process::{self, Cancel, capture};
use crate::sandbox::wsl;

const LIMIT: Duration = Duration::from_secs(60);

#[derive(Debug, Serialize)]
pub struct Tool {
    pub name: &'static str,
    pub version: Option<String>,
    pub ok: bool,
    pub status: &'static str,
}

/// Whether it succeeded, and what it printed, errors included. Nothing if it isn't there.
fn ask(command: Command) -> Option<(bool, String)> {
    let (finished, stdout) = capture(command, b"", LIMIT, &Cancel::default()).ok()?;
    let mut said = String::from_utf8_lossy(&stdout).into_owned();
    said.push_str(&finished.stderr);
    Some((finished.ok(), said))
}

/// The first thing that looks like a version number.
fn version(command: Command) -> Option<String> {
    let (ok, said) = ask(command)?;
    ok.then_some(())?;
    said.split_whitespace()
        .find(|word| {
            word.starts_with(|c: char| c.is_ascii_digit()) && word.matches('.').count() >= 2
        })
        .map(|word| word.trim_end_matches([',', ')']).to_string())
}

fn host(program: &str, arg: &str) -> Command {
    let mut command = process::command(program);
    command.arg(arg).env("GH_PROMPT_DISABLED", "1");
    command
}

pub fn check() -> Vec<Tool> {
    let tool = |name, version: Option<String>, ok, good, bad| Tool {
        name,
        version,
        ok,
        status: if ok { good } else { bad },
    };

    // the sandbox's git wrapper says how to use it when called with nothing
    let sandbox = ask(wsl("bigpace-git")).is_some_and(|(_, said)| said.contains("usage:"));
    let mut claude = wsl("/usr/local/bin/claude");
    claude.arg("--version");
    let claude = sandbox.then(|| version(claude)).flatten();
    let signed_in = sandbox && ClaudeCli::check_login().is_ok();

    let gh = version(host("gh", "--version"));
    let mut auth = host("gh", "auth");
    auth.arg("status");
    let gh_signed_in = gh.is_some() && ask(auth).is_some_and(|(ok, _)| ok);

    let git = version(host("git", "--version"));

    vec![
        tool("Sandbox (WSL2)", None, sandbox, "Ready", "Not set up"),
        tool(
            "Claude Code",
            claude,
            signed_in,
            "Signed in",
            "Not signed in with a claude.ai plan",
        ),
        Tool {
            status: match (&gh, gh_signed_in) {
                (None, _) => "Not found",
                (Some(_), false) => "Not signed in",
                (Some(_), true) => "Signed in",
            },
            name: "GitHub CLI",
            ok: gh_signed_in,
            version: gh,
        },
        tool("Git", git.clone(), git.is_some(), "Ready", "Not found"),
    ]
}
