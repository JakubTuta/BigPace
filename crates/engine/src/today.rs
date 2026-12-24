//! What waits for the person today, across all projects: tasks that need them, their open pull
//! requests, the ones to review and new issues. The command line and the app show the same.

use std::collections::HashMap;
use std::sync::Mutex;
use std::thread;

use anyhow::{Result, anyhow};
use serde::Serialize;

use crate::github::{Issue, Pull, Requested};
use crate::inbox::{self, NewIssue};
use crate::overview::{self, Group, Row};
use crate::reviews::{self, Waiting};
use crate::store::Store;

/// What asks GitHub about one repository. The questions are asked at the same time, as each
/// takes a while.
pub struct Ask<'a> {
    /// The person's open pull requests.
    pub pulls: &'a (dyn Fn(&str) -> Result<Vec<Pull>> + Sync),
    pub reviews: &'a (dyn Fn(&str) -> Result<Vec<Requested>> + Sync),
    pub issues: &'a (dyn Fn(&str) -> Result<Vec<Issue>> + Sync),
}

/// A pull request of the person's own.
#[derive(Debug, Serialize)]
pub struct Mine {
    pub project: String,
    pub number: u64,
    pub title: String,
    pub draft: bool,
    /// What stands between it and merging, in a few words each.
    pub held: Vec<String>,
    /// The task that opened it.
    pub task: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct Today {
    /// The tasks that need the person, in the order of the task list.
    pub needs: Vec<Row>,
    /// Theirs that no task above stands for.
    pub pulls: Vec<Mine>,
    pub reviews: Vec<Waiting>,
    pub issues: Vec<NewIssue>,
    /// One line per project that couldn't be read.
    pub problems: Vec<String>,
}

/// The answers to one kind of question, by repository.
struct Answers<T>(Mutex<HashMap<String, Result<T>>>);

impl<T: Send> Answers<T> {
    fn ask(repos: &[String], ask: &(dyn Fn(&str) -> Result<T> + Sync)) -> Self {
        let answers = thread::scope(|scope| {
            let asked: Vec<_> = repos
                .iter()
                .map(|repo| (repo, scope.spawn(move || ask(repo))))
                .collect();
            asked
                .into_iter()
                .map(|(repo, one)| {
                    let answer = one
                        .join()
                        .unwrap_or_else(|_| Err(anyhow!("asking GitHub broke down")));
                    (repo.clone(), answer)
                })
                .collect()
        });
        Self(Mutex::new(answers))
    }

    /// The answer about a repository, handed out once.
    fn take(&self, repo: &str) -> Result<T> {
        let mut answers = self.0.lock().unwrap_or_else(|broken| broken.into_inner());
        answers
            .remove(repo)
            .unwrap_or_else(|| Err(anyhow!("{repo} wasn't asked about")))
    }
}

pub fn today(store: &Store, now: u64, ask: &Ask) -> Result<Today> {
    let projects = store.projects()?;
    let mut repos: Vec<String> = projects.iter().filter_map(|p| p.github.clone()).collect();
    repos.sort();
    repos.dedup();
    let (pulls, reviews, issues) = thread::scope(|scope| {
        let pulls = scope.spawn(|| Answers::ask(&repos, ask.pulls));
        let reviews = scope.spawn(|| Answers::ask(&repos, ask.reviews));
        let issues = Answers::ask(&repos, ask.issues);
        let joined = "asking GitHub doesn't panic";
        (
            pulls.join().expect(joined),
            reviews.join().expect(joined),
            issues,
        )
    });

    let needs: Vec<Row> = overview::overview(store, now)?
        .tasks
        .into_iter()
        .filter(|row| row.group == Group::Needs)
        .collect();
    let tasks = store.tasks()?;
    let mut problems = Vec::new();
    let mut mine = Vec::new();
    for project in &projects {
        let Some(repo) = &project.github else {
            continue;
        };
        match pulls.take(repo) {
            Ok(found) => {
                for pull in found {
                    let ours = tasks.iter().filter(|task| {
                        task.project == project.name
                            && task.pr.as_ref().is_some_and(|pr| pr.number == pull.number)
                    });
                    let ids: Vec<u64> = ours.map(|task| task.id).collect();
                    // the task is listed already, with what is up
                    if ids.iter().any(|id| needs.iter().any(|row| row.id == *id)) {
                        continue;
                    }
                    mine.push(Mine {
                        project: project.name.clone(),
                        number: pull.number,
                        title: pull.title,
                        draft: pull.draft,
                        held: pull.held,
                        task: ids.into_iter().max(),
                    });
                }
            }
            Err(error) => problems.push(format!("{}: {error:#}", project.name)),
        }
    }
    let reviews = reviews::list(store, &|repo| reviews.take(repo))?;
    let inbox = inbox::list(store, None, &|repo| issues.take(repo))?;
    problems.extend(reviews.problems);
    problems.extend(inbox.problems);
    // whatever went wrong with a project, it is said once
    let problems = projects
        .iter()
        .filter_map(|project| {
            let about = format!("{}: ", project.name);
            problems.iter().find(|line| line.starts_with(&about))
        })
        .cloned()
        .collect();
    Ok(Today {
        needs,
        pulls: mine,
        reviews: reviews.waiting,
        issues: inbox.issues,
        problems,
    })
}

#[cfg(test)]
mod tests {
    use anyhow::bail;

    use super::*;
    use crate::state::State;
    use crate::task::{Project, PullRequest, Size, Task};

    fn task(
        store: &Store,
        project: &str,
        state: State,
        pr: Option<u64>,
        issue: Option<u64>,
    ) -> u64 {
        let added = store.add_task(|id| {
            let mut task = Task::new(id, project.into(), "t".into(), vec![], Size::Normal);
            task.state = state;
            task.issue = issue;
            task.pr = pr.map(|number| PullRequest {
                number,
                ..Default::default()
            });
            task
        });
        added.unwrap().id
    }

    fn pull(number: u64) -> Pull {
        Pull {
            number,
            title: format!("pull {number}"),
            merged: false,
            draft: false,
            held: vec!["waits for a review".into()],
        }
    }

    fn store(folder: &tempfile::TempDir) -> Store {
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        for (name, github) in [
            ("blog", Some("me/blog")),
            ("shop", Some("me/shop")),
            ("tools", None),
        ] {
            store
                .save_project(&Project {
                    github: github.map(Into::into),
                    ..Project::example(name)
                })
                .unwrap();
        }
        store
    }

    #[test]
    fn everything_that_waits_is_gathered_and_nothing_twice() {
        let folder = tempfile::tempdir().unwrap();
        let store = store(&folder);
        let planned = task(&store, "tools", State::PlanReady, None, None);
        let open = task(&store, "shop", State::PrOpen, Some(5), Some(21));
        let stopped = State::Stopped {
            resume: Box::new(State::Planning),
        };
        let left = task(&store, "shop", stopped, Some(6), None);

        let asked = Mutex::new(Vec::new());
        let note = |repo: &str| {
            asked.lock().unwrap().push(repo.to_string());
            if repo == "me/blog" {
                bail!("gh is not signed in")
            }
            Ok(())
        };
        let ask = Ask {
            pulls: &|repo| note(repo).map(|()| vec![pull(5), pull(6), pull(7)]),
            reviews: &|repo| {
                note(repo).map(|()| {
                    vec![Requested {
                        number: 9,
                        title: "theirs".into(),
                        author: "sam".into(),
                        head: "abc".into(),
                    }]
                })
            },
            issues: &|repo| {
                note(repo).map(|()| {
                    let issue = |number| Issue {
                        number,
                        title: format!("issue {number}"),
                        body: String::new(),
                        url: String::new(),
                        state: "OPEN".into(),
                    };
                    vec![issue(20), issue(21)]
                })
            },
        };
        let found = today(&store, 1000, &ask).unwrap();

        let needs: Vec<u64> = found.needs.iter().map(|row| row.id).collect();
        let listed: Vec<u64> = overview::overview(&store, 1000)
            .unwrap()
            .tasks
            .iter()
            .filter(|row| row.group == Group::Needs)
            .map(|row| row.id)
            .collect();
        assert_eq!(needs, listed);
        assert!(needs.contains(&planned) && needs.contains(&open) && !needs.contains(&left));
        // 5 is the task that needs you; 6 is a task's, 7 was opened without Big Pace
        let mine: Vec<(u64, Option<u64>)> =
            found.pulls.iter().map(|p| (p.number, p.task)).collect();
        assert_eq!(mine, [(6, Some(left)), (7, None)]);
        assert_eq!(found.pulls[0].held, ["waits for a review"]);
        assert_eq!(found.reviews.len(), 1);
        let issues: Vec<u64> = found.issues.iter().map(|issue| issue.number).collect();
        assert_eq!(issues, [20]);
        // one line, though all three questions failed
        assert_eq!(found.problems, ["blog: gh is not signed in"]);
        let asked = asked.lock().unwrap();
        assert!(
            asked.iter().all(|repo| repo.starts_with("me/")),
            "{asked:?}"
        );
    }

    #[test]
    fn nothing_waits_where_there_is_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(&folder.path().join("test.db")).unwrap();
        let ask = Ask {
            pulls: &|_| bail!("asked"),
            reviews: &|_| bail!("asked"),
            issues: &|_| bail!("asked"),
        };
        let found = today(&store, 1, &ask).unwrap();
        assert!(found.needs.is_empty() && found.pulls.is_empty() && found.problems.is_empty());
        assert!(found.reviews.is_empty() && found.issues.is_empty());
    }
}
