use std::cell::RefCell;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::agent::{AgentEnd, AgentReport, AgentRequest, Usage};
use crate::github::Gh;
use crate::pipeline::tests::LocalSandbox;

/// Finds the same thing in every change, and keeps what it was shown.
#[derive(Default)]
struct Reviewing {
    /// Each run's prompt and instructions.
    shown: RefCell<Vec<(String, String)>>,
}

impl AgentRunner for Reviewing {
    fn run(&self, request: &AgentRequest, _: &mut dyn FnMut(&str)) -> Result<AgentReport> {
        assert_eq!(request.role, Role::Reviewer);
        self.shown
            .borrow_mut()
            .push((request.prompt.clone(), request.instructions.clone()));
        let answer: Value = json!({"summary": "one problem",
        "done_when": [{"met": true, "evidence": "it is there"}],
        "findings": [
            {"blocking": true, "file": "a.txt", "description": "it breaks"},
            {"blocking": false, "file": "a.txt", "description": "a nit"},
        ]});
        Ok(AgentReport {
            end: AgentEnd::Ok(answer),
            usage: Some(Usage {
                five_hour_start: 0.10,
                five_hour: 0.13,
                seven_day: 0.0,
                resets_at: 1,
            }),
            spent: None,
            looked_up: Vec::new(),
            unreached: Vec::new(),
        })
    }
}

/// A repository with a change on top of its first commit, and a bench with one case about it.
struct Fixture {
    folder: TempDir,
    store: Store,
    sandbox: LocalSandbox,
}

impl Fixture {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path().join("project");
        fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| projects::git(&repo, args).unwrap();
        let commit = |message: &str| {
            git(&["add", "-A"]);
            let who = ["-c", "user.name=Me", "-c", "user.email=me@example.com"];
            git(&[&who[..], &["commit", "-qm", message, "--no-gpg-sign"]].concat());
            git(&["rev-parse", "HEAD"])
        };
        git(&["init", "-q", "-b", "main"]);
        fs::write(repo.join("CLAUDE.md"), "Answer like a poet.").unwrap();
        let from = commit("start");
        fs::write(repo.join("a.txt"), "broken\n").unwrap();
        let to = commit("change");
        // the branch has moved on since: the case is still about its two commits
        fs::write(repo.join("a.txt"), "fixed\n").unwrap();
        commit("fix");

        let bench = folder.path().join("bench");
        fs::create_dir_all(bench.join("cases")).unwrap();
        let case = json!({"repo": repo, "from": from, "to": to,
            "checks": {"setup": null, "test": "test", "others": []},
            "title": "Add a", "description": "Add the file.", "done_when": ["a is there"],
            "mistakes": ["it is broken"]});
        fs::write(bench.join("cases/first.json"), case.to_string()).unwrap();

        let store = Store::open(&bench.join("bigpace.db")).unwrap();
        let sandbox = LocalSandbox::new(folder.path().join("sandbox"));
        Self {
            folder,
            store,
            sandbox,
        }
    }

    fn run(&self, agent: &Reviewing, only: &[&str], budget: f64) -> Result<Vec<Outcome>> {
        let only: Vec<String> = only.iter().map(|name| name.to_string()).collect();
        let folder = self.folder.path().join("bench");
        Bench {
            folder: &folder,
            store: &self.store,
            sandbox: &self.sandbox,
            agent,
            forge: &Gh,
            say: &|_| {},
        }
        .run(&only, "before", budget)
    }
}

#[test]
fn a_case_is_reviewed_as_a_task_would_be() {
    let fixture = Fixture::new();
    let agent = Reviewing::default();
    let done = fixture.run(&agent, &[], 25.0).unwrap();

    assert_eq!(done.len(), 1);
    assert_eq!(done[0].case, "first");
    assert_eq!(done[0].blocking(), 1);
    assert!(!done[0].passed);
    assert_eq!(done[0].points.round(), 3.0);
    assert_eq!(done[0].model, "opus");

    let shown = agent.shown.borrow();
    let (prompt, instructions) = &shown[0];
    assert!(prompt.contains("+broken"), "the change as it was: {prompt}");
    assert!(!prompt.contains("fixed"), "not what came after it");
    assert!(prompt.contains("test: passed"), "{prompt}");
    assert!(instructions.contains("You review a change"));
    assert!(instructions.contains("Answer like a poet."));

    let folder = fixture.folder.path().join("bench");
    assert_eq!(outcomes(&folder).unwrap().len(), 1);
    assert_eq!(fixture.sandbox.removed(), ["t-9000001"]);
}

#[test]
fn it_stops_once_its_share_of_the_window_is_used() {
    let fixture = Fixture::new();
    let agent = Reviewing::default();
    fixture.run(&agent, &[], 5.0).unwrap();
    // three of five points are used: there is room to start one more, and none after that
    assert_eq!(fixture.run(&agent, &["first"], 5.0).unwrap().len(), 1);
    assert_eq!(fixture.run(&agent, &[], 5.0).unwrap().len(), 0);
    assert_eq!(agent.shown.borrow().len(), 2);
    // each run is kept, under a number of its own
    let folder = fixture.folder.path().join("bench");
    assert_eq!(used(&outcomes(&folder).unwrap()).round(), 6.0);
    assert_eq!(fixture.sandbox.removed(), ["t-9000001", "t-9000002"]);
}

#[test]
fn a_case_that_is_not_there_is_said_before_anything_runs() {
    let fixture = Fixture::new();
    let agent = Reviewing::default();
    let error = fixture.run(&agent, &["second"], 25.0).unwrap_err();
    assert!(error.to_string().contains("no case called second"));
    assert!(agent.shown.borrow().is_empty());
}
