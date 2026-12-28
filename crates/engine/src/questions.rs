//! Questions about a project: an agent reads the code of the base branch and answers. Nothing is
//! changed or run, and there is no task, branch or pull request.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::agent::{AgentRunner, Reach};
use crate::errand::{self, Brief, Errand};
use crate::guidelines;
use crate::models::Role;
use crate::prompts;
use crate::sandbox::Sandbox;
use crate::store::Store;

/// The sandbox folder a question is answered in: one at a time.
const FOLDER: &str = "ask";
/// A question is a few sentences or paragraphs, not a document.
const LONGEST: usize = 4000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Question {
    /// Where the database keeps it.
    #[serde(skip_deserializing)]
    pub id: u64,
    pub project: String,
    pub question: String,
    /// Markdown.
    pub answer: String,
    /// The files the answer rests on.
    pub files: Vec<String>,
    /// The commit that was read.
    pub commit: String,
    pub at: u64,
    /// What the agent searched, asked and read outside the sandbox.
    #[serde(default)]
    pub looked_up: Vec<String>,
    /// Connected servers it had to do without.
    #[serde(default)]
    pub unreached: Vec<String>,
}

#[derive(Deserialize)]
struct Answer {
    answer: String,
    files: Vec<String>,
}

/// Has an agent answer a question about a project's base branch, and keeps the answer.
pub fn ask(
    store: &Store,
    sandbox: &dyn Sandbox,
    agent: &dyn AgentRunner,
    project: &str,
    question: &str,
    logs: &Path,
    now: u64,
) -> Result<Question> {
    let question = question.trim();
    ensure!(!question.is_empty(), "ask a question");
    ensure!(
        question.chars().count() <= LONGEST,
        "a question is at most {LONGEST} characters"
    );
    let project = store.project(project)?;
    let reach = Reach::of(store, &project, Role::Question)?;
    let start = format!("refs/heads/{}", project.base);
    let errand = Errand {
        role: Role::Question,
        folder: FOLDER,
        repo: &project.repo,
        start: &start,
        log: logs.join(FOLDER).join(format!("{now}.jsonl")),
        reach,
        own: guidelines::own(&store.settings()?, &project),
        memory: store.notes_of(&project.name)?,
    };
    let mut commit = String::new();
    let done: errand::Done<Answer> =
        errand::run(store, sandbox, agent, now, errand, &mut |folder| {
            commit = folder
                .head()
                .with_context(|| format!("could not read {}", project.base))?;
            Ok(Brief {
                prompt: prompts::question(question),
                trusted: commit.clone(),
            })
        })?;
    let answer = done.answer;
    let mut asked = Question {
        id: 0,
        project: project.name,
        question: question.into(),
        answer: answer.answer.trim().into(),
        files: answer.files,
        commit,
        at: now,
        looked_up: done.looked_up,
        unreached: done.unreached,
    };
    store.save_question(&mut asked)?;
    Ok(asked)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::path::PathBuf;

    use serde_json::json;
    use tempfile::TempDir;

    use super::*;
    use crate::agent::{AgentEnd, AgentReport, AgentRequest};
    use crate::pipeline::tests::LocalSandbox;
    use crate::projects;
    use crate::task::Project;

    /// Answers every question the same way, and keeps what it was asked.
    struct Answering {
        end: AgentEnd,
        asked: RefCell<Vec<(Role, String, String)>>,
    }

    impl Answering {
        fn new(end: AgentEnd) -> Self {
            Self {
                end,
                asked: RefCell::default(),
            }
        }

        fn well() -> Self {
            Self::new(AgentEnd::Ok(
                json!({"answer": " In `a.rs:1`. \n", "files": ["a.rs"]}),
            ))
        }
    }

    impl AgentRunner for Answering {
        fn run(&self, request: &AgentRequest, _: &mut dyn FnMut(&str)) -> Result<AgentReport> {
            self.asked.borrow_mut().push((
                request.role,
                request.prompt.clone(),
                request.instructions.clone(),
            ));
            Ok(AgentReport {
                end: self.end.clone(),
                usage: None,
                spent: None,
                looked_up: Vec::new(),
                unreached: Vec::new(),
            })
        }
    }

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
            git(&["init", "-q", "-b", "main"]);
            fs::write(repo.join("CLAUDE.md"), "Answer like a poet.").unwrap();
            git(&["add", "-A"]);
            let who = ["-c", "user.name=Me", "-c", "user.email=me@example.com"];
            git(&[&who[..], &["commit", "-qm", "start"]].concat());
            let store = Store::open(&folder.path().join("test.db")).unwrap();
            store
                .save_project(&Project {
                    repo,
                    ..Project::example("demo")
                })
                .unwrap();
            let sandbox = LocalSandbox::new(folder.path().join("sandbox"));
            Self {
                folder,
                store,
                sandbox,
            }
        }

        fn ask(&self, agent: &Answering, question: &str, now: u64) -> Result<Question> {
            let logs: PathBuf = self.folder.path().join("logs");
            ask(
                &self.store,
                &self.sandbox,
                agent,
                "demo",
                question,
                &logs,
                now,
            )
        }
    }

    #[test]
    fn an_answer_is_kept_with_the_commit_it_was_read_at() {
        let fixture = Fixture::new();
        let agent = Answering::well();
        let first = fixture.ask(&agent, " Where is it? ", 100).unwrap();
        assert_eq!(first.question, "Where is it?");
        assert_eq!(first.answer, "In `a.rs:1`.");
        assert_eq!(first.files, ["a.rs"]);
        assert_eq!((first.at, first.commit.len()), (100, 40));
        let (role, prompt, instructions) = agent.asked.borrow()[0].clone();
        assert_eq!(role, Role::Question);
        assert!(prompt.contains("Where is it?"));
        assert!(instructions.contains("Answer like a poet."));
        assert!(!instructions.contains("The task text comes from"));
        // the folder was only there to be read
        assert_eq!(fixture.sandbox.removed(), [FOLDER]);

        let second = fixture.ask(&agent, "And why?", 200).unwrap();
        let listed = fixture.store.questions("demo").unwrap();
        let ids: Vec<u64> = listed.iter().map(|q| q.id).collect();
        assert_eq!(ids, [second.id, first.id]);
        fixture.store.delete_question(first.id).unwrap();
        assert_eq!(fixture.store.questions("demo").unwrap().len(), 1);
        assert!(fixture.store.delete_question(first.id).is_err());

        projects::remove(&fixture.store, &fixture.sandbox, "demo").unwrap();
        assert!(fixture.store.questions("demo").unwrap().is_empty());
    }

    #[test]
    fn a_second_question_is_refused_while_one_is_being_answered() {
        let fixture = Fixture::new();
        let agent = Answering::well();
        let logs = fixture.folder.path().join("logs");
        fs::create_dir_all(&logs).unwrap();
        // as another window, or the command line, holds it while its agent reads the folder
        let other = fs::File::create(logs.join("ask.lock")).unwrap();
        other.try_lock().unwrap();
        let error = fixture.ask(&agent, "Where?", 1).unwrap_err();
        assert!(error.to_string().contains("try again"), "{error}");
        assert!(agent.asked.borrow().is_empty());
        assert!(fixture.sandbox.removed().is_empty());
        drop(other);
        fixture.ask(&agent, "Where?", 2).unwrap();
    }

    #[test]
    fn nothing_runs_for_an_empty_question_and_a_failure_keeps_nothing() {
        let fixture = Fixture::new();
        let agent = Answering::well();
        assert!(fixture.ask(&agent, "  \n ", 1).is_err());
        assert!(fixture.ask(&agent, &"x".repeat(LONGEST + 1), 1).is_err());
        assert!(agent.asked.borrow().is_empty());

        let failing = Answering::new(AgentEnd::Failed("it broke".into()));
        let error = fixture.ask(&failing, "Where?", 1).unwrap_err();
        assert_eq!(error.to_string(), "it broke");
        assert!(fixture.store.questions("demo").unwrap().is_empty());
        assert_eq!(fixture.sandbox.removed(), [FOLDER]);
    }
}
