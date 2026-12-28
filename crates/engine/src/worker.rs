//! Keeps tasks moving: runs up to a few at once, waits out usage limits, passes on stop and
//! pause, and picks up whatever was in progress when the app last ended.

use std::collections::{BTreeMap, HashMap};
use std::thread::{self, ScopedJoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::Result;

use crate::commands;
use crate::memory::{self, Due};
use crate::process::Cancel;
use crate::state::State;
use crate::store::Store;
use crate::task::Task;

const TICK: Duration = Duration::from_millis(300);
/// How often a worker says it is there.
const HEARTBEAT: Duration = Duration::from_secs(2);
/// How often pull requests are looked at: those waiting for CI, and those waiting for a person.
const CI_EVERY: Duration = Duration::from_secs(15);
const PR_EVERY: Duration = Duration::from_secs(60);

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

pub struct Worker<'a> {
    pub store: &'a Store,
    /// How many tasks at once; none for what the settings say, as they change.
    pub parallel: Option<usize>,
    /// Stay running when there is nothing to do.
    pub watch: bool,
    /// Works on one task until it needs a person or has to wait. Runs on its own thread; the
    /// flag ends the task's processes.
    pub advance: &'a (dyn Fn(u64, Cancel) -> Result<()> + Sync),
    /// Follows the open pull requests; all of them when the flag is set. Runs on its own
    /// thread, one at a time.
    pub follow: &'a (dyn Fn(bool) -> Result<()> + Sync),
    /// Writes what is due of a project's notes. Runs on its own thread, one at a time.
    pub remember: &'a (dyn Fn(&Due) -> Result<()> + Sync),
    /// Says what the worker is waiting for.
    pub say: &'a dyn Fn(&str),
    /// Says what went wrong.
    pub failed: &'a dyn Fn(&str),
}

type Active<'scope> = BTreeMap<u64, (Cancel, ScopedJoinHandle<'scope, Result<()>>)>;

impl Worker<'_> {
    pub fn run(&self) -> Result<()> {
        thread::scope(|scope| {
            let mut active: Active = BTreeMap::new();
            let outcome = self.keep_running(scope, &mut active);
            // after an error, don't leave agents running
            if outcome.is_err() {
                active.values().for_each(|(cancel, _)| cancel.set());
            }
            // the screens stop showing tasks as running at once, not only when it goes silent
            let gone = self.store.set_worker_seen(0);
            outcome.and(gone)
        })
    }

    fn keep_running<'scope, 'env>(
        &'env self,
        scope: &'scope thread::Scope<'scope, 'env>,
        active: &mut Active<'scope>,
    ) -> Result<()> {
        // Tasks whose engine failed outright, as they were then: starting one again while
        // nothing about it has changed would fail the same way.
        let mut broken: HashMap<u64, State> = HashMap::new();
        let mut announced = 0;
        let (mut looked, mut looked_at_all) = (None::<Instant>, None::<Instant>);
        let (mut said_ci, mut follow_error) = (false, String::new());
        let mut following: Option<ScopedJoinHandle<'scope, Result<()>>> = None;
        let mut writing: Option<ScopedJoinHandle<'scope, Result<()>>> = None;
        // what was last written from, so that one that stays due is not started over and over
        let mut written = None;
        let mut heard = None::<Instant>;
        let mut busy = Vec::new();
        self.store.set_busy(&busy)?;
        loop {
            if heard.is_none_or(|at| at.elapsed() >= HEARTBEAT) {
                self.store.set_worker_seen(now())?;
                heard = Some(Instant::now());
            }
            self.reap(active, &mut broken)?;

            commands::wake(self.store, now())?;
            commands::release(self.store, now())?;
            for id in self.store.requested()? {
                match active.get(&id) {
                    // the engine reads the request once its processes have ended
                    Some((cancel, _)) => cancel.set(),
                    None => commands::apply_request(self.store, id)?,
                }
            }

            if let Some(handle) = following.take_if(|handle| handle.is_finished()) {
                // GitHub being out of reach is no reason to stop working
                match handle.join() {
                    Ok(Ok(())) => follow_error.clear(),
                    Ok(Err(error)) => {
                        let error = format!("{error:#}");
                        if error != follow_error {
                            (self.failed)(&error);
                            follow_error = error;
                        }
                    }
                    Err(_) => (self.failed)("looking at the pull requests crashed"),
                }
            }
            let due = |last: Option<Instant>, every| last.is_none_or(|at| at.elapsed() >= every);
            if following.is_none()
                && due(looked, CI_EVERY)
                && self.store.tasks()?.iter().any(|t| t.pr.is_some())
            {
                let all = due(looked_at_all, PR_EVERY);
                let follow = self.follow;
                following = Some(scope.spawn(move || follow(all)));
                looked = Some(Instant::now());
                if all {
                    looked_at_all = looked;
                }
            }

            if let Some(handle) = writing.take_if(|handle| handle.is_finished()) {
                match handle.join() {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => (self.failed)(&format!(
                        "the notes about a project could not be written: {error:#}"
                    )),
                    Err(_) => (self.failed)("writing the notes about a project crashed"),
                }
            }
            if writing.is_none()
                && let Some(due) = memory::due(self.store, now())?
                && written.as_ref() != Some(&due)
            {
                written = Some(due.clone());
                (self.say)("Writing the notes about a project.");
                let remember = self.remember;
                writing = Some(scope.spawn(move || remember(&due)));
            }

            let limit = match self.parallel {
                Some(limit) => limit,
                None => self.store.settings()?.most_at_once(),
            };
            let tasks = self.store.tasks()?;
            broken.retain(|id, state| tasks.iter().any(|t| t.id == *id && t.state == *state));
            self.start(scope, active, &broken, &tasks, limit);

            let now_busy: Vec<u64> = if active.len() >= limit {
                active.keys().copied().collect()
            } else {
                Vec::new()
            };
            if now_busy != busy {
                busy = now_busy;
                self.store.set_busy(&busy)?;
            }

            if active.is_empty()
                && !self.say_what_is_waited_for(&tasks, &mut announced, &mut said_ci)?
                && !self.watch
                && following.is_none()
                && writing.is_none()
                && crate::queue::due(self.store, now())?.is_empty()
            {
                return Ok(());
            }
            thread::sleep(TICK);
        }
    }

    /// Collects the engines that have ended, and gives up on the tasks they failed on.
    fn reap(&self, active: &mut Active, broken: &mut HashMap<u64, State>) -> Result<()> {
        let finished: Vec<u64> = active
            .iter()
            .filter(|(_, (_, handle))| handle.is_finished())
            .map(|(&id, _)| id)
            .collect();
        for id in finished {
            let Some((_, handle)) = active.remove(&id) else {
                continue;
            };
            let failure = match handle.join() {
                Ok(Ok(())) => continue,
                Ok(Err(error)) => format!("{error:#}"),
                Err(_) => "the engine crashed".into(),
            };
            (self.failed)(&format!("task {id} could not be worked on: {failure}"));
            let state = commands::give_up(self.store, id, &failure)?;
            broken.insert(id, state);
        }
        Ok(())
    }

    /// Starts an engine for each task that has a step to run, as far as the limit goes.
    fn start<'scope, 'env>(
        &'env self,
        scope: &'scope thread::Scope<'scope, 'env>,
        active: &mut Active<'scope>,
        broken: &HashMap<u64, State>,
        tasks: &[Task],
        limit: usize,
    ) {
        for task in tasks {
            let id = task.id;
            if active.len() >= limit {
                break;
            }
            if task.state.is_running() && !active.contains_key(&id) && !broken.contains_key(&id) {
                let cancel = Cancel::default();
                let flag = cancel.clone();
                let advance = self.advance;
                active.insert(id, (cancel, scope.spawn(move || advance(id, flag))));
            }
        }
    }

    /// With nothing running: says what there is to wait for, once. False where there is nothing.
    fn say_what_is_waited_for(
        &self,
        tasks: &[Task],
        announced: &mut u64,
        said_ci: &mut bool,
    ) -> Result<bool> {
        let checking = tasks
            .iter()
            .any(|task| matches!(task.state, State::Checking { .. }));
        let next = tasks
            .iter()
            .filter_map(|task| match task.state {
                State::Waiting { until, .. } => Some((until, "the usage limit")),
                State::Ready if task.queue.is_none() => {
                    task.start_at.map(|at| (at, "a scheduled task"))
                }
                _ => None,
            })
            .min();
        match next {
            Some((until, what)) if until != *announced => {
                *announced = until;
                (self.say)(&format!(
                    "Waiting for {what} until {}. Ctrl+C is safe: `bigpace work` continues \
                     later.",
                    self.store.clock(until)?
                ));
            }
            Some(_) => {}
            None if checking => {
                if !*said_ci {
                    *said_ci = true;
                    (self.say)("Waiting for CI. Ctrl+C is safe: `bigpace work` continues later.");
                }
            }
            None => return Ok(false),
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::*;
    use crate::state::Need;
    use crate::store::Request;
    use crate::task::{PullRequest, Size, Task};

    fn store_with(folder: &Path, states: &[State]) -> Store {
        let store = Store::open(&folder.join("test.db")).unwrap();
        for state in states {
            store
                .add_task(|id| {
                    let mut task =
                        Task::new(id, "p".into(), "t".into(), vec!["x".into()], Size::Small);
                    task.state = state.clone();
                    task
                })
                .unwrap();
        }
        store
    }

    fn finish(folder: &Path, id: u64) -> Result<()> {
        let store = Store::open(&folder.join("test.db"))?;
        store.update_task(id, |task| {
            task.state = State::Done;
            Ok(())
        })?;
        Ok(())
    }

    fn work(store: &Store, advance: &(dyn Fn(u64, Cancel) -> Result<()> + Sync)) {
        Worker {
            store,
            parallel: Some(2),
            watch: false,
            advance,
            follow: &|_| Ok(()),
            remember: &|_| Ok(()),
            say: &|_| {},
            failed: &|_| {},
        }
        .run()
        .unwrap();
    }

    #[test]
    fn runs_every_queued_task_two_at_a_time() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path();
        let store = store_with(path, &vec![State::Planning; 5]);
        let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        work(&store, &|id, _| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(400));
            running.fetch_sub(1, Ordering::SeqCst);
            finish(path, id)
        });
        assert_eq!(most.load(Ordering::SeqCst), 2);
        assert!(
            store
                .tasks()
                .unwrap()
                .iter()
                .all(|t| t.state == State::Done)
        );
    }

    #[test]
    fn a_waiting_task_continues_when_its_time_has_come() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path();
        let until = now() + 2;
        let waiting = State::Waiting {
            until,
            resume: Box::new(State::Planning),
        };
        let store = store_with(path, &[waiting]);
        let seen = Mutex::new(Vec::new());
        work(&store, &|id, _| {
            seen.lock().unwrap().push((id, now()));
            finish(path, id)
        });
        let seen = seen.into_inner().unwrap();
        assert!(matches!(seen[..], [(1, at)] if at >= until), "{seen:?}");
    }

    #[test]
    fn a_stop_request_cancels_the_running_task() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path();
        let store = store_with(path, &[State::Planning]);
        work(&store, &|id, cancel| {
            let store = Store::open(&path.join("test.db"))?;
            store.set_request(id, Request::Stop)?;
            let started = Instant::now();
            while !cancel.is_set() && started.elapsed() < Duration::from_secs(10) {
                thread::sleep(Duration::from_millis(50));
            }
            assert!(cancel.is_set());
            commands::apply_request(&store, id)
        });
        assert!(matches!(
            store.task(1).unwrap().state,
            State::Stopped { .. }
        ));
    }

    #[test]
    fn a_task_whose_engine_fails_is_not_started_over_and_over() {
        let folder = tempfile::tempdir().unwrap();
        let store = store_with(folder.path(), &[State::Planning]);
        let calls = AtomicUsize::new(0);
        work(&store, &|_, _| {
            calls.fetch_add(1, Ordering::SeqCst);
            anyhow::bail!("broken")
        });
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        let State::NeedsYou {
            need: Need::StepFailed { reason },
            ..
        } = store.task(1).unwrap().state
        else {
            panic!("it must not stay looking as if it runs");
        };
        assert_eq!(reason, "broken");
    }

    #[test]
    fn a_task_that_failed_is_started_again_once_it_has_changed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path();
        let store = store_with(path, &[State::Planning, State::Planning]);
        let calls = AtomicUsize::new(0);
        work(&store, &|id, _| {
            let store = Store::open(&path.join("test.db"))?;
            if id == 1 {
                if calls.fetch_add(1, Ordering::SeqCst) > 0 {
                    return finish(path, id);
                }
                // as when GitHub can't be told not to merge a task that was just stopped
                store.update_task(id, |task| {
                    task.state = State::Stopped {
                        resume: Box::new(State::Planning),
                    };
                    Ok(())
                })?;
                anyhow::bail!("GitHub is out of reach");
            }
            // the other task keeps the worker going while the person tries the first again
            thread::sleep(Duration::from_secs(1));
            commands::start(&store, 1, None)?;
            thread::sleep(Duration::from_secs(1));
            finish(path, id)
        });
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(store.task(1).unwrap().state, State::Done);
    }

    #[test]
    fn looking_at_pull_requests_holds_nothing_up() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path();
        let store = store_with(path, &[State::Planning, State::Checking { round: 1 }]);
        store
            .update_task(2, |task| {
                task.pr = Some(PullRequest {
                    number: 5,
                    ..PullRequest::default()
                });
                Ok(())
            })
            .unwrap();
        let (looked, early) = (AtomicBool::new(false), AtomicBool::new(false));
        Worker {
            store: &store,
            parallel: Some(2),
            watch: false,
            advance: &|id, _| {
                early.store(!looked.load(Ordering::SeqCst), Ordering::SeqCst);
                finish(path, id)
            },
            // GitHub being slow
            follow: &|_| {
                thread::sleep(Duration::from_secs(1));
                looked.store(true, Ordering::SeqCst);
                finish(path, 2)
            },
            remember: &|_| Ok(()),
            say: &|_| {},
            failed: &|_| {},
        }
        .run()
        .unwrap();
        assert!(early.load(Ordering::SeqCst), "the task waited for GitHub");
    }
}
