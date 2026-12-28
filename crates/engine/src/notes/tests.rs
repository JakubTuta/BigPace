use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::write::clean;
use super::*;
use crate::agent::{AgentEnd, AgentReport, AgentRequest};
use crate::models::Role;
use crate::pipeline::tests::LocalSandbox;
use crate::projects::git;
use crate::settings::NoteSettings;
use crate::state::State;
use crate::store::Store;
use crate::task::{Plan, Project, PullRequest, Size, Task, TaskType};

type Words = dyn Fn(&[Value]) -> AgentEnd;

/// Words notes the way the test says, and keeps the facts it was given.
struct Scribe {
    words: Box<Words>,
    facts: RefCell<Vec<Value>>,
    runs: Cell<u32>,
}

impl Scribe {
    fn new(words: impl Fn(&[Value]) -> AgentEnd + 'static) -> Self {
        Scribe {
            words: Box::new(words),
            facts: RefCell::default(),
            runs: Cell::new(0),
        }
    }

    fn silent() -> Self {
        Scribe::new(|_| AgentEnd::Ok(json!({"lines": []})))
    }
}

impl AgentRunner for Scribe {
    fn run(&self, request: &AgentRequest, _: &mut dyn FnMut(&str)) -> Result<AgentReport> {
        assert_eq!(request.role, Role::Notes);
        assert!(request.resume.is_none());
        let (_, facts) = request.prompt.split_once("Facts:\n").unwrap();
        let facts: Vec<Value> = serde_json::from_str(facts)?;
        let end = (self.words)(&facts);
        *self.facts.borrow_mut() = facts;
        self.runs.set(self.runs.get() + 1);
        Ok(AgentReport {
            end,
            usage: None,
            spent: None,
            looked_up: Vec::new(),
            unreached: Vec::new(),
        })
    }
}

struct Fixture {
    folder: tempfile::TempDir,
    store: Store,
    sandbox: LocalSandbox,
}

fn repository(at: &Path) {
    fs::create_dir_all(at).unwrap();
    git(at, &["init", "-q", "-b", "main"]).unwrap();
    git(at, &["config", "user.name", "Me"]).unwrap();
    git(at, &["config", "user.email", "me@example.com"]).unwrap();
    git(at, &["config", "commit.gpgsign", "false"]).unwrap();
}

fn commit(repo: &Path, subject: &str, author: &str) {
    let author = format!("--author=Someone <{author}>");
    git(
        repo,
        &["commit", "-q", "--allow-empty", &author, "-m", subject],
    )
    .unwrap();
}

impl Fixture {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        let sandbox = LocalSandbox::new(folder.path().join("sandbox"));
        Fixture {
            folder,
            store,
            sandbox,
        }
    }

    fn project(&self, name: &str, github: Option<&str>) -> PathBuf {
        let repo = self.folder.path().join(name);
        repository(&repo);
        commit(&repo, "start", "someone@else.com");
        self.store
            .save_project(&Project {
                repo: repo.clone(),
                github: github.map(Into::into),
                ..Project::example(name)
            })
            .unwrap();
        repo
    }

    fn task(&self, project: &str, title: &str, change: impl FnOnce(&mut Task)) {
        self.store
            .add_task(|id| {
                let mut task = Task::new(id, project.into(), title.into(), vec![], Size::Normal);
                change(&mut task);
                task
            })
            .unwrap();
    }

    fn notes(&self) -> PathBuf {
        self.folder.path().join("notes")
    }

    fn write(
        &self,
        scribe: &Scribe,
        pulls: &dyn Fn(&str, &str) -> Result<Vec<Pull>>,
        replace: bool,
    ) -> Result<Written> {
        let outside = Outside {
            sandbox: &self.sandbox,
            agent: scribe,
            pulls,
        };
        write(
            &self.store,
            &outside,
            Kind::Weekly,
            &self.folder.path().join("data"),
            &self.notes(),
            crate::worker::now(),
            replace,
        )
    }

    fn text(&self, date: &str) -> String {
        read(&self.notes(), Kind::Weekly, date).unwrap()
    }
}

fn no_pulls(_: &str, _: &str) -> Result<Vec<Pull>> {
    Ok(Vec::new())
}

fn date_of(written: Written) -> String {
    match written {
        Written::Wrote(date) => date,
        other => panic!("{other:?}"),
    }
}

fn pull(number: u64, title: &str, merged: bool, held: &[&str]) -> Pull {
    Pull {
        number,
        title: title.into(),
        merged,
        draft: false,
        held: held.iter().map(|why| why.to_string()).collect(),
    }
}

fn id_of<'a>(facts: &'a [Value], what: &str) -> &'a str {
    facts
        .iter()
        .find(|fact| fact["what"] == what)
        .unwrap_or_else(|| panic!("no fact about {what}"))["id"]
        .as_str()
        .unwrap()
}

/// The part of a note under a heading.
fn part<'a>(note: &'a str, heading: &str) -> &'a str {
    let (_, rest) = note.split_once(&format!("## {heading}\n\n")).unwrap();
    rest.split("\n## ").next().unwrap().trim()
}

#[test]
fn every_piece_of_work_is_told_once_in_its_own_section() {
    let fixture = Fixture::new();
    let repo = fixture.project("shop", Some("me/shop"));
    fixture.task("shop", "Login timeout", |task| {
        task.state = State::Merged;
        task.pr = Some(PullRequest {
            number: 41,
            url: String::new(),
            head: String::new(),
            pushed_at: 0,
            auto_merge: false,
            reviewed: String::new(),
            said: Default::default(),
            failed_head: None,
            problem: None,
            alert: None,
            answered_at: 0,
        });
    });
    fixture.task("shop", "Export", |task| {
        task.state = State::PlanReady;
        task.plan = Some(Plan {
            summary: "add a button".into(),
            task_type: TaskType::Feature,
            steps: vec![],
            interfaces: vec![],
            risky_areas: vec![],
            questions: vec![],
            test_approach: String::new(),
            add_tests: false,
            no_tests: false,
            reading: Vec::new(),
            libraries: Vec::new(),
            notes: String::new(),
        });
    });
    fixture.task("shop", "Invoices", |task| {
        task.state = State::PrOpen;
        task.pr = Some(PullRequest {
            number: 44,
            url: String::new(),
            head: String::new(),
            pushed_at: 0,
            auto_merge: false,
            reviewed: String::new(),
            said: Default::default(),
            failed_head: None,
            problem: None,
            alert: None,
            answered_at: 0,
        });
    });
    fixture.task("shop", "Dropped", |task| {
        task.state = State::Stopped {
            resume: Box::new(State::Planning),
        };
    });
    // the app's own commits, a squashed pull request, and a task's branch
    commit(&repo, "Login timeout", "me@example.com");
    commit(&repo, "test: Login timeout", "me@example.com");
    commit(&repo, "Something (#7)", "me@example.com");
    commit(&repo, "Fixed the header by hand", "ME@example.com");
    commit(&repo, "Not mine", "me@example.com.au");
    git(&repo, &["checkout", "-q", "-b", "agent/t-2-export"]).unwrap();
    commit(&repo, "Half an export", "me@example.com");
    git(&repo, &["checkout", "-q", "main"]).unwrap();

    let pulls = |repo: &str, _: &str| {
        assert_eq!(repo, "me/shop");
        Ok(vec![
            pull(41, "Login timeout", true, &[]),
            pull(44, "Invoices", false, &["waits for a review"]),
            pull(7, "Something", true, &[]),
        ])
    };
    let scribe = Scribe::new(|facts| {
        AgentEnd::Ok(json!({"lines": [
            {"text": "Fixed the login timeout [here](http://x.test) <img src=x>",
                "facts": [id_of(facts, "Login timeout")]},
            {"text": "Invented", "facts": ["f99"]},
            {"text": "Export plan is ready", "facts": [id_of(facts, "Export")]},
        ]}))
    });
    let date = date_of(fixture.write(&scribe, &pulls, false).unwrap());
    let note = fixture.text(&date);

    let told: Vec<String> = scribe
        .facts
        .borrow()
        .iter()
        .map(|fact| fact["what"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        told,
        [
            "Login timeout",
            "Export",
            "Invoices",
            "Something",
            "Fixed the header by hand"
        ]
    );
    let done = part(&note, "Done");
    assert!(done.contains("- Fixed the login timeout here (shop, task 1, PR #41)"));
    assert!(!note.contains("Invented") && !note.contains("http") && !note.contains("<img"));
    assert_eq!(
        part(&note, "Left to do"),
        "- Export plan is ready (shop, task 2)"
    );
    // the agent said nothing about it, so the app does
    assert_eq!(
        part(&note, "Held up"),
        "- Invoices: pull request: waits for a review (shop, task 3, PR #44)"
    );
    // the folder the agent ran in is gone, and the run is counted
    assert_eq!(fixture.sandbox.removed(), [FOLDER]);
    assert_eq!(fixture.store.runs(0).unwrap()[0].role, "notes");
}

#[test]
fn what_could_not_be_read_is_said_and_nothing_takes_no_agent() {
    let fixture = Fixture::new();
    fixture.project("shop", Some("me/shop"));
    let scribe = Scribe::silent();
    let gone = |_: &str, _: &str| -> Result<Vec<Pull>> { anyhow::bail!("no network") };
    let date = date_of(fixture.write(&scribe, &gone, false).unwrap());
    let note = fixture.text(&date);
    assert!(note.contains("Nothing recorded in this period."));
    assert!(note.ends_with("Missing: pull requests of shop (GitHub could not be read).\n"));
    assert_eq!(scribe.runs.get(), 0);
}

#[test]
fn a_note_that_is_there_is_replaced_only_when_asked() {
    let fixture = Fixture::new();
    fixture.project("shop", None);
    fixture.task("shop", "Export", |task| task.state = State::Ready);
    let scribe = Scribe::silent();
    let date = date_of(fixture.write(&scribe, &no_pulls, false).unwrap());
    let written = fixture.text(&date);
    // with nothing from the agent, the facts are listed as they are
    assert_eq!(
        part(&written, "Left to do"),
        "- Export: ready to start (shop, task 1)"
    );

    let notes = fixture.notes();
    save(&notes, Kind::Weekly, &date, &written, "mine").unwrap();
    assert_eq!(
        fixture.write(&scribe, &no_pulls, false).unwrap(),
        Written::Exists(date.clone())
    );
    assert_eq!(fixture.text(&date), "mine");
    assert_eq!(scribe.runs.get(), 1);
    // what was typed over an older text is not saved
    assert!(save(&notes, Kind::Weekly, &date, &written, "other").is_err());
    fixture.write(&scribe, &no_pulls, true).unwrap();
    // all of it again, apart from the line that says up to what minute it covers
    let without_times = |text: &str| -> Vec<String> {
        let lines = text.lines().filter(|line| !line.starts_with("Covers "));
        lines.map(String::from).collect()
    };
    assert_eq!(without_times(&fixture.text(&date)), without_times(&written));

    fs::write(notes.join("shopping.md"), "").unwrap();
    fs::write(notes.join("2026-01-05-daily.md"), "\u{feff}hi").unwrap();
    let found = list(&notes).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(
        (found[1].kind, found[1].date.as_str()),
        (Kind::Daily, "2026-01-05")
    );
    assert_eq!(read(&notes, Kind::Daily, "2026-01-05").unwrap(), "hi");
    assert!(read(&notes, Kind::Daily, "../../secret").is_err());
    assert!(list(&notes.join("none")).unwrap().is_empty());
}

#[test]
fn a_usage_limit_is_remembered_and_not_run_into_again() {
    let fixture = Fixture::new();
    fixture.project("shop", None);
    fixture.task("shop", "Export", |task| task.state = State::Ready);
    let resets_at = crate::worker::now() + 3600;
    let scribe = Scribe::new(move |_| AgentEnd::UsageLimit { resets_at });
    assert!(fixture.write(&scribe, &no_pulls, false).is_err());
    assert!(fixture.write(&scribe, &no_pulls, false).is_err());
    assert_eq!(scribe.runs.get(), 1);
    assert!(list(&fixture.notes()).unwrap().is_empty());
}

fn memory() -> (tempfile::TempDir, Store) {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("test.db")).unwrap();
    (folder, store)
}

#[test]
fn a_period_reaches_back_over_the_weekend_and_short_months() {
    let (_folder, store) = memory();
    let at = |date: &str, time: &str| store.moment(date, time).unwrap();
    // a Monday
    let monday = at("2026-12-21", "09:00");
    assert_eq!(
        start(&store, Kind::Daily, monday).unwrap(),
        at("2026-12-18", "00:00")
    );
    assert_eq!(
        start(&store, Kind::Weekly, monday).unwrap(),
        at("2026-12-14", "00:00")
    );
    assert_eq!(
        start(&store, Kind::Monthly, at("2026-03-31", "09:00")).unwrap(),
        at("2026-02-28", "00:00")
    );
}

fn automatic() -> NoteSettings {
    NoteSettings {
        automatic: true,
        ..NoteSettings::default()
    }
}

fn kinds(store: &Store, settings: &NoteSettings, now: u64) -> Vec<Kind> {
    let due = due(store, settings, now).unwrap();
    due.into_iter().map(|(kind, _)| kind).collect()
}

#[test]
fn notes_come_due_at_their_times_and_a_missed_daily_one_only_that_day() {
    let (_folder, store) = memory();
    let at = |date: &str, time: &str| store.moment(date, time).unwrap();
    let settings = automatic();
    // turned on on Monday, after the time
    let turned_on = at("2026-12-21", "09:00");
    rescheduled(&store, &NoteSettings::default(), &settings, turned_on).unwrap();
    assert_eq!(kinds(&store, &settings, turned_on), []);
    assert_eq!(kinds(&store, &settings, at("2026-12-22", "08:29")), []);
    assert_eq!(
        kinds(&store, &settings, at("2026-12-22", "08:30")),
        [Kind::Daily]
    );
    // Friday's is not written on Saturday; next Monday brings both
    assert_eq!(kinds(&store, &settings, at("2026-12-26", "10:00")), []);
    assert_eq!(
        kinds(&store, &settings, at("2026-12-28", "10:00")),
        [Kind::Daily, Kind::Weekly]
    );
    // the weekly one missed on Monday is caught up later that week
    assert_eq!(
        kinds(&store, &settings, at("2026-12-30", "07:00")),
        [Kind::Weekly]
    );
    assert!(kinds(&store, &settings, at("2027-01-01", "08:30")).contains(&Kind::Monthly));

    // a new time that has passed today waits for the next one
    let mut later = settings.clone();
    later.daily.time = "07:00".into();
    let changed = at("2026-12-22", "10:00");
    rescheduled(&store, &settings, &later, changed).unwrap();
    assert_eq!(kinds(&store, &later, changed), []);
    assert_eq!(
        kinds(&store, &NoteSettings::default(), at("2026-12-28", "10:00")),
        []
    );
}

#[test]
fn a_failing_automatic_note_is_tried_three_times_and_a_limit_is_waited_out() {
    let (_folder, store) = memory();
    let at = |date: &str, time: &str| store.moment(date, time).unwrap();
    let mut settings = automatic();
    settings.weekly.on = false;
    settings.monthly.on = false;
    let now = at("2026-12-22", "09:00");
    let mut schedule = Automatic::default();
    let mut tries = 0;
    let mut fail = |_| {
        tries += 1;
        anyhow::bail!("broken")
    };

    store.set_limit_until(now + 60).unwrap();
    let told = schedule.tick(&store, &settings, now, &mut fail).unwrap();
    assert!(told.is_empty());
    store.set_limit_until(0).unwrap();

    let mut told = Vec::new();
    for minute in [0, 1, 10, 20, 30] {
        told.extend(
            schedule
                .tick(&store, &settings, now + minute * 60, &mut fail)
                .unwrap(),
        );
    }
    assert_eq!(tries, 3);
    assert_eq!(told, [Told::Failed(Kind::Daily, "broken".into())]);

    // the next day it is tried again, and said once when it worked
    let mut ok = |_| Ok(Written::Wrote("2026-12-23".into()));
    let next = at("2026-12-23", "09:00");
    let told = schedule.tick(&store, &settings, next, &mut ok).unwrap();
    assert_eq!(told, [Told::Ready(Kind::Daily)]);
    assert!(
        schedule
            .tick(&store, &settings, next, &mut ok)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn text_from_outside_links_nowhere_and_holds_no_html() {
    assert_eq!(
        clean("## Done:\n![shot](http://x.test/a.png) see https://x.test <!-- no --> a -> b"),
        "Done: shot see a -> b"
    );
    assert_eq!(clean("[a](b) x](y <b>bold</b> Vec<T>"), "a x] (y bold Vec");
}
