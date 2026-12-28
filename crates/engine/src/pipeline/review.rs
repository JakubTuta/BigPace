//! The review step, and what becomes of its findings.

use anyhow::{Context, Result, bail};

use super::Answer;
use super::Engine;
use crate::models::Role;
use crate::prompts;
use crate::protect;
use crate::reading::For;
use crate::sandbox::Profile;
use crate::screen;
use crate::state::{Event, Need, State};
use crate::task::{Polish, Project, Review, Task};

/// Why a pass over small findings is given up, if this is how it ends. It can't stop a task,
/// except where a safety rule was broken: that the person must see.
pub(super) fn spoils_polish(task: &Task, event: &Event) -> Option<String> {
    task.polish.as_ref()?;
    match event {
        Event::ChecksFailed => Some("the checks failed".into()),
        Event::ReviewFailed { .. } => Some("the review found problems".into()),
        Event::Stuck(Need::Blocked { .. }) => None,
        Event::Stuck(need) => Some(need.in_a_line(task.max_rounds)),
        _ => None,
    }
}

impl Engine<'_> {
    /// Goes back to what passed review, where fixing its small findings didn't work out.
    pub(super) fn drop_polish(&self, task: &mut Task, why: &str) -> Result<()> {
        let Some(polish) = task.polish.take() else {
            return Ok(());
        };
        let reset = ["reset", "-q", "--hard", &polish.commit];
        self.sandbox.git(&task.key(), &reset)?;
        self.restore_folder(task)?;
        task.review = Some(polish.review);
        task.check_report = polish.check_report;
        task.handover = polish.handover;
        task.warnings = polish.warnings;
        task.feedback = None;
        task.answered = None;
        task.conversations.clear();
        self.note(
            task,
            &format!(
                "fixing the small findings didn't work out, {why}: finishing with what passed \
                 review"
            ),
        )
    }

    /// What the reviewer's diff starts from, so that it holds only what the agents changed.
    fn reviewed_from(&self, task: &Task) -> Result<String> {
        let base = task.base_commit.clone().context("the task has no base")?;
        match &task.from_commit {
            // After an update the base is the pull request's, which doesn't have what the person
            // had committed. Both together are what the agents' work stands on. Where git can't
            // combine them, the reviewer gets the person's commits too rather than too little.
            Some(from) if *from != base => {
                Ok(self.repo(task).merged_tree(from, &base).unwrap_or(base))
            }
            _ => Ok(base),
        }
    }

    pub(crate) fn review(&self, task: &mut Task, project: &Project) -> Result<Event> {
        let from = self.reviewed_from(task)?;
        let diff = self.repo(task).diff(&from)?;
        let prompt = prompts::reviewer(task, &from, &diff, &self.files_for(task, For::Reviewer));
        let again = match self.earlier(task, Role::Reviewer, false)? {
            Some(before) => {
                let since = self.repo(task).diff(&before.commit)?;
                let said = prompts::reviewer_again(task, &before.commit, &since);
                Some((before.session, said))
            }
            None => None,
        };
        let screen = self.store.project(&task.project)?.screen;
        // Only the reviewer's own pictures count. A run that goes on keeps the ones it took.
        let step = format!("{:?}", task.state);
        if screen.is_some()
            && task
                .answered
                .as_ref()
                .is_none_or(|before| before.step != step)
            && self.store.session(task.id, &step)?.is_none()
        {
            let clear = "rm -rf .bigpace-screenshots";
            self.sandbox.run(&task.key(), Profile::Checks, clear)?;
        }
        let answer = self.ask(task, Role::Reviewer, prompt, again, false);
        self.restore_folder(task)?;
        let mut review: Review = match answer? {
            Answer::Got(review) => review,
            Answer::Stop(event) => return Ok(event),
        };
        if review.done_when.len() != task.done_when.len() {
            // no use starting a retry from this answer
            task.answered = None;
            self.forget(task, Role::Reviewer)?;
            bail!("the reviewer didn't judge every \"Done when\" item");
        }
        for finding in &mut review.findings {
            finding.tests |= protect::is_test_file(finding.path());
        }
        match (screen, self.store.folder()) {
            (Some(_), Some(data)) => screen::keep(self.sandbox, data, &task.key(), &mut review)?,
            // nothing was there to take them with, or nowhere to keep them
            _ => review.done_when.iter_mut().for_each(|v| v.pictures.clear()),
        }
        // only a tester's own tests are kept from the implementer
        let gated = project.tester_writes(task.size);
        let tests = gated && review.findings.iter().any(|f| f.blocking && f.tests);
        let passes = review.passes(task.done_when.len());
        if !passes {
            let mut feedback = String::from("The review found:\n");
            for (item, verdict) in task.done_when.iter().zip(&review.done_when) {
                if !verdict.met {
                    feedback.push_str(&format!("- not done: {item}: {}\n", verdict.evidence));
                }
            }
            for finding in review.findings.iter().filter(|f| f.blocking) {
                let whose = match gated && finding.tests {
                    true => " (a test: the tester's to fix)",
                    false => "",
                };
                feedback.push_str(&format!(
                    "- {} {}{whose}\n",
                    finding.file, finding.description
                ));
            }
            task.feedback = Some(feedback);
        }
        let unmet: Vec<String> = task
            .done_when
            .iter()
            .zip(&review.done_when)
            .filter(|(_, verdict)| !verdict.met)
            .map(|(item, verdict)| format!("{item}: {}", verdict.evidence))
            .collect();
        for unmet in unmet {
            task.learn(&format!("the review found this not done: {unmet}"));
        }
        // a matter of taste is nothing to learn from
        for finding in review.findings.iter().filter(|f| f.blocking || f.fix) {
            task.learn(&format!(
                "the review found: {} {}",
                finding.file, finding.description
            ));
        }
        if let State::Reviewing { round } = task.state {
            let unmet = review.done_when.iter().filter(|v| !v.met).count();
            let open = unmet + review.findings.iter().filter(|f| f.blocking).count();
            let ended = match (passes, open) {
                (true, _) => "passed review".to_string(),
                (false, 1) => "review found 1 change".to_string(),
                (false, open) => format!("review found {open} changes"),
            };
            self.record(task, round, &ended)?;
        }
        let small: Vec<String> = review
            .findings
            .iter()
            .filter(|f| !f.blocking && f.fix && !(gated && f.tests))
            .map(|f| format!("- {} {}\n", f.file, f.description))
            .collect();
        if passes && !task.polished && !small.is_empty() {
            task.polished = true;
            task.polish = Some(Polish {
                commit: self.repo(task).head()?,
                review: review.clone(),
                check_report: task.check_report.clone(),
                handover: task.handover.clone(),
                warnings: task.warnings.clone(),
            });
            task.feedback = Some(format!(
                "The change passed review. Fix these small things too, and change nothing \
                 else:\n{}",
                small.concat()
            ));
            task.review = Some(review);
            return Ok(Event::Polish);
        }
        if passes {
            task.polish = None;
        }
        task.review = Some(review);
        Ok(if passes {
            Event::ReviewPassed
        } else {
            Event::ReviewFailed { tests }
        })
    }
}
