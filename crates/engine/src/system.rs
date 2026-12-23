//! Whether the tools Big Pace needs are there and signed in.

use std::process::Command;
use std::time::Duration;

use serde::Serialize;

use crate::billing::Billing;
use crate::claude::ClaudeCli;
use crate::process::{self, Cancel, capture};
use crate::sandbox::wsl;

const LIMIT: Duration = Duration::from_secs(60);

#[derive(Debug, Serialize)]
pub struct Tool {
    pub id: &'static str,
    pub name: &'static str,
    pub version: Option<String>,
    /// Installed. `ok` also asks for a sign-in, where there is one.
    pub found: bool,
    /// Agents can't work without it.
    pub needed: bool,
    pub ok: bool,
    pub status: &'static str,
    /// A command that installs it or signs in to it, when that is what is wrong.
    pub fix: Option<&'static str>,
}

/// Builds the sandbox, and rebuilds it. Run from Git Bash in the Big Pace folder.
const PROVISION: &str = "bash scripts/sandbox/provision.sh";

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

/// What the app needs and how it stands. Claude is asked whether it can pay the chosen way.
pub fn check(billing: Billing) -> Vec<Tool> {
    // the sandbox's git wrapper says how to use it when called with nothing
    let sandbox = ask(wsl("bigpace-git")).is_some_and(|(_, said)| said.contains("usage:"));
    let mut claude = wsl("/usr/local/bin/claude");
    claude.arg("--version");
    let claude = sandbox.then(|| version(claude)).flatten();
    let signed_in = sandbox && ClaudeCli::check_login(billing).is_ok();

    let gh = version(host("gh", "--version"));
    let mut auth = host("gh", "auth");
    auth.arg("status");
    let gh_signed_in = gh.is_some() && ask(auth).is_some_and(|(ok, _)| ok);

    let git = version(host("git", "--version"));

    vec![
        Tool {
            id: "sandbox",
            name: "Sandbox (WSL2)",
            version: None,
            found: sandbox,
            needed: true,
            ok: sandbox,
            status: if sandbox { "Ready" } else { "Not set up" },
            fix: (!sandbox).then_some(PROVISION),
        },
        Tool {
            id: "claude",
            name: "Claude Code",
            found: claude.is_some(),
            needed: true,
            ok: signed_in,
            status: match (billing, signed_in) {
                (Billing::Plan, true) => "Signed in",
                (Billing::Plan, false) => "Not signed in with a claude.ai plan",
                (Billing::Credits, true) => "Uses your API key",
                (Billing::Credits, false) => "No API key that works",
            },
            // without the sandbox, building that brings Claude Code with it
            fix: (sandbox && claude.is_none()).then_some(PROVISION),
            version: claude,
        },
        Tool {
            id: "gh",
            name: "GitHub CLI",
            found: gh.is_some(),
            // only projects on GitHub use it
            needed: false,
            ok: gh_signed_in,
            status: match (&gh, gh_signed_in) {
                (None, _) => "Not found",
                (Some(_), false) => "Not signed in",
                (Some(_), true) => "Signed in",
            },
            fix: match (&gh, gh_signed_in) {
                (None, _) => Some("winget install --id GitHub.cli"),
                (Some(_), false) => Some("gh auth login"),
                (Some(_), true) => None,
            },
            version: gh,
        },
        Tool {
            id: "git",
            name: "Git",
            found: git.is_some(),
            needed: true,
            ok: git.is_some(),
            status: if git.is_some() { "Ready" } else { "Not found" },
            fix: git.is_none().then_some("winget install --id Git.Git"),
            version: git,
        },
    ]
}
