//! Issues assigned to the person that aren't tasks yet, for the command line and the app.

use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;

use crate::github::{self, Issue};
use crate::store::Store;
use crate::task::Project;

/// An issue nobody has made a task of.
#[derive(Debug, PartialEq, Serialize)]
pub struct NewIssue {
    pub project: String,
    pub number: u64,
    pub title: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Inbox {
    pub issues: Vec<NewIssue>,
    /// One line per project whose issues couldn't be read.
    pub problems: Vec<String>,
}

/// The "owner/name" of a project on GitHub.
pub fn github_of(project: &Project) -> Result<&str> {
    project
        .github
        .as_deref()
        .context("this project isn't on GitHub. If it has a GitHub origin now, add it again")
}

/// Refuses an issue that is already a task.
pub fn ensure_free(store: &Store, project: &str, number: u64) -> Result<()> {
    let taken = store
        .tasks()?
        .into_iter()
        .find(|task| task.project == project && task.issue == Some(number));
    if let Some(task) = taken {
        bail!("issue {number} is already task {}", task.id);
    }
    Ok(())
}

/// Every project's new issues, or one project's. A project that can't be asked doesn't hide
/// the others.
pub fn list(
    store: &Store,
    only: Option<&str>,
    ask: &dyn Fn(&str) -> Result<Vec<Issue>>,
) -> Result<Inbox> {
    let projects = match only {
        Some(name) => vec![store.project(name)?],
        None => store.projects()?,
    };
    let mut inbox = Inbox::default();
    for project in projects {
        let Some(repo) = &project.github else {
            continue;
        };
        match ask(repo) {
            Ok(issues) => {
                for issue in issues {
                    if ensure_free(store, &project.name, issue.number).is_ok() {
                        inbox.issues.push(NewIssue {
                            project: project.name.clone(),
                            number: issue.number,
                            title: issue.title,
                        });
                    }
                }
            }
            Err(error) => inbox.problems.push(format!("{}: {error:#}", project.name)),
        }
    }
    Ok(inbox)
}

/// An issue that can be made into a task: open, and not one already.
pub fn read(
    store: &Store,
    project: &Project,
    number: u64,
    ask: &dyn Fn(&str, u64) -> Result<Issue>,
) -> Result<Issue> {
    let repo = github_of(project)?;
    ensure_free(store, &project.name, number)?;
    let issue = ask(repo, number)?;
    ensure!(issue.state == "OPEN", "issue {number} is closed");
    Ok(issue)
}

/// What the New task form starts from.
#[derive(Debug, Serialize)]
pub struct Draft {
    pub project: String,
    pub number: u64,
    pub title: String,
    /// Someone else's text: shown as it is, and given to agents as a quotation.
    pub body: String,
    /// The issue's own list, if it has one.
    pub done_when: Vec<String>,
}

pub fn draft(
    store: &Store,
    project: &str,
    number: u64,
    ask: &dyn Fn(&str, u64) -> Result<Issue>,
) -> Result<Draft> {
    let project = store.project(project)?;
    let issue = read(store, &project, number, ask)?;
    Ok(Draft {
        project: project.name,
        number,
        title: issue.title,
        done_when: github::done_when(&issue.body),
        body: issue.body,
    })
}

/// The issue's page. Built here, so that no text from anywhere else picks what is opened.
pub fn address(store: &Store, project: &str, number: u64) -> Result<String> {
    let project = store.project(project)?;
    Ok(format!(
        "https://github.com/{}/issues/{number}",
        github_of(&project)?
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task::{Checks, Size, Task};

    fn store() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        for (name, github) in [("here", Some("me/here")), ("local", None)] {
            store
                .save_project(&Project {
                    name: name.into(),
                    repo: folder.path().into(),
                    base: "main".into(),
                    checks: Checks::default(),
                    author_name: "a".into(),
                    author_email: "a@b".into(),
                    github: github.map(Into::into),
                    finish: None,
                    plan_first: None,
                    max_rounds: None,
                    dev_branch: None,
                    env_file: None,
                    gate: Default::default(),
                    risky_paths: Vec::new(),
                })
                .unwrap();
        }
        store
            .add_task(|id| {
                let mut task = Task::new(id, "here".into(), "t".into(), vec![], Size::Normal);
                task.issue = Some(1);
                task
            })
            .unwrap();
        (folder, store)
    }

    fn issue(number: u64, state: &str) -> Issue {
        Issue {
            number,
            title: format!("issue {number}"),
            body: "Done when\n- it works".into(),
            url: String::new(),
            state: state.into(),
        }
    }

    #[test]
    fn the_inbox_holds_only_issues_that_are_not_tasks() {
        let (_folder, store) = store();
        let inbox = list(&store, None, &|_| Ok(vec![issue(1, ""), issue(2, "")])).unwrap();
        assert_eq!(inbox.issues.len(), 1);
        assert_eq!(inbox.issues[0].number, 2);

        let unreachable = list(&store, None, &|_| bail!("no network")).unwrap();
        assert_eq!(unreachable.problems, ["here: no network"]);
    }

    #[test]
    fn a_draft_takes_the_issues_own_done_when() {
        let (_folder, store) = store();
        let open = |_: &str, number| Ok(issue(number, "OPEN"));
        assert_eq!(
            draft(&store, "here", 2, &open).unwrap().done_when,
            ["it works"]
        );
        assert!(draft(&store, "here", 1, &open).is_err());
        assert!(draft(&store, "local", 2, &open).is_err());
        assert!(draft(&store, "here", 2, &|_, n| Ok(issue(n, "CLOSED"))).is_err());
        assert_eq!(
            address(&store, "here", 2).unwrap(),
            "https://github.com/me/here/issues/2"
        );
    }
}
