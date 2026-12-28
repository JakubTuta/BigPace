//! What the app says while its window is out of sight: the tray and notifications.

use std::collections::HashMap;

use anyhow::Result;

use crate::overview::{Group, Icon, Overview, Row};
use crate::state::State;
use crate::store::Store;

/// What the tray icon shows, the most pressing last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrayState {
    Idle,
    Running,
    Waiting,
    Needs,
}

/// The tray icon and the words around it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tray {
    pub state: TrayState,
    pub tooltip: String,
    pub needs: String,
    pub running: String,
    pub waiting: String,
}

pub fn tray(overview: &Overview) -> Tray {
    let counts = &overview.counts;
    let state = if counts.needs > 0 {
        TrayState::Needs
    } else if counts.waiting > 0 {
        TrayState::Waiting
    } else if counts.running > 0 {
        TrayState::Running
    } else {
        TrayState::Idle
    };
    let said: Vec<String> = [
        (counts.needs, "need you"),
        (counts.running, "running"),
        (counts.waiting, "waiting"),
    ]
    .iter()
    .filter(|(count, _)| *count > 0)
    .map(|(count, words)| format!("{count} {words}"))
    .collect();
    Tray {
        state,
        tooltip: if said.is_empty() {
            "Big Pace".into()
        } else {
            format!("Big Pace · {}", said.join(" · "))
        },
        needs: format!("Needs you ({})", counts.needs),
        running: format!("Running ({})", counts.running),
        waiting: match &overview.waiting_until {
            Some(time) => format!("Waiting until {time}"),
            None => format!("Waiting ({})", counts.waiting),
        },
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum News {
    Needs,
    Waiting,
    Resumed,
    Done,
}

fn news(before: Option<&Row>, after: &Row) -> Option<News> {
    let was = before.map(|row| row.icon);
    if after.group == Group::Needs {
        let same = before.is_some_and(|b| b.group == Group::Needs && b.label == after.label);
        return (!same).then_some(News::Needs);
    }
    match (was, after.icon) {
        (Some(Icon::Waiting), Icon::Waiting) => None,
        (_, Icon::Waiting) => Some(News::Waiting),
        (Some(Icon::Waiting), Icon::Running) => Some(News::Resumed),
        // one that was never seen going didn't just finish
        (Some(was), Icon::Done) if was != Icon::Done => Some(News::Done),
        _ => None,
    }
}

/// What has happened between two looks at the tasks that is worth interrupting for. Several of a
/// kind make one notification.
pub fn notices(before: &Overview, after: &Overview) -> Vec<Notice> {
    let seen: HashMap<u64, &Row> = before.tasks.iter().map(|row| (row.id, row)).collect();
    let found: Vec<(News, &Row)> = after
        .tasks
        .iter()
        .filter_map(|row| Some((news(seen.get(&row.id).copied(), row)?, row)))
        .collect();
    [News::Needs, News::Waiting, News::Resumed, News::Done]
        .into_iter()
        .filter_map(|kind| {
            let rows: Vec<&Row> = found
                .iter()
                .filter(|(news, _)| *news == kind)
                .map(|(_, row)| *row)
                .collect();
            let titles = || {
                let titles: Vec<&str> = rows.iter().map(|row| row.title.as_str()).collect();
                titles.join(", ")
            };
            Some(match rows.as_slice() {
                [] => return None,
                [row] => Notice {
                    title: match kind {
                        News::Resumed => "Continued after the limit reset".into(),
                        _ => row.label.clone(),
                    },
                    body: format!("{} · {}", row.title, row.project),
                },
                many => {
                    let count = many.len();
                    Notice {
                        title: match kind {
                            News::Needs => format!("{count} tasks need you"),
                            News::Waiting => match &after.waiting_until {
                                Some(time) => format!(
                                    "{count} tasks are waiting for the limit reset at {time}"
                                ),
                                None => format!("{count} tasks are waiting"),
                            },
                            News::Resumed => format!("{count} tasks continued"),
                            News::Done => format!("{count} tasks are done"),
                        },
                        body: titles(),
                    }
                }
            })
        })
        .collect()
}

/// What to ask before quitting, if that would leave work standing. `answering` is how many
/// chats are being answered now.
pub fn quit_question(store: &Store, answering: usize, planning: bool) -> Result<Option<String>> {
    let unfinished = store
        .tasks()?
        .iter()
        .filter(|task| {
            task.state.is_running()
                || matches!(task.state, State::Waiting { .. } | State::Checking { .. })
                // queued and scheduled ones start only while the app is open
                || (task.state == State::Ready
                    && (task.queue.is_some() || task.start_at.is_some()))
        })
        .count();
    let tasks = match unfinished {
        0 => None,
        1 => Some("1 task isn't finished. It stands still until you open Big Pace again.".into()),
        many => Some(format!(
            "{many} tasks aren't finished. They stand still until you open Big Pace again."
        )),
    };
    let chats =
        (answering > 0).then_some("A chat is still being answered: quitting loses that answer.");
    let project = planning
        .then_some("A new project is still being planned: quitting means asking for it again.");
    let said: Vec<String> = [tasks, chats.map(String::from), project.map(String::from)]
        .into_iter()
        .flatten()
        .collect();
    Ok(Some(said.join(" ")).filter(|said| !said.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overview::{Counts, PlanUsage};

    fn row(id: u64, group: Group, icon: Icon, label: &str) -> Row {
        Row {
            id,
            title: format!("t{id}"),
            project: "p".into(),
            group,
            icon,
            short: String::new(),
            queue: None,
            label: label.into(),
            time: String::new(),
        }
    }

    fn seen(tasks: Vec<Row>) -> Overview {
        let count = |group| tasks.iter().filter(|row| row.group == group).count();
        Overview {
            counts: Counts {
                needs: count(Group::Needs),
                running: count(Group::Running),
                waiting: count(Group::Waiting),
            },
            tasks,
            projects: Vec::new(),
            queues: Vec::new(),
            usage: PlanUsage::default(),
            credits: None,
            blocked: None,
            waiting_until: None,
        }
    }

    fn running(id: u64) -> Row {
        row(id, Group::Running, Icon::Running, "Planning")
    }

    #[test]
    fn a_task_that_comes_to_need_you_is_told_once() {
        let asks = || row(1, Group::Needs, Icon::Needs, "Plan ready for you");
        let told = notices(&seen(vec![running(1)]), &seen(vec![asks()]));
        assert_eq!(
            told,
            [Notice {
                title: "Plan ready for you".into(),
                body: "t1 · p".into()
            }]
        );
        assert!(notices(&seen(vec![asks()]), &seen(vec![asks()])).is_empty());
    }

    #[test]
    fn several_of_a_kind_make_one_notification() {
        let done = |id| row(id, Group::Done, Icon::Done, "Merged");
        let told = notices(
            &seen(vec![running(1), running(2)]),
            &seen(vec![done(1), done(2)]),
        );
        assert_eq!(
            told,
            [Notice {
                title: "2 tasks are done".into(),
                body: "t1, t2".into()
            }]
        );
        // done long ago and only now read is no news
        assert!(notices(&seen(vec![]), &seen(vec![done(3)])).is_empty());
    }

    #[test]
    fn what_you_did_yourself_is_no_news() {
        let paused = row(1, Group::Waiting, Icon::Paused, "Paused by you");
        let stopped = row(2, Group::Done, Icon::Stopped, "Stopped by you");
        let before = seen(vec![running(1), running(2)]);
        assert!(notices(&before, &seen(vec![paused, stopped])).is_empty());
    }

    #[test]
    fn the_tray_shows_the_most_pressing_thing() {
        let waiting = row(2, Group::Waiting, Icon::Waiting, "Waiting");
        let mut looked = seen(vec![running(1), waiting]);
        looked.waiting_until = Some("15:45".into());
        let shown = tray(&looked);
        assert_eq!(shown.state, TrayState::Waiting);
        assert_eq!(shown.tooltip, "Big Pace · 1 running · 1 waiting");
        assert_eq!(shown.waiting, "Waiting until 15:45");
        assert_eq!(tray(&seen(vec![])).state, TrayState::Idle);
    }
}
