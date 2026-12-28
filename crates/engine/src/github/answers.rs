//! What GitHub answers with, made sense of.

use std::collections::BTreeMap;

use serde_json::Value;

use super::Ci;
use super::Comment;
use super::Decision;

/// GitHub gives the three kinds in two shapes. Ones without words are left out.
pub(super) fn comments(view: &Value, on_code: &Value) -> Vec<Comment> {
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let mut said = Vec::new();
    let opener = text(&view["author"]["login"]);
    let mut add = |id: String, author: &Value, body: &Value, place: Option<String>, at: &Value| {
        let author = text(&author["login"]);
        let comment = Comment {
            id,
            own: !opener.is_empty() && author == opener,
            author,
            body: text(body).trim().to_string(),
            place,
            at: text(at),
        };
        if !comment.body.is_empty() {
            said.push(comment);
        }
    };
    for (list, at) in [("comments", "createdAt"), ("reviews", "submittedAt")] {
        for one in view[list].as_array().into_iter().flatten() {
            let id = text(&one["id"]);
            add(id, &one["author"], &one["body"], None, &one[at]);
        }
    }
    for one in on_code.as_array().into_iter().flatten() {
        let line = one["line"].as_u64().or(one["original_line"].as_u64());
        let place = one["path"].as_str().map(|path| match line {
            Some(line) => format!("{path}:{line}"),
            None => path.to_string(),
        });
        let id = format!("code-{}", one["id"]);
        add(id, &one["user"], &one["body"], place, &one["created_at"]);
    }
    said.sort_by(|a, b| a.at.cmp(&b.at));
    said
}

/// What the reviews come to. GitHub only says where the repository requires reviews, so
/// otherwise it is what each reviewer said last.
pub(super) fn decision(view: &Value) -> Option<Decision> {
    let required = view["reviewDecision"].as_str().unwrap_or_default();
    match required {
        "CHANGES_REQUESTED" => return Some(Decision::ChangesRequested),
        "APPROVED" => return Some(Decision::Approved),
        _ => {}
    }
    // oldest first, so a later opinion takes the place of an earlier one
    let mut opinions = BTreeMap::new();
    for review in view["reviews"].as_array().into_iter().flatten() {
        let author = review["author"]["login"].as_str().unwrap_or_default();
        match review["state"].as_str() {
            Some("CHANGES_REQUESTED") => opinions.insert(author, Decision::ChangesRequested),
            Some("APPROVED") => opinions.insert(author, Decision::Approved),
            Some("DISMISSED") => opinions.remove(author),
            // a comment changes nobody's mind
            _ => None,
        };
    }
    if opinions.values().any(|&o| o == Decision::ChangesRequested) {
        Some(Decision::ChangesRequested)
    } else if required == "REVIEW_REQUIRED" {
        // approved by somebody, and still not by enough
        None
    } else {
        opinions.values().next().copied()
    }
}

/// What a pull request's checks add up to. Check runs and commit statuses are shaped differently.
pub(super) fn verdict(checks: &[Value]) -> Ci {
    let name = |check: &Value| {
        check["name"]
            .as_str()
            .or_else(|| check["context"].as_str())
            .unwrap_or("a check")
            .to_string()
    };
    let (mut failed, mut halted, mut pending) = (Vec::new(), Vec::new(), false);
    for check in checks {
        let result = match check["state"].as_str() {
            Some(state) => state,
            None if check["status"] != "COMPLETED" => "PENDING",
            None => check["conclusion"].as_str().unwrap_or("PENDING"),
        };
        match result {
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => {}
            "FAILURE" | "ERROR" | "TIMED_OUT" | "STARTUP_FAILURE" => failed.push(name(check)),
            "CANCELLED" | "ACTION_REQUIRED" | "STALE" => halted.push(name(check)),
            _ => pending = true,
        }
    }
    // wait for everything, so a failing round sees all that is wrong
    if pending {
        Ci::Pending
    } else if !failed.is_empty() {
        Ci::Failed(format!("Failed: {}", failed.join(", ")))
    } else if !halted.is_empty() {
        Ci::Halted(halted.join(", "))
    } else if checks.is_empty() {
        Ci::None
    } else {
        Ci::Passed
    }
}

/// The failed GitHub Actions jobs. Other services only give a name.
pub(super) fn failed_jobs(checks: &[Value]) -> Vec<String> {
    checks
        .iter()
        .filter(|check| check["conclusion"] == "FAILURE")
        .filter_map(|check| {
            let (_, job) = check["detailsUrl"].as_str()?.split_once("/job/")?;
            Some(job.split(['?', '#']).next().unwrap_or(job).to_string())
        })
        .collect()
}
