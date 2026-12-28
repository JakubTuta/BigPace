use std::cell::RefCell;
use std::collections::VecDeque;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::agent::AgentReport;
use crate::pipeline::tests::LocalSandbox;
use crate::projects;

/// How one run of the fake agent goes.
#[derive(Clone)]
enum Run {
    Answers(Value),
    /// The conversation it was to go on with isn't there.
    Lost,
    Fails(&'static str),
    /// The person stops it while it works.
    Stopped(Cancel),
}

struct Asked {
    model: &'static str,
    effort: Effort,
    resume: Option<String>,
    prompt: String,
    instructions: String,
    /// Whether the chat showed as being answered, with a second message refused.
    taken: bool,
}

/// Answers in the order it is given, and keeps what it was asked.
struct Talking {
    root: PathBuf,
    logs: PathBuf,
    runs: RefCell<VecDeque<Run>>,
    asked: RefCell<Vec<Asked>>,
}

impl Talking {
    fn said(&self, at: usize) -> String {
        self.asked.borrow()[at].prompt.clone()
    }
}

impl AgentRunner for Talking {
    fn run(&self, request: &AgentRequest, started: &mut dyn FnMut(&str)) -> Result<AgentReport> {
        let id: u64 = request.task.strip_prefix("chat-").unwrap().parse().unwrap();
        self.asked.borrow_mut().push(Asked {
            model: request.model,
            effort: request.effort,
            resume: request.resume.clone(),
            prompt: request.prompt.clone(),
            instructions: request.instructions.clone(),
            taken: running(&self.logs, id) && lock(&self.logs, id).is_err(),
        });
        // what an agent's commands leave behind
        fs::write(self.root.join(&request.task).join("scratch.txt"), "tried")?;
        fs::create_dir_all(request.log.parent().unwrap())?;
        let run = self.runs.borrow_mut().pop_front().expect("one run more");
        let end = match run {
            Run::Answers(answer) => {
                started("session-1");
                AgentEnd::Ok(answer)
            }
            Run::Lost => AgentEnd::Failed("No conversation found".into()),
            Run::Fails(why) => AgentEnd::Failed(why.into()),
            Run::Stopped(cancel) => {
                started("session-1");
                cancel.set();
                AgentEnd::Failed("it was ended".into())
            }
        };
        Ok(AgentReport {
            end,
            usage: None,
            spent: None,
            looked_up: Vec::new(),
            unreached: Vec::new(),
        })
    }
}

fn answers(text: &str) -> Run {
    Run::Answers(json!({"answer": text, "tasks": []}))
}

fn proposes() -> Run {
    let task = |title: &str| json!({"title": title, "description": "As said", "done_when": ["x"]});
    Run::Answers(json!({"answer": "Two steps.", "tasks": [task("First"), task("Second")]}))
}

struct Fixture {
    folder: TempDir,
    store: Store,
    sandbox: LocalSandbox,
    agent: Talking,
}

impl Fixture {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path().join("project");
        fs::create_dir_all(&repo).unwrap();
        projects::git(&repo, &["init", "-q", "-b", "main"]).unwrap();
        commit(&repo, "CLAUDE.md", "Answer like a poet.");
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        store
            .save_project(&Project {
                repo,
                ..Project::example("demo")
            })
            .unwrap();
        let root = folder.path().join("sandbox");
        let agent = Talking {
            root: root.clone(),
            logs: folder.path().join("logs"),
            runs: RefCell::default(),
            asked: RefCell::default(),
        };
        Self {
            folder,
            store,
            sandbox: LocalSandbox::new(root),
            agent,
        }
    }

    fn logs(&self) -> PathBuf {
        self.folder.path().join("logs")
    }

    fn repo(&self) -> PathBuf {
        self.folder.path().join("project")
    }

    fn file(&self, chat: u64, name: &str) -> PathBuf {
        self.folder
            .path()
            .join("sandbox")
            .join(folder(chat))
            .join(name)
    }

    fn begin(&self, chat: Option<u64>, text: &str, now: u64) -> Result<Pending> {
        let message = Message {
            chat,
            project: "demo".into(),
            model: Model::Opus,
            effort: Effort::Medium,
            text: text.into(),
        };
        begin(&self.store, &self.logs(), message, now)
    }

    fn answer(&self, pending: Pending, run: Run, cancel: &Cancel) -> Chat {
        let id = pending.id;
        self.agent.runs.borrow_mut().push_back(run);
        answer(
            &self.store,
            &self.sandbox,
            &self.agent,
            pending,
            &self.logs(),
            cancel,
            1,
        )
        .unwrap();
        self.store.chat(id).unwrap()
    }

    fn say(&self, chat: Option<u64>, text: &str, run: Run) -> Chat {
        let pending = self.begin(chat, text, 1).unwrap();
        self.answer(pending, run, &Cancel::default())
    }
}

fn commit(repo: &Path, name: &str, content: &str) {
    fs::write(repo.join(name), content).unwrap();
    projects::git(repo, &["add", "-A"]).unwrap();
    let who = ["-c", "user.name=Me", "-c", "user.email=me@example.com"];
    projects::git(repo, &[&who[..], &["commit", "-qm", name]].concat()).unwrap();
}

fn failed(chat: &Chat) -> &str {
    match chat.turns.last() {
        Some(Turn::Failed { why }) => why,
        other => panic!("answered: {other:?}"),
    }
}

#[test]
fn a_chat_goes_on_with_its_conversation_on_the_newest_code() {
    let fixture = Fixture::new();
    let pending = fixture
        .begin(None, " Where is it?\nI can't find it. ", 100)
        .unwrap();
    let id = pending.id;
    let waiting = view(&fixture.store, &fixture.logs(), id).unwrap();
    assert!(waiting.running);
    let chat = fixture.answer(pending, answers(" In `a.rs`. \n"), &Cancel::default());
    assert_eq!(chat.title, "Where is it?");
    assert_eq!(chat.session.as_deref(), Some("session-1"));
    assert!(matches!(&chat.turns[1], Turn::Agent { answer, .. } if answer == "In `a.rs`."));
    let row = &rows(&fixture.store, &fixture.logs(), 100).unwrap()[0];
    assert_eq!((row.id, row.running), (id, false));
    {
        let asked = fixture.agent.asked.borrow();
        assert!(asked[0].taken);
        assert_eq!((asked[0].model, asked[0].effort), ("opus", Effort::Medium));
        assert_eq!(asked[0].resume, None);
        assert!(asked[0].instructions.contains("Answer like a poet."));
        assert!(!asked[0].instructions.contains("The task text comes from"));
    }
    assert!(fixture.sandbox.removed().is_empty());

    commit(&fixture.repo(), "new.rs", "fn new() {}");
    assert!(fixture.file(id, "scratch.txt").exists());
    let message = Message {
        chat: Some(id),
        project: String::new(),
        model: Model::Fable,
        effort: Effort::Max,
        text: "And why?".into(),
    };
    let pending = begin(&fixture.store, &fixture.logs(), message, 200).unwrap();
    fixture.agent.runs.borrow_mut().push_back(Run::Lost);
    fixture.answer(pending, answers("Because."), &Cancel::default());
    let asked = fixture.agent.asked.borrow();
    assert_eq!(
        (asked[1].model, asked[1].effort, asked[1].resume.as_deref()),
        ("fable", Effort::Max, Some("session-1"))
    );
    assert!(asked[1].prompt.contains("And why?"));
    assert!(!asked[1].prompt.contains("In `a.rs`."));
    // the folder was brought up to date, and what the last answer's commands wrote is gone
    assert!(fixture.file(id, "new.rs").exists());
    // the conversation was not there: it was told what had been said
    assert_eq!(asked[2].resume, None);
    assert!(asked[2].prompt.contains("The person: Where is it?"));
    assert!(asked[2].prompt.contains("You: In `a.rs`."));
    assert!(asked[2].prompt.contains("And why?"));
}

#[test]
fn dependencies_are_installed_for_a_new_folder_and_again_only_for_new_code() {
    let fixture = Fixture::new();
    let setup = |command: &str| {
        let mut project = fixture.store.project("demo").unwrap();
        project.checks.setup = Some(command.into());
        fixture.store.save_project(&project).unwrap();
    };
    // the fake sandbox leaves a file behind, as installing does
    setup("install");
    let chat = fixture.say(None, "Where?", answers("There."));
    let installed = fixture.file(chat.id, "test-output żółć.log");
    assert!(installed.exists());
    let first = chat.set_up.clone();
    assert!(first.is_some() && chat.preparing.is_none());

    // the same code: what was installed stays, and nothing is run again
    fs::remove_file(&installed).unwrap();
    let chat = fixture.say(Some(chat.id), "And?", answers("Yes."));
    assert!(!installed.exists());
    assert_eq!(chat.set_up, first);

    commit(&fixture.repo(), "new.rs", "fn new() {}");
    let chat = fixture.say(Some(chat.id), "Now?", answers("Yes."));
    assert!(installed.exists());
    assert_ne!(chat.set_up, first);
    fixture.say(Some(chat.id), "Kept?", answers("Yes."));
    assert!(installed.exists(), "what was installed is kept");

    // a setup that fails is told of, and the question is still answered
    setup("test");
    fs::create_dir_all(fixture.repo().join("tests")).unwrap();
    commit(&fixture.repo(), "tests/expected.txt", "hello");
    let chat = fixture.say(Some(chat.id), "Still?", answers("Yes."));
    assert!(matches!(chat.turns.last(), Some(Turn::Agent { .. })));
    let last = fixture.agent.asked.borrow().len() - 1;
    assert!(fixture.agent.said(last).contains("`test`, failed"));
}

#[test]
fn quitting_while_a_chat_is_answered_is_asked_about() {
    let fixture = Fixture::new();
    let logs = fixture.logs();
    let pending = fixture.begin(None, "Where?", 1).unwrap();
    assert_eq!(answering(&fixture.store, &logs).unwrap(), 1);
    let question = crate::notices::quit_question(&fixture.store, 1, false).unwrap();
    assert!(question.unwrap().contains("chat"));
    fixture.answer(pending, answers("There."), &Cancel::default());
    assert_eq!(answering(&fixture.store, &logs).unwrap(), 0);
}

#[test]
fn an_answer_names_files_from_the_project_not_from_the_chat_s_folder() {
    let fixture = Fixture::new();
    let task = json!({"title": "Docs", "description": "Add /home/agent/work/chat-1/README.md",
        "done_when": ["/home/agent/work/chat-1 has a README.md"]});
    let answer = json!({"answer": "See `/home/agent/work/chat-1/src/a.rs:2`.", "tasks": [task]});
    let chat = fixture.say(None, "Where?", Run::Answers(answer));
    let Some(Turn::Agent { answer, tasks, .. }) = chat.turns.last() else {
        panic!("no answer");
    };
    assert_eq!(answer, "See `src/a.rs:2`.");
    assert_eq!(tasks[0].description, "Add README.md");
    assert_eq!(tasks[0].done_when, ["the project's folder has a README.md"]);
}

#[test]
fn a_message_that_got_no_answer_is_said_again() {
    let fixture = Fixture::new();
    let chat = fixture.say(None, "Where?", Run::Fails("it broke"));
    assert_eq!(failed(&chat), "it broke");
    assert_eq!(chat.session, None);

    let cancel = Cancel::default();
    let pending = fixture.begin(Some(chat.id), "Hello?", 2).unwrap();
    let chat = fixture.answer(pending, Run::Stopped(cancel.clone()), &cancel);
    assert_eq!(failed(&chat), "You stopped it.");
    assert!(fixture.agent.said(1).contains("Where?\n\nHello?"));

    fixture.say(Some(chat.id), "Still there?", answers("Yes."));
    assert!(
        fixture
            .agent
            .said(2)
            .contains("Where?\n\nHello?\n\nStill there?")
    );
}

#[test]
fn nothing_is_kept_of_an_empty_message_or_for_an_unknown_project() {
    let fixture = Fixture::new();
    assert!(fixture.begin(None, "  \n ", 1).is_err());
    assert!(fixture.begin(None, &"x".repeat(LONGEST + 1), 1).is_err());
    assert!(fixture.begin(Some(7), "Where?", 1).is_err());
    assert!(fixture.store.chats().unwrap().is_empty());
    // only one message is answered at a time
    let pending = fixture.begin(None, "Where?", 1).unwrap();
    assert!(fixture.begin(Some(pending.id), "And?", 1).is_err());
    assert_eq!(fixture.store.chat(pending.id).unwrap().turns.len(), 1);
}

#[test]
fn proposed_tasks_are_made_once_and_take_their_turn_in_order() {
    let fixture = Fixture::new();
    let chat = fixture.say(None, "Build it", proposes());
    assert_eq!(start_all(&fixture.store, chat.id, 1).unwrap(), 2);
    assert!(start_all(&fixture.store, chat.id, 1).is_err());
    assert!(start(&fixture.store, chat.id, 1, 0).is_err());
    assert!(start(&fixture.store, chat.id, 0, 0).is_err());

    let shown = view(&fixture.store, &fixture.logs(), chat.id).unwrap();
    let titles: Vec<&str> = shown.made.iter().map(|task| task.title.as_str()).collect();
    assert_eq!(titles, ["First", "Second"]);
    let tasks = fixture.store.tasks().unwrap();
    assert!(tasks.iter().all(|t| t.queue.as_deref() == Some("Build it")));
    assert_eq!(tasks[0].description, "As said");
    assert_eq!((tasks[0].after, tasks[1].after), (None, Some(tasks[0].id)));

    // the second is set up and confirmed first: it still comes second
    let (first, second) = (tasks[0].id, tasks[1].id);
    assert!(tasks.iter().all(|task| task.state == State::SettingUp));
    let confirm = |id: u64| {
        fixture
            .store
            .update_task(id, |task| {
                task.state = State::SetupReady;
                Ok(())
            })
            .unwrap();
        let chosen = newtask::as_suggested(&fixture.store, id).unwrap();
        newtask::confirm(&fixture.store, id, chosen).unwrap();
    };
    confirm(second);
    commands::release(&fixture.store, 10).unwrap();
    assert_eq!(fixture.store.task(second).unwrap().state, State::Ready);
    confirm(first);
    commands::release(&fixture.store, 10).unwrap();
    assert_ne!(fixture.store.task(first).unwrap().state, State::Ready);
    assert_eq!(fixture.store.task(second).unwrap().state, State::Ready);

    // the next message says how they stand
    fixture.say(Some(chat.id), "How is it going?", answers("Well."));
    assert!(fixture.agent.said(1).contains("\"Second\": Ready to start"));

    // one that was removed can be made again
    fixture.store.delete_task(second).unwrap();
    assert_eq!(start(&fixture.store, chat.id, 1, 1).unwrap().queue, None);
}

#[test]
fn old_chats_let_go_of_their_folders_and_a_deleted_one_of_everything() {
    let fixture = Fixture::new();
    let first = fixture.say(None, "Chat 0", answers("0"));
    for number in 1..=FOLDERS {
        let pending = fixture
            .begin(None, &format!("Chat {number}"), 1 + number as u64)
            .unwrap();
        fixture.answer(pending, answers("ok"), &Cancel::default());
    }
    assert_eq!(fixture.sandbox.removed(), [folder(first.id)]);
    let kept = fixture.store.chat(first.id).unwrap();
    assert!(!kept.folder && kept.session.is_none());
    // it is told what was said, and gets a folder again
    fixture.say(Some(first.id), "Again", answers("ok"));
    let asked = fixture.agent.said(fixture.agent.asked.borrow().len() - 1);
    assert!(asked.contains("The person: Chat 0"));

    delete(&fixture.store, &fixture.sandbox, &fixture.logs(), first.id).unwrap();
    assert!(fixture.store.chat(first.id).is_err());
    assert!(!fixture.logs().join(folder(first.id)).exists());
    let last = fixture.store.chats().unwrap()[0].id;
    projects::remove(&fixture.store, &fixture.sandbox, "demo").unwrap();
    assert!(fixture.store.chats().unwrap().is_empty());
    assert!(fixture.sandbox.removed().contains(&folder(last)));
}

#[test]
fn old_questions_become_chats_when_the_database_is_opened() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("old.db");
    let data = json!({"id": 3, "project": "demo", "question": "Where is it?",
        "answer": "In `a.rs`.", "files": ["a.rs"], "commit": "0123456789", "at": 50});
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(
        "CREATE TABLE questions (id INTEGER PRIMARY KEY AUTOINCREMENT,
             project TEXT NOT NULL, data TEXT NOT NULL);",
    )
    .unwrap();
    old.execute(
        "INSERT INTO questions (project, data) VALUES ('demo', ?1)",
        [data.to_string()],
    )
    .unwrap();
    drop(old);

    let chats = Store::open(&path).unwrap().chats().unwrap();
    assert_eq!(chats.len(), 1);
    let chat = &chats[0];
    assert_eq!((chat.title.as_str(), chat.updated), ("Where is it?", 50));
    assert!(matches!(&chat.turns[1], Turn::Agent { answer, .. }
        if answer == "In `a.rs`.\n\nRead at commit `0123456`. Rests on a.rs."));
    // once
    assert_eq!(Store::open(&path).unwrap().chats().unwrap().len(), 1);
}
