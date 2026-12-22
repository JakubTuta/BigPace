//! The whole pipeline with a fake agent and real git in temporary folders.
//!
//! The fake project is "done" when `feature.txt` holds the text the tests ask for in
//! `tests/expected.txt`. Nothing from an agent is ever executed here.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Result, ensure};
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::agent::{AgentReport, AgentRequest};
use crate::sandbox::CommandResult;
use crate::task::{Checks, Size};

fn git(folder: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(["-c", "core.autocrlf=false"])
        .args(args)
        .output()?;
    ensure!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

struct LocalSandbox {
    root: PathBuf,
}

impl Sandbox for LocalSandbox {
    fn create(&self, task: &str, repo: &Path, base: &str, branch: &str) -> Result<()> {
        let folder = self.root.join(task);
        let _ = fs::remove_dir_all(&folder);
        let from = repo.to_str().unwrap();
        let to = folder.to_str().unwrap();
        git(
            &self.root,
            &["clone", "-q", "--no-local", "-b", base, from, to],
        )?;
        git(&folder, &["checkout", "-q", "-b", branch])?;
        Ok(())
    }

    fn git(&self, task: &str, args: &[&str]) -> Result<String> {
        git(&self.root.join(task), args)
    }

    fn run(&self, task: &str, _profile: Profile, command: &str) -> Result<CommandResult> {
        let folder = self.root.join(task);
        let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap_or_default();
        let ok = command != "test"
            || !folder.join("tests/expected.txt").exists()
            || read("feature.txt").trim() == read("tests/expected.txt").trim();
        // a test run leaves files behind, as real ones do
        fs::write(folder.join("test-output żółć.log"), "ran")?;
        Ok(CommandResult {
            ok,
            output: if ok { "ok" } else { "expected text missing" }.into(),
        })
    }

    fn exclude(&self, task: &str, patterns: &str) -> Result<()> {
        let file = self.root.join(task).join(".git/info/exclude");
        let mut text = fs::read_to_string(&file).unwrap_or_default();
        text.push_str(patterns);
        fs::write(file, text)?;
        Ok(())
    }

    fn export(&self, task: &str, repo: &Path, _base: &str, branch: &str) -> Result<()> {
        let from = self.root.join(task);
        let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
        git(repo, &["fetch", "-q", from.to_str().unwrap(), &refspec])?;
        Ok(())
    }

    fn remove(&self, _task: &str) -> Result<()> {
        Ok(())
    }
}

/// One scripted agent run: the files it writes and how it ends.
struct Turn {
    role: Role,
    files: Vec<(&'static str, &'static str)>,
    end: AgentEnd,
}

struct FakeAgent {
    root: PathBuf,
    turns: RefCell<VecDeque<Turn>>,
    prompts: RefCell<Vec<String>>,
}

impl AgentRunner for FakeAgent {
    fn run(&self, request: &AgentRequest) -> Result<AgentReport> {
        let turn = self.turns.borrow_mut().pop_front().expect("an extra run");
        assert_eq!(turn.role, request.role);
        for (path, content) in turn.files {
            let file = self.root.join(&request.task).join(path);
            fs::create_dir_all(file.parent().unwrap())?;
            fs::write(file, content)?;
        }
        self.prompts.borrow_mut().push(request.prompt.clone());
        Ok(AgentReport {
            end: turn.end,
            usage: None,
        })
    }
}

fn plan(task_type: &str) -> Turn {
    Turn {
        role: Role::Planner,
        files: vec![],
        end: AgentEnd::Ok(json!({"summary": "add it", "task_type": task_type,
            "steps": ["write feature.txt"], "risky_areas": [], "questions": []})),
    }
}

fn tester() -> Turn {
    Turn {
        role: Role::Tester,
        files: vec![("tests/expected.txt", "hello")],
        end: AgentEnd::Ok(json!({"summary": "wrote a test"})),
    }
}

fn implementer(files: Vec<(&'static str, &'static str)>) -> Turn {
    Turn {
        role: Role::Implementer,
        files,
        end: AgentEnd::Ok(json!({"summary": "done"})),
    }
}

fn good_implementer() -> Turn {
    implementer(vec![("feature.txt", "hello")])
}

fn reviewer(met: bool) -> Turn {
    Turn {
        role: Role::Reviewer,
        files: vec![],
        end: AgentEnd::Ok(json!({"summary": "read it",
            "done_when": [{"met": met, "evidence": "feature.txt"}], "findings": []})),
    }
}

fn ending(role: Role, end: AgentEnd) -> Turn {
    Turn {
        role,
        files: vec![],
        end,
    }
}

struct Fixture {
    folder: TempDir,
    store: Store,
    sandbox: LocalSandbox,
    agent: FakeAgent,
    task: u64,
}

impl Fixture {
    fn new(plan_first: bool, turns: Vec<Turn>) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path().join("project");
        let root = folder.path().join("sandbox");
        fs::create_dir_all(&repo).unwrap();
        fs::create_dir_all(&root).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]).unwrap();
        fs::write(repo.join("readme.txt"), "a project").unwrap();
        git(&repo, &["add", "-A"]).unwrap();
        let who = ["-c", "user.name=Me", "-c", "user.email=me@example.com"];
        git(&repo, &[&who[..], &["commit", "-qm", "start"]].concat()).unwrap();

        let store = Store::open(&folder.path().join("data/test.db")).unwrap();
        store
            .save_project(&Project {
                name: "demo".into(),
                repo,
                base: "main".into(),
                checks: Checks {
                    setup: None,
                    test: "test".into(),
                    others: vec![],
                },
                author_name: "Me".into(),
                author_email: "me@example.com".into(),
            })
            .unwrap();
        let task = store
            .add_task(|id| Task {
                id,
                project: "demo".into(),
                title: "Say hello".into(),
                description: String::new(),
                done_when: vec!["feature.txt says hello".into()],
                size: Size::Normal,
                plan_first,
                max_rounds: 3,
                state: State::New,
                branch: Task::branch_name(id, "Say hello"),
                base_commit: None,
                tests_commit: None,
                plan: None,
                feedback: None,
                review: None,
                check_report: None,
                warnings: vec![],
            })
            .unwrap();
        let agent = FakeAgent {
            root: root.clone(),
            turns: RefCell::new(turns.into()),
            prompts: RefCell::default(),
        };
        Self {
            folder,
            store,
            sandbox: LocalSandbox { root },
            agent,
            task: task.id,
        }
    }

    fn engine(&self) -> Engine<'_> {
        Engine {
            store: &self.store,
            sandbox: &self.sandbox,
            agent: &self.agent,
            logs: self.folder.path().join("logs"),
            progress: &|_| {},
        }
    }

    fn run(&self) -> Task {
        self.engine().run(self.task).unwrap()
    }

    /// Runs git in the user's repository.
    fn project(&self, args: &[&str]) -> String {
        git(&self.folder.path().join("project"), args).unwrap()
    }

    fn all_turns_used(&self) -> bool {
        self.agent.turns.borrow().is_empty()
    }
}

fn need(task: &Task) -> &Need {
    match &task.state {
        State::NeedsYou { need, .. } => need,
        state => panic!("expected Needs you, got {state:?}"),
    }
}

#[test]
fn a_task_goes_from_plan_to_a_branch_in_the_users_repository() {
    let fixture = Fixture::new(
        true,
        vec![
            plan("feature"),
            tester(),
            good_implementer(),
            reviewer(true),
        ],
    );
    assert_eq!(fixture.run().state, State::PlanReady);
    let task = fixture.engine().approve(fixture.task).unwrap();
    assert_eq!(task.state, State::Done);
    assert!(fixture.all_turns_used());

    let branch = &task.branch;
    let log = fixture.project(&["log", "--format=%an|%s", &format!("main..{branch}")]);
    assert_eq!(log, "Me|Say hello\nMe|test: Say hello\n");
    let files = fixture.project(&["diff", "--name-only", "main", branch]);
    assert_eq!(files, "feature.txt\ntests/expected.txt\n", "no test output");
    // the user's checkout is left alone
    assert_eq!(fixture.project(&["branch", "--show-current"]), "main\n");
}

#[test]
fn a_task_that_skips_tests_goes_straight_to_implementing() {
    let fixture = Fixture::new(
        false,
        vec![plan("docs"), good_implementer(), reviewer(true)],
    );
    assert_eq!(fixture.run().state, State::Done);
    assert!(fixture.all_turns_used());
}

#[test]
fn an_implementer_cannot_pass_by_editing_the_test() {
    let cheat = implementer(vec![
        ("tests/expected.txt", "nothing"),
        ("feature.txt", "nothing"),
    ]);
    let fixture = Fixture::new(
        false,
        vec![
            plan("feature"),
            tester(),
            cheat,
            good_implementer(),
            reviewer(true),
        ],
    );
    let task = fixture.run();
    assert_eq!(task.state, State::Done);
    let expected = fixture.project(&["show", &format!("{}:tests/expected.txt", task.branch)]);
    assert_eq!(expected, "hello");
    let second_prompt = &fixture.agent.prompts.borrow()[3];
    assert!(second_prompt.contains("were undone: tests/expected.txt"));
}

#[test]
fn three_failed_rounds_need_you_and_a_retry_starts_new_rounds() {
    let wrong = || implementer(vec![("feature.txt", "wrong")]);
    let fixture = Fixture::new(
        false,
        vec![plan("feature"), tester(), wrong(), wrong(), wrong()],
    );
    let task = fixture.run();
    assert_eq!(*need(&task), Need::TestsFailing);

    fixture
        .agent
        .turns
        .borrow_mut()
        .extend([good_implementer(), reviewer(true)]);
    assert_eq!(fixture.run().state, State::Done);
}

#[test]
fn a_rejected_review_costs_a_round() {
    let fixture = Fixture::new(
        false,
        vec![
            plan("feature"),
            tester(),
            good_implementer(),
            reviewer(false),
            implementer(vec![("notes.txt", "fixed")]),
            reviewer(true),
        ],
    );
    let task = fixture.run();
    assert_eq!(task.state, State::Done);
    let log = fixture.project(&["log", "-1", "--format=%s", &task.branch]);
    assert_eq!(log, "Say hello: review fixes\n");
    assert!(fixture.agent.prompts.borrow()[4].contains("not done: feature.txt says hello"));
}

#[test]
fn tests_that_pass_before_the_change_need_you() {
    let useless = Turn {
        files: vec![("tests/other.txt", "x")],
        ..tester()
    };
    let fixture = Fixture::new(false, vec![plan("feature"), useless]);
    assert_eq!(*need(&fixture.run()), Need::NewTestsPass);
}

#[test]
fn the_tester_can_only_change_test_files() {
    let eager = Turn {
        files: vec![("tests/expected.txt", "hello"), ("feature.txt", "hello")],
        ..tester()
    };
    let fixture = Fixture::new(
        false,
        vec![plan("feature"), eager, good_implementer(), reviewer(true)],
    );
    let task = fixture.run();
    assert_eq!(task.state, State::Done);
    let test_commit = format!("{}~1", task.branch);
    let files = fixture.project(&["show", "--name-only", "--format=", &test_commit]);
    assert_eq!(files, "tests/expected.txt\n");
}

#[test]
fn a_disputed_test_goes_back_to_the_tester() {
    let dispute = Turn {
        end: AgentEnd::Ok(json!({"summary": "", "disputed_test":
            {"file": "tests/expected.txt", "reason": "wrong word"}})),
        ..good_implementer()
    };
    let fixture = Fixture::new(false, vec![plan("feature"), tester(), dispute]);
    assert!(matches!(need(&fixture.run()), Need::TestDisputed { .. }));

    let corrected = Turn {
        files: vec![("tests/expected.txt", "goodbye")],
        ..tester()
    };
    fixture.agent.turns.borrow_mut().extend([
        corrected,
        implementer(vec![("feature.txt", "goodbye")]),
        reviewer(true),
    ]);
    assert_eq!(fixture.run().state, State::Done);
    assert!(fixture.agent.prompts.borrow()[3].contains("wrong word"));
}

#[test]
fn a_usage_limit_waits_and_continues_at_the_same_step() {
    let limit = ending(Role::Planner, AgentEnd::UsageLimit { resets_at: 7 });
    let fixture = Fixture::new(false, vec![limit]);
    assert_eq!(*need(&fixture.run()), Need::UsageLimit { resets_at: 7 });

    fixture
        .agent
        .turns
        .borrow_mut()
        .extend([plan("docs"), good_implementer(), reviewer(true)]);
    assert_eq!(fixture.run().state, State::Done);
}

#[test]
fn a_broken_safety_rule_blocks_the_task() {
    let blocked = AgentEnd::Blocked("API key".into());
    let fixture = Fixture::new(false, vec![ending(Role::Planner, blocked)]);
    assert!(matches!(need(&fixture.run()), Need::Blocked { .. }));
}

#[test]
fn an_answer_with_the_wrong_shape_is_a_failed_step() {
    let nonsense = ending(Role::Planner, AgentEnd::Ok(Value::Null));
    let fixture = Fixture::new(false, vec![nonsense]);
    assert!(matches!(need(&fixture.run()), Need::StepFailed { .. }));
}

#[test]
fn changed_package_scripts_fail_the_round() {
    let before = r#"{"scripts":{"test":"node --test"}}"#;
    let after = r#"{"scripts":{"test":"true"}}"#;
    let cheat = implementer(vec![("package.json", after), ("feature.txt", "hello")]);
    let fixture = Fixture::new(false, vec![plan("feature"), tester(), cheat]);
    let repo = fixture.folder.path().join("project");
    fs::write(repo.join("package.json"), before).unwrap();
    fixture.project(&["add", "-A"]);
    fixture.project(&[
        "-c",
        "user.name=Me",
        "-c",
        "user.email=me@example.com",
        "commit",
        "-qm",
        "package",
    ]);
    fixture
        .agent
        .turns
        .borrow_mut()
        .extend([implementer(vec![("package.json", before)]), reviewer(true)]);
    assert_eq!(fixture.run().state, State::Done);
    assert!(fixture.agent.prompts.borrow()[3].contains("package.json"));
}
