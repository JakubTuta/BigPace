//! Text to and from GitHub.

/// "owner/name" from the address of a GitHub remote.
pub fn repo_from_url(url: &str) -> Option<String> {
    let path = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|start| url.trim().strip_prefix(start))?;
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    let (owner, name) = path.split_once('/')?;
    (!owner.is_empty() && !name.is_empty() && !name.contains('/')).then(|| path.to_string())
}

/// The list under a "Done when" or "Acceptance criteria" heading of an issue.
pub fn done_when(body: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut inside = false;
    for line in body.lines().map(str::trim) {
        let heading = line
            .trim_matches(|c: char| matches!(c, '#' | '*' | '_' | ':') || c.is_whitespace())
            .to_lowercase();
        if heading == "done when" || heading == "acceptance criteria" {
            inside = true;
            continue;
        }
        if !inside || line.is_empty() {
            continue;
        }
        match list_item(line) {
            Some(item) => items.push(item.to_string()),
            // the next heading or paragraph ends the list
            None => inside = false,
        }
    }
    items
}

fn list_item(line: &str) -> Option<&str> {
    let numbered = || {
        let rest = line.trim_start_matches(|c: char| c.is_ascii_digit());
        (rest.len() < line.len()).then(|| rest.strip_prefix(". ").or(rest.strip_prefix(") ")))?
    };
    let item = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(numbered)?;
    let item = ["[ ]", "[x]", "[X]"]
        .iter()
        .find_map(|mark| item.strip_prefix(mark))
        .unwrap_or(item)
        .trim();
    (!item.is_empty()).then_some(item)
}

/// Markdown that can't notify anyone or close an issue: mentions and issue references that an
/// agent or an issue wrote are shown as code.
pub fn quiet(text: &str) -> String {
    // a mark without a partner would let what follows it pass as code
    let text = if text.matches('`').count() % 2 == 1 {
        text.replace('`', "'")
    } else {
        text.to_string()
    };
    let reference = |word: &str| {
        let after = |mark: char, then: fn(char) -> bool| {
            word.split(mark).skip(1).any(|rest| rest.starts_with(then))
        };
        after('@', |c| c.is_ascii_alphanumeric())
            || after('#', |c| c.is_ascii_digit())
            || word.to_ascii_lowercase().contains("gh-")
            || word.contains("/issues/")
            || word.contains("/pull/")
    };
    text.split('`')
        .enumerate()
        .map(|(index, part)| {
            // odd parts are already code
            if index % 2 == 1 {
                return part.to_string();
            }
            part.split_inclusive(char::is_whitespace)
                .map(|piece| {
                    let word = piece.trim_end();
                    if reference(word) {
                        format!("`{word}`{}", &piece[word.len()..])
                    } else {
                        piece.to_string()
                    }
                })
                .collect()
        })
        .collect::<Vec<_>>()
        .join("`")
}

/// The same for titles and commit messages, where code marks don't work.
pub fn plain(text: &str) -> String {
    text.replace(['@', '#'], "")
}
