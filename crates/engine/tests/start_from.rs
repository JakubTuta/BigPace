//! What the app is given to choose and show the branch a task starts from.
//!
//! The answers are read as JSON, which is what the screens get.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use bigpace_engine::detail;
use bigpace_engine::newtask::{self, NewTask};
use bigpace_engine::projects::{self, NewProject};
use bigpace_engine::state::State;
use bigpace_engine::store::Store;
use bigpace_engine::task::Project;
use serde_json::Value;

fn git(repo: &Path, args: &[&str]) {
    let done = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&done.stderr)
    );
}

/// A repository with one commit and these branches beside `main`.
fn repository(folder: &Path, name: &str, branches: &[&str]) -> PathBuf {
    let repo = folder.join(name);
    fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Me"]);
    git(&repo, &["config", "user.email", "me@example.com"]);
    git(&repo, &["config", "commit.gpgsign", "false"]);
    git(&repo, &["config", "tag.gpgsign", "false"]);
    fs::write(repo.join("package.json"), r#"{"scripts":{"test":"x"}}"#).unwrap();
    git(&repo, &["add", "package.json"]);
    git(&repo, &["commit", "-qm", "start"]);
    for branch in branches {
        git(&repo, &["branch", branch]);
    }
    repo
}

/// Adds the repository as a project whose tasks start from `base`.
fn add(store: &Store, repo: &Path, base: &str) -> Project {
    let found = projects::inspect(repo).unwrap();
    let new = NewProject {
        repo: found.repo,
        name: found.name,
        base: base.into(),
        checks: found.checks,
        finish: None,
        dev_branch: None,
        gate: Default::default(),
    };
    let project = projects::build(new, &|| anyhow::bail!("not on GitHub")).unwrap();
    projects::add(store, &project).unwrap();
    project
}

/// A store with the project "thing", whose base branch is `zeta`: not the first by name.
fn fixture(branches: &[&str]) -> (tempfile::TempDir, Store, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("test.db")).unwrap();
    let repo = repository(folder.path(), "thing", branches);
    add(&store, &repo, "zeta");
    (folder, store, repo)
}

/// The branches the New task form offers for a project.
fn offered(store: &Store, project: &str) -> Vec<String> {
    let options = serde_json::to_value(newtask::options(store).unwrap()).unwrap();
    let projects = options["projects"].as_array().unwrap();
    let found = projects
        .iter()
        .find(|offered| offered["name"] == project)
        .unwrap_or_else(|| panic!("no project with a name and branches: {options}"));
    serde_json::from_value(found["branches"].clone())
        .unwrap_or_else(|error| panic!("{project} has no list of branches: {error}"))
}

fn new_task(from: &str) -> NewTask {
    NewTask {
        project: "thing".into(),
        title: "Finish it".into(),
        description: "Finish what I started.".into(),
        done_when: vec!["it works".into()],
        issue: None,
        note: String::new(),
        copy_of: None,
        from_branch: Some(from.into()),
        finish: None,
    }
}

#[test]
fn a_projects_branches_are_offered_with_the_base_first_and_without_the_tasks_ones() {
    let (_folder, store, _repo) = fixture(&[
        "zeta",
        "alpha",
        "feature/x",
        "agent/t-1-hello",
        "agent/other",
    ]);

    let branches = offered(&store, "thing");
    assert_eq!(
        branches.first().map(String::as_str),
        Some("zeta"),
        "{branches:?}"
    );
    let mut others = branches[1..].to_vec();
    others.sort();
    assert_eq!(others, ["alpha", "feature/x", "main"]);
}

#[test]
fn a_branch_named_like_a_tag_is_offered_by_its_own_name_and_can_be_chosen() {
    let (_folder, store, repo) = fixture(&["zeta", "alpha"]);
    git(&repo, &["tag", "alpha"]);
    git(&repo, &["tag", "zeta"]);

    let mut branches = offered(&store, "thing");
    branches.sort();
    assert_eq!(branches, ["alpha", "main", "zeta"]);
    for branch in &branches {
        newtask::create(&store, new_task(branch)).unwrap();
    }
}

#[test]
fn a_project_whose_folder_is_gone_offers_its_base_and_the_others_keep_theirs() {
    let (folder, store, _repo) = fixture(&["zeta"]);
    let gone = Project {
        name: "gone".into(),
        repo: folder.path().join("nowhere"),
        base: "trunk".into(),
        ..store.project("thing").unwrap()
    };
    store.save_project(&gone).unwrap();

    assert_eq!(offered(&store, "gone"), ["trunk"]);
    assert_eq!(offered(&store, "thing"), ["zeta", "main"]);
}

#[test]
fn a_task_shown_in_the_form_names_its_branch_unless_it_is_the_base() {
    let (_folder, store, _repo) = fixture(&["zeta", "mine"]);
    let shown = |from: &str| {
        let id = newtask::create(&store, new_task(from)).unwrap().id;
        newtask::form(&store, id).unwrap().from_branch
    };

    assert_eq!(shown("mine").as_deref(), Some("mine"));
    assert_eq!(shown(""), None);
    // the command line can name the base branch
    assert_eq!(shown("zeta"), None);
}

/// What the open task says under "Starts from" among its settings.
fn starts_from(store: &Store, logs: &Path, from: &str) -> Option<String> {
    let id = newtask::create(store, new_task(from)).unwrap().id;
    // there are no settings to show before setup
    store
        .update_task(id, |task| {
            task.state = State::Ready;
            Ok(())
        })
        .unwrap();
    let seen = serde_json::to_value(detail::detail(store, logs, id, 0).unwrap()).unwrap();
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let facts: Vec<Value> = list(&seen["tabs"])
        .iter()
        .flat_map(|tab| list(&tab["parts"]))
        .flat_map(|part| list(&part["blocks"]))
        .flat_map(|block| list(&block["facts"]))
        .collect();
    assert!(
        facts.iter().any(|fact| fact["name"] == "Size"),
        "the settings are not there: {seen}"
    );
    facts
        .iter()
        .find(|fact| fact["name"] == "Starts from")
        .map(|fact| fact["value"].as_str().unwrap().to_string())
}

#[test]
fn a_tasks_settings_name_the_branch_it_starts_from_when_it_is_not_the_base() {
    let (folder, store, _repo) = fixture(&["zeta", "mine"]);
    let logs = folder.path();

    assert_eq!(starts_from(&store, logs, "mine").as_deref(), Some("mine"));
    // `main` is an ordinary branch here: the base is `zeta`
    assert_eq!(starts_from(&store, logs, "main").as_deref(), Some("main"));
    assert_eq!(starts_from(&store, logs, ""), None);
    assert_eq!(starts_from(&store, logs, "zeta"), None);
}
