//! The only way the engine reaches task files and runs anything on them.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::process::{self, Cancel, Finished, capture};

const DISTRO: &str = "bigpace";
const HOME: &str = "/home/agent";
const GIT_LIMIT: Duration = Duration::from_secs(5 * 60);
const COMMAND_LIMIT: Duration = Duration::from_secs(20 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// No network.
    Checks,
    /// Package registries only, for installing dependencies.
    Setup,
}

pub struct CommandResult {
    pub ok: bool,
    pub output: String,
}

pub trait Sandbox {
    /// A fresh repository for the task, on a new branch from the ref `start` of the user's
    /// repository.
    fn create(&self, task: &str, repo: &Path, start: &str, branch: &str) -> Result<()>;
    /// Brings refs of the user's repository into the task, as `refs/bigpace/<name>`.
    fn receive(&self, task: &str, repo: &Path, refs: &[(&str, &str)]) -> Result<()>;
    /// Git on the task. Fails if git fails.
    fn git(&self, task: &str, args: &[&str]) -> Result<String>;
    /// Downloads the toolchains the project asks for; later commands find them.
    fn tools(&self, task: &str, tools: &[String]) -> Result<CommandResult>;
    /// A project command: setup or a check. A failing command is a result, not an error.
    fn run(&self, task: &str, profile: Profile, command: &str) -> Result<CommandResult>;
    /// A picture an agent took in the task, if there is one of that name.
    fn picture(&self, task: &str, name: &str) -> Result<Option<Vec<u8>>>;
    /// Writes a file into the task folder.
    fn put(&self, task: &str, path: &str, content: &[u8]) -> Result<()>;
    /// Patterns that are never committed.
    fn exclude(&self, task: &str, patterns: &str) -> Result<()>;
    /// Brings the finished branch into the user's repository. Never overwrites a branch.
    fn export(&self, task: &str, repo: &Path, base_commit: &str, branch: &str) -> Result<()>;
    fn remove(&self, task: &str) -> Result<()>;
}

pub struct WslSandbox {
    /// Where bundles are written on their way out.
    pub temp: PathBuf,
    /// Ends a running setup or check command.
    pub cancel: Cancel,
}

/// Where the sandbox keeps a task.
pub fn task_paths(task: &str) -> (String, String, String) {
    (
        format!("{HOME}/work/{task}"),
        format!("{HOME}/git/{task}"),
        format!("{HOME}/runs/{task}"),
    )
}

/// `wsl.exe` running `program` inside the sandbox. Arguments reach it exactly as given:
/// `--exec` avoids the second shell that `--` would put in between.
pub fn wsl(program: &str) -> Command {
    let mut command = process::command("wsl.exe");
    command.args(["-d", DISTRO, "--exec", program]);
    // WSLENV lists Windows variables to copy into Linux. Nothing should cross.
    command.env_remove("WSLENV");
    for (name, _) in std::env::vars_os() {
        let upper = name.to_string_lossy().to_uppercase();
        if upper.starts_with("ANTHROPIC") || upper.starts_with("CLAUDE") {
            command.env_remove(name);
        }
    }
    command
}

fn expect_ok(finished: &Finished, what: &str) -> Result<()> {
    if finished.timed_out {
        bail!("{what} took too long");
    }
    if !finished.ok() {
        bail!("{what} failed: {}", finished.stderr.trim());
    }
    Ok(())
}

pub(crate) fn host_git(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let mut command = process::command("git");
    command.arg("-C").arg(repo).args(args);
    let (finished, stdout) = capture(command, b"", GIT_LIMIT, &Cancel::default())?;
    expect_ok(&finished, &format!("git {}", args.first().unwrap_or(&"")))?;
    Ok(stdout)
}

impl WslSandbox {
    fn task_command(&self, args: &[&str], stdin: &[u8], limit: Duration) -> Result<Finished> {
        let mut command = wsl("bigpace-task");
        command.args(args);
        // Git and file commands are short and leave things half done if cut off.
        Ok(capture(command, stdin, limit, &Cancel::default())?.0)
    }

    fn git_bytes(&self, task: &str, args: &[&str]) -> Result<Vec<u8>> {
        let mut command = wsl("bigpace-git");
        command.arg(task).args(args);
        let (finished, stdout) = capture(command, b"", GIT_LIMIT, &Cancel::default())?;
        expect_ok(&finished, "git in the sandbox")?;
        Ok(stdout)
    }
}

impl Sandbox for WslSandbox {
    fn create(&self, task: &str, repo: &Path, start: &str, branch: &str) -> Result<()> {
        let bundle = host_git(repo, &["bundle", "create", "-", start])?;
        let finished = self.task_command(&["create", task, branch, start], &bundle, GIT_LIMIT)?;
        expect_ok(&finished, "creating the task in the sandbox")
    }

    fn receive(&self, task: &str, repo: &Path, refs: &[(&str, &str)]) -> Result<()> {
        let mut bundle = vec!["bundle", "create", "-"];
        bundle.extend(refs.iter().map(|(from, _)| *from));
        let bundle = host_git(repo, &bundle)?;
        let specs: Vec<String> = refs
            .iter()
            .map(|(from, name)| format!("+{from}:refs/bigpace/{name}"))
            .collect();
        let mut args = vec!["receive", task];
        args.extend(specs.iter().map(String::as_str));
        let finished = self.task_command(&args, &bundle, GIT_LIMIT)?;
        expect_ok(&finished, "bringing commits into the sandbox")
    }

    fn git(&self, task: &str, args: &[&str]) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.git_bytes(task, args)?).into_owned())
    }

    fn tools(&self, task: &str, tools: &[String]) -> Result<CommandResult> {
        let mut process = wsl("bigpace-task");
        process.args(["tools", task]).args(tools);
        let (finished, output) = capture(process, b"", COMMAND_LIMIT, &self.cancel)?;
        if finished.stderr.contains("bigpace-task:") {
            bail!("could not get the tools: {}", finished.stderr.trim());
        }
        Ok(CommandResult {
            ok: finished.ok(),
            output: String::from_utf8_lossy(&output).into_owned(),
        })
    }

    fn run(&self, task: &str, profile: Profile, command: &str) -> Result<CommandResult> {
        let profile = match profile {
            Profile::Checks => "checks",
            Profile::Setup => "setup",
        };
        let mut process = wsl("bigpace-task");
        process.args(["run", task, profile, command]);
        let (finished, output) = capture(process, b"", COMMAND_LIMIT, &self.cancel)?;
        // The command's output all arrives on stdout; the script's own complaints don't.
        if finished.stderr.contains("bigpace-task:") {
            bail!("could not run in the sandbox: {}", finished.stderr.trim());
        }
        let mut output = String::from_utf8_lossy(&output).into_owned();
        if finished.timed_out {
            output.push_str("\n[stopped: took too long]");
        }
        Ok(CommandResult {
            ok: finished.ok(),
            output,
        })
    }

    fn picture(&self, task: &str, name: &str) -> Result<Option<Vec<u8>>> {
        let mut command = wsl("bigpace-task");
        command.args(["picture", task, name]);
        let (finished, bytes) = capture(command, b"", GIT_LIMIT, &Cancel::default())?;
        // a name that leads nowhere is no picture, and nothing to stop for
        Ok(finished.ok().then_some(bytes))
    }

    fn put(&self, task: &str, path: &str, content: &[u8]) -> Result<()> {
        let finished = self.task_command(&["put", task, path], content, GIT_LIMIT)?;
        expect_ok(&finished, "putting a file into the task")
    }

    fn exclude(&self, task: &str, patterns: &str) -> Result<()> {
        let finished = self.task_command(&["exclude", task], patterns.as_bytes(), GIT_LIMIT)?;
        expect_ok(&finished, "setting excluded files")
    }

    fn export(&self, task: &str, repo: &Path, base_commit: &str, branch: &str) -> Result<()> {
        let range = format!("{base_commit}..refs/heads/{branch}");
        let bundle = self.git_bytes(task, &["bundle", "create", "-", &range])?;
        std::fs::create_dir_all(&self.temp)?;
        let file = self.temp.join(format!("{task}.bundle"));
        std::fs::write(&file, bundle)?;
        let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
        let path = file
            .to_str()
            .context("the temporary path is not valid text")?;
        let fetched = host_git(
            repo,
            &[
                "-c",
                "fetch.fsckObjects=true",
                "fetch",
                "--no-tags",
                path,
                &refspec,
            ],
        );
        let _ = std::fs::remove_file(&file);
        fetched.map(drop)
    }

    fn remove(&self, task: &str) -> Result<()> {
        let finished = self.task_command(&["remove", task], b"", GIT_LIMIT)?;
        expect_ok(&finished, "removing the task from the sandbox")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs the sandbox, so it doesn't run by default: `cargo test -- --ignored`.
    #[test]
    #[ignore = "needs the bigpace WSL distribution"]
    fn arguments_reach_the_sandbox_exactly_as_given() {
        let hostile = [
            "plain",
            "two words",
            "$(touch /tmp/no) `no` ; echo no",
            r#"{"a":"b \"c\"","d":[1]}"#,
            "line one\nline two",
            r"back\slash\",
            "",
            "zażółć – ✓",
        ];
        let mut command = wsl("printf");
        command.arg("%s\\0").args(hostile);
        let (finished, stdout) = capture(command, b"", GIT_LIMIT, &Cancel::default()).unwrap();
        assert!(finished.ok(), "{}", finished.stderr);
        let got: Vec<_> = stdout
            .split(|&b| b == 0)
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect();
        assert_eq!(&got[..hostile.len()], &hostile);
    }

    /// Downloads a real Node the first time, so it needs the network too.
    #[test]
    #[ignore = "needs the bigpace WSL distribution"]
    fn a_fetched_toolchain_is_what_project_commands_find() {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path();
        host_git(repo, &["init", "-q", "-b", "main"]).unwrap();
        let who = ["-c", "user.name=Me", "-c", "user.email=me@example.com"];
        let commit = ["commit", "-q", "--allow-empty", "-m", "start"];
        host_git(repo, &[&who[..], &commit[..]].concat()).unwrap();
        let sandbox = WslSandbox {
            temp: repo.to_path_buf(),
            cancel: Cancel::default(),
        };

        let task = "test-toolchain";
        sandbox.create(task, repo, "main", "work").unwrap();
        let fetched = sandbox.tools(task, &["node@20".into()]).unwrap();
        let ran = sandbox
            .run(task, Profile::Checks, "node --version")
            .unwrap();
        sandbox.remove(task).unwrap();

        assert!(fetched.ok, "{}", fetched.output);
        assert!(ran.output.starts_with("v20."), "{}", ran.output);
    }

    #[test]
    #[ignore = "needs the bigpace WSL distribution"]
    fn later_commits_are_brought_in_and_merged() {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path();
        let who = ["-c", "user.name=Me", "-c", "user.email=me@example.com"];
        let commit = |name: &str, content: &str| {
            std::fs::write(repo.join(name), content).unwrap();
            host_git(repo, &["add", "-A"]).unwrap();
            host_git(repo, &[&who[..], &["commit", "-qm", name]].concat()).unwrap();
        };
        host_git(repo, &["init", "-q", "-b", "main"]).unwrap();
        commit("a.txt", "one");
        let sandbox = WslSandbox {
            temp: repo.to_path_buf(),
            cancel: Cancel::default(),
        };
        let task = "test-merge";
        // a folder can start from a ref of the app's own, as one for a review does
        host_git(repo, &["update-ref", "refs/bigpace/pull/7", "HEAD"]).unwrap();
        sandbox
            .create(task, repo, "refs/bigpace/pull/7", "work")
            .unwrap();
        let folder = crate::git::Repo {
            sandbox: &sandbox,
            task: task.into(),
            keep_out: Vec::new(),
        };
        sandbox.put(task, "a.txt", b"mine").unwrap();
        folder.stage_and_compare("HEAD").unwrap();
        folder.commit(("Me", "me@example.com"), "mine").unwrap();

        commit("a.txt", "theirs");
        sandbox
            .receive(task, repo, &[("refs/heads/main", "base")])
            .unwrap();
        let conflicts = folder
            .start_merge(("Me", "me@example.com"), "refs/bigpace/base", false)
            .unwrap();
        assert_eq!(conflicts, ["a.txt"]);
        folder.merge_base("refs/bigpace/base", "HEAD").unwrap();
        assert!(folder.merging());
        let marked = folder.staged_tree().unwrap();
        assert!(folder.show(&marked, "a.txt").unwrap().contains("<<<<<<< "));
        folder.abort_merge().unwrap();
        assert!(!folder.merging());

        host_git(repo, &["reset", "-q", "--hard", "HEAD~1"]).unwrap();
        commit("b.txt", "new");
        sandbox
            .receive(task, repo, &[("refs/heads/main", "base")])
            .unwrap();
        let conflicts = folder
            .start_merge(("Me", "me@example.com"), "refs/bigpace/base", false)
            .unwrap();
        assert!(conflicts.is_empty());
        folder.commit(("Me", "me@example.com"), "merge").unwrap();
        assert!(folder.contains("refs/bigpace/base"));
        sandbox.remove(task).unwrap();
    }
}
