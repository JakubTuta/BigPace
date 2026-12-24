//! `bigpace task add --from`, run as a person would run it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn git(folder: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        text(&output.stderr)
    );
}

/// A repository with a branch besides main, and a data folder with it added as a project.
struct Setup {
    data: PathBuf,
}

impl Setup {
    fn new(name: &str) -> Self {
        let folder =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let repo = folder.join("project");
        fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.name", "Me"]);
        git(&repo, &["config", "user.email", "me@example.com"]);
        git(&repo, &["config", "commit.gpgsign", "false"]);
        fs::write(repo.join("readme.txt"), "a project").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "start"]);
        git(&repo, &["branch", "half-done"]);
        let setup = Self {
            data: folder.join("data"),
        };
        let repo = repo.to_str().unwrap();
        let added = setup.run(&[
            "project", "add", repo, "--name", "demo", "--test", "true", "--yes",
        ]);
        assert!(added.status.success(), "{}", text(&added.stderr));
        setup
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_bigpace"))
            .args(args)
            .env("BIGPACE_HOME", &self.data)
            .output()
            .unwrap()
    }

    fn add(&self, from: &str) -> Output {
        self.run(&[
            "task",
            "add",
            "--project",
            "demo",
            "--title",
            "Finish it",
            "--description",
            "Finish what I started.",
            "--done-when",
            "it works",
            "--from",
            from,
        ])
    }
}

#[test]
fn a_task_can_be_added_from_a_branch() {
    let setup = Setup::new("from-a-branch");
    let added = setup.add("half-done");
    assert!(added.status.success(), "{}", text(&added.stderr));
    let shown = setup.run(&["task", "show", "1"]);
    assert!(shown.status.success(), "{}", text(&shown.stderr));
    let shown = text(&shown.stdout);
    assert!(shown.contains("half-done"), "{shown}");
}

#[test]
fn a_branch_that_does_not_exist_is_refused_by_name() {
    let setup = Setup::new("from-no-branch");
    let added = setup.add("nowhere");
    assert!(!added.status.success());
    let said = text(&added.stderr);
    assert!(said.contains("there is no branch called nowhere"), "{said}");
    let listed = text(&setup.run(&["task", "list"]).stdout);
    assert!(listed.trim().is_empty(), "{listed}");
}
