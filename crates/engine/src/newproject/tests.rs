use std::cell::RefCell;
use std::collections::VecDeque;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::agent::{AgentEnd, AgentReport, AgentRequest};
use crate::pipeline::tests::{FakeForge, LocalSandbox};
use crate::settings::Settings;

struct Run {
    model: &'static str,
    effort: Effort,
    prompt: String,
}

/// Answers in the order it is given, and keeps what it was asked.
#[derive(Default)]
struct Founder {
    answers: RefCell<VecDeque<Value>>,
    asked: RefCell<Vec<Run>>,
}

impl AgentRunner for Founder {
    fn run(&self, request: &AgentRequest, started: &mut dyn FnMut(&str)) -> Result<AgentReport> {
        self.asked.borrow_mut().push(Run {
            model: request.model,
            effort: request.effort,
            prompt: request.prompt.clone(),
        });
        started("session-1");
        let answer = self.answers.borrow_mut().pop_front().expect("one run more");
        Ok(AgentReport {
            end: AgentEnd::Ok(answer),
            usage: None,
            spent: None,
            looked_up: Vec::new(),
            unreached: Vec::new(),
        })
    }
}

struct Setting {
    folder: TempDir,
    store: Store,
    sandbox: LocalSandbox,
    agent: Founder,
    forge: FakeForge,
}

fn setting() -> Setting {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("test.db")).unwrap();
    let settings = Settings {
        starting_point: "TypeScript, and tests with Vitest.".into(),
        ..Settings::default()
    };
    store.save_settings(&settings).unwrap();
    Setting {
        sandbox: LocalSandbox::new(folder.path().join("sandbox")),
        agent: Founder::default(),
        forge: FakeForge::new(),
        store,
        folder,
    }
}

impl Setting {
    fn logs(&self) -> PathBuf {
        self.folder.path().join("logs")
    }

    fn form(&self, name: &str) -> Form {
        Form {
            idea: "A place for our recipes.".into(),
            name: name.into(),
            parent: self.folder.path().join("code"),
            like: None,
            github: true,
            model: Model::Sonnet,
            effort: Effort::Low,
        }
    }

    fn answers(&self, answer: Value) {
        self.agent.answers.borrow_mut().push_back(answer);
    }

    fn run(&self, pending: Pending) -> Draft {
        let data = self.folder.path();
        let cancel = Cancel::default();
        run(
            &self.store,
            &self.sandbox,
            &self.agent,
            pending,
            data,
            &cancel,
            100,
        )
        .unwrap();
        self.store.new_project().unwrap().unwrap()
    }

    fn create(&self, chosen: Chosen) -> Result<String> {
        let login = || Ok("Me".to_string());
        let author = Some(("Me", "me@example.com"));
        create_as(
            &self.store,
            &self.forge,
            &login,
            &self.logs(),
            chosen,
            author,
        )
    }

    /// A draft with its plan.
    fn planned(&self, form: Form) {
        self.answers(json!({"questions": []}));
        self.answers(plan());
        let pending = begin(&self.store, &self.logs(), form).unwrap();
        assert!(self.run(pending).plan.is_some());
    }
}

fn plan() -> Value {
    json!({
        "tools": "TypeScript with Vitest.",
        "setup": "npm ci",
        "test": "npm test",
        "claude_md": "# recipes\n\n- Every change has tests.",
        "tasks": [
            {"title": "Set up the app", "description": "The frame.", "done_when": ["npm test passes"]},
            {"title": "Add recipes", "description": "A form.", "done_when": ["A recipe is saved"]},
        ],
    })
}

fn chosen() -> Chosen {
    let plan: Plan = serde_json::from_value(plan()).unwrap();
    Chosen {
        claude_md: plan.claude_md,
        setup: plan.setup,
        test: plan.test,
        tasks: plan.tasks,
        finish: Finish::PullRequest,
        trusted: true,
    }
}

#[test]
fn it_asks_what_it_has_to_then_plans_with_the_answers() {
    let setting = setting();
    setting.answers(json!({"questions": [
        {"question": "Who uses it?", "answers": ["Family", "Anyone"]},
        {"question": "Where does it run?", "answers": ["A website"]},
    ]}));
    let pending = begin(&setting.store, &setting.logs(), setting.form("recipes")).unwrap();
    assert!(drafting(&setting.logs()));
    let asked = crate::notices::quit_question(&setting.store, 0, drafting(&setting.logs()));
    assert!(asked.unwrap().unwrap().contains("new project"));
    let draft = setting.run(pending);
    assert_eq!(draft.questions.as_ref().unwrap().len(), 2);
    assert_eq!(draft.plan, None);
    assert!(!drafting(&setting.logs()));

    setting.answers(plan());
    let pending = reply(&setting.store, &setting.logs(), vec!["Family".into()]).unwrap();
    let draft = setting.run(pending);
    assert_eq!(draft.plan.unwrap().tasks.len(), 2);

    let asked = setting.agent.asked.borrow();
    assert_eq!((asked[0].model, asked[0].effort), ("sonnet", Effort::Low));
    assert!(asked[0].prompt.contains("tests with Vitest"));
    assert!(asked[1].prompt.contains("Who uses it? Family"));
    assert!(asked[1].prompt.contains("Where does it run? You choose."));
}

#[test]
fn a_run_that_fails_leaves_the_draft_to_try_again() {
    let setting = setting();
    setting.answers(json!({"questions": "not a list"}));
    let pending = begin(&setting.store, &setting.logs(), setting.form("recipes")).unwrap();
    let draft = setting.run(pending);
    assert!(draft.failed.is_some());
    assert_eq!(draft.form.idea, "A place for our recipes.");
}

#[test]
fn going_back_passes_over_questions_that_were_never_asked() {
    let setting = setting();
    setting.planned(setting.form("recipes"));
    back(&setting.store, &setting.logs()).unwrap();
    let draft = setting.store.new_project().unwrap().unwrap();
    assert_eq!((draft.plan, draft.questions), (None, None));
}

#[test]
fn a_name_has_to_work_as_a_folder_and_a_repository() {
    for name in [
        "",
        "a b",
        "../x",
        ".hidden",
        "-x",
        "end.",
        "CON",
        "com1.txt",
        &"a".repeat(61),
    ] {
        assert!(check_name(name).is_err(), "{name}");
    }
    for name in ["recipes", "my-app_2.0", "console"] {
        check_name(name).unwrap();
    }
}

#[test]
fn a_folder_with_something_in_it_is_left_alone() {
    let setting = setting();
    let folder = setting.folder.path().join("code").join("recipes");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("mine.txt"), "keep").unwrap();
    assert!(begin(&setting.store, &setting.logs(), setting.form("recipes")).is_err());
}

#[test]
fn creating_makes_the_folder_the_repository_and_the_tasks_in_their_order() {
    let setting = setting();
    setting.planned(setting.form("recipes"));
    assert_eq!(setting.create(chosen()).unwrap(), "recipes");

    let folder = setting.folder.path().join("code").join("recipes");
    let log = git(&folder, &["log", "--format=%an: %B"]).unwrap();
    assert_eq!(log, "Me: Start the project");
    let files = git(&folder, &["ls-files"]).unwrap();
    assert_eq!(files, "CLAUDE.md\nREADME.md");
    assert_eq!(setting.forge.created(), ["recipes"]);

    let project = setting.store.project("recipes").unwrap();
    assert!(project.trusted);
    assert_eq!(project.gate, Gate::SetUp);
    assert_eq!(project.github.as_deref(), Some("me/recipes"));
    assert_eq!(project.dev_branch.as_deref(), Some("dev/me"));
    assert_eq!(project.agreed.unwrap().test, "npm test");
    // no notes to write from an empty project
    assert!(setting.store.memory("recipes").unwrap().is_some());

    let tasks = setting.store.tasks().unwrap();
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[1].after, Some(tasks[0].id));
    assert!(
        tasks
            .iter()
            .all(|task| task.queue.as_deref() == Some("recipes"))
    );
    assert!(tasks.iter().all(|task| task.state == State::SettingUp));
    assert_eq!(setting.store.new_project().unwrap(), None);
}

#[test]
fn nothing_is_left_behind_where_github_refuses() {
    let setting = setting();
    setting.planned(setting.form("recipes"));
    setting.forge.refuse_repositories();
    assert!(setting.create(chosen()).is_err());
    assert!(!setting.folder.path().join("code").join("recipes").exists());
    assert!(setting.store.projects().unwrap().is_empty());
    // the plan is still there to press again
    assert!(setting.store.new_project().unwrap().unwrap().plan.is_some());
}

#[test]
fn without_github_the_branch_is_kept() {
    let setting = setting();
    let form = Form {
        github: false,
        ..setting.form("recipes")
    };
    setting.planned(form);
    assert!(setting.create(chosen()).is_err());
    let kept = Chosen {
        finish: Finish::KeepBranch,
        trusted: false,
        ..chosen()
    };
    setting.create(kept).unwrap();
    assert!(setting.forge.created().is_empty());
    let project = setting.store.project("recipes").unwrap();
    assert_eq!(project.github, None);
}
