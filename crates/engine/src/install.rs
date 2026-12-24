//! The tool that installs what an implementer added to a manifest. An agent's commands have no
//! network, so this runs the project's own setup command, the one the person confirmed, in the
//! sandbox that setup has: package registries and nothing else.

use std::cell::RefCell;

use anyhow::Result;
use serde_json::{Value, json};

use crate::checks;
use crate::git::Repo;
use crate::mcp::{self, Reply, Tools};
use crate::pipeline;
use crate::sandbox::Profile;

/// The name agents see the tool under.
pub const SERVER: &str = "dependencies";
const INSTALL: &str = "install";

pub struct Install<'a> {
    repo: Repo<'a>,
    /// The setup command, free to change the lock file.
    setup: String,
    /// The commit or tree that package.json's scripts are compared with.
    scripts_at: String,
    /// What to put on the task, a line each.
    pub done: RefCell<Vec<&'static str>>,
}

impl<'a> Install<'a> {
    pub fn new(repo: Repo<'a>, setup: String, scripts_at: String) -> Self {
        Self {
            repo,
            setup,
            scripts_at,
            done: RefCell::default(),
        }
    }

    /// What to tell the agent, and whether it failed.
    fn install(&self) -> Result<(String, bool)> {
        // staged, so that what is compared is read by git and never through a link
        self.repo.stage_and_compare(&self.scripts_at)?;
        // Installing runs scripts, with network. An agent can't write one and have it run here.
        if pipeline::scripts_changed(&self.repo, &self.scripts_at) {
            self.done
                .borrow_mut()
                .push("did not install: a script in package.json was changed");
            return Ok((
                "Not installed: a script in package.json that was there already was changed, or \
                 one that npm runs by itself was added. Put \"scripts\" back as it was, then \
                 call this again."
                    .into(),
                true,
            ));
        }
        let ran = self
            .repo
            .sandbox
            .run(&self.repo.task, Profile::Setup, &self.setup)?;
        let (line, said) = match ran.ok {
            true => ("installed dependencies", "Installed."),
            false => ("installing dependencies failed", "Setup failed."),
        };
        self.done.borrow_mut().push(line);
        Ok((format!("{said}\n{}", checks::tail(&ran.output)), !ran.ok))
    }
}

impl Tools for Install<'_> {
    fn server(&self) -> &str {
        SERVER
    }

    fn names(&self) -> Vec<String> {
        vec![format!("mcp__{SERVER}__{INSTALL}")]
    }

    fn answer(&self, message: &Value) -> Reply {
        mcp::serve(
            message,
            SERVER,
            || {
                json!([{
                    "name": INSTALL,
                    "description": "Install the dependencies the project's manifests name, by \
                                    running its setup command with access to package registries. \
                                    Call it after adding or changing one. It can take minutes.",
                    "inputSchema": {"type": "object", "properties": {}},
                }])
            },
            |_, _| {
                let (said, failed) = self
                    .install()
                    .unwrap_or_else(|error| (format!("Not installed: {error:#}"), true));
                (mcp::said(said, failed), None)
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::tests::repository_with;

    #[test]
    fn it_runs_setup_unless_a_script_was_changed() {
        let package = r#"{"scripts": {"test": "vitest"}}"#;
        repository_with(&[("package.json", package)], &[], |repo| {
            let folder = || Repo {
                sandbox: repo.sandbox,
                task: repo.task.clone(),
                keep_out: Vec::new(),
            };
            let tool = Install::new(folder(), "setup".into(), "HEAD".into());
            let added = r#"{"scripts": {"test": "vitest"}, "dependencies": {"zod": "1"}}"#;
            let put = |text: &str| repo.sandbox.put("t", "package.json", text.as_bytes());
            put(added).unwrap();
            let (said, failed) = tool.install().unwrap();
            assert!(!failed && said.starts_with("Installed."), "{said}");

            put(r#"{"scripts": {"test": "vitest", "postinstall": "sh evil.sh"}}"#).unwrap();
            let (said, failed) = tool.install().unwrap();
            assert!(failed && said.starts_with("Not installed"), "{said}");
            assert_eq!(
                *tool.done.borrow(),
                [
                    "installed dependencies",
                    "did not install: a script in package.json was changed"
                ]
            );
        });
    }
}
