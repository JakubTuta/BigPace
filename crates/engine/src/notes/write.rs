//! The facts, worded by the notes agent and laid out as a note.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{Value, json};

use super::FOLDER;
use super::Fact;
use super::Gathered;
use super::Kind;
use super::Outside;
use super::Section;
use super::Written;
use super::cut;
use super::file;
use super::gather;
use super::start;
use crate::agent::Reach;
use crate::errand::{self, Brief, Errand};
use crate::models::Role;
use crate::projects::git;
use crate::store::{self, Store};

/// Project and number names after a line, at most.
const MOST_NAMED: usize = 6;

const LONGEST_LINE: usize = 300;

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub(super) fn id(index: usize) -> String {
    format!("f{}", index + 1)
}

pub(super) fn prompt(kind: Kind, facts: &[Fact]) -> String {
    let length = match kind {
        Kind::Daily => "Keep it short enough to say in a minute.",
        Kind::Weekly => "Group small pieces of work, at most 15 lines.",
        Kind::Monthly => "It covers a month: group done work by theme, at most 12 lines.",
    };
    let facts: Vec<Value> = facts
        .iter()
        .enumerate()
        .map(|(index, fact)| {
            json!({
                "id": id(index),
                "section": fact.section.title(),
                "project": fact.project,
                "what": cut(&fact.what, 200),
                "status": fact.status,
                "more": fact.more,
            })
        })
        .collect();
    format!(
        "Word a {} note. {length}\n\nFacts:\n{}\n",
        kind.name(),
        Value::from(facts)
    )
}

#[derive(Deserialize)]
struct Answer {
    lines: Vec<Line>,
}

#[derive(Deserialize)]
struct Line {
    text: String,
    facts: Vec<String>,
}

/// A repository with one empty commit, for the folder the agent runs in.
fn empty_repository(data: &Path) -> Result<PathBuf> {
    let repo = data.join("notes-repo");
    let made = repo.join(".git").exists()
        && git(&repo, &["rev-parse", "--verify", "-q", "refs/heads/main"]).is_ok();
    if !made {
        fs::create_dir_all(&repo)?;
        git(&repo, &["init", "-q"])?;
        git(&repo, &["symbolic-ref", "HEAD", "refs/heads/main"])?;
        git(
            &repo,
            &[
                "-c",
                "user.name=Big Pace",
                "-c",
                "user.email=bigpace@localhost",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "--no-verify",
                "--allow-empty",
                "-m",
                "empty",
            ],
        )?;
    }
    Ok(repo)
}

fn ask(
    store: &Store,
    outside: &Outside,
    kind: Kind,
    facts: &[Fact],
    data: &Path,
    date: &str,
    now: u64,
) -> Result<Vec<Line>> {
    let errand = Errand {
        role: Role::Notes,
        folder: FOLDER,
        repo: &empty_repository(data)?,
        start: "refs/heads/main",
        log: store::logs(data)
            .join(FOLDER)
            .join(format!("{date}-{}.jsonl", kind.name())),
        reach: Reach::default(),
        own: None,
        memory: None,
        choice: None,
        schema: None,
    };
    let prompt = prompt(kind, facts);
    let done: errand::Done<Answer> = errand::run(
        store,
        outside.sandbox,
        outside.agent,
        now,
        errand,
        &mut |_| {
            Ok(Brief {
                prompt: prompt.clone(),
                trusted: "HEAD".into(),
            })
        },
    )?;
    let answer = done.answer;
    Ok(answer.lines)
}

/// Text from outside, as one line that links nowhere and holds no HTML.
pub(super) fn clean(text: &str) -> String {
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    // [words](address) and ![words](address) keep their words
    while let Some(middle) = text.find("](") {
        let start = text[..middle].rfind('[');
        let end = text[middle..].find(')').map(|end| middle + end);
        let (Some(start), Some(end)) = (start, end) else {
            text.replace_range(middle..middle + 2, "] (");
            continue;
        };
        let words = text[start + 1..middle].to_string();
        let start = start - usize::from(text[..start].ends_with('!'));
        text.replace_range(start..=end, &words);
    }
    let mut from = 0;
    while let Some(open) = text[from..].find('<').map(|open| from + open) {
        let tag =
            text[open + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        match text[open..].find('>') {
            Some(close) if tag => text.replace_range(open..=open + close, ""),
            _ => from = open + 1,
        }
    }
    let words: Vec<&str> = text
        .split_whitespace()
        .filter(|word| !word.contains("://") && !word.to_ascii_lowercase().starts_with("www."))
        .collect();
    let text = words.join(" ");
    cut(
        text.trim_start_matches(['#', '-', '*', '>', ' ']),
        LONGEST_LINE,
    )
}

/// The projects and numbers a line is about, in brackets after it.
pub(super) fn named(facts: &[&Fact]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for name in facts.iter().map(|fact| fact.project.as_str()).chain(
        facts
            .iter()
            .flat_map(|f| f.named.iter().map(String::as_str)),
    ) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let more = if names.len() > MOST_NAMED {
        ", …"
    } else {
        ""
    };
    names.truncate(MOST_NAMED);
    format!(" ({}{more})", names.join(", "))
}

/// The lines of each section. Which one a line goes in is decided by the facts it names, and
/// what holds work up is told whether the agent did or not.
fn sections(facts: &[Fact], lines: Vec<Line>) -> BTreeMap<Section, Vec<String>> {
    let ids: HashMap<String, usize> = (0..facts.len()).map(|index| (id(index), index)).collect();
    let mut sections: BTreeMap<Section, Vec<String>> = BTreeMap::new();
    let mut told = HashSet::new();
    for line in lines {
        // a line naming a fact that isn't there was made up
        let Some(covered) = line
            .facts
            .iter()
            .map(|id| ids.get(id).copied())
            .collect::<Option<Vec<usize>>>()
        else {
            continue;
        };
        let text = clean(&line.text);
        let about: Vec<&Fact> = covered.iter().map(|&index| &facts[index]).collect();
        let Some(section) = about.iter().map(|fact| fact.section).max() else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        told.extend(covered);
        sections
            .entry(section)
            .or_default()
            .push(format!("{text}{}", named(&about)));
    }
    let worded: HashSet<Section> = sections.keys().copied().collect();
    for (index, fact) in facts.iter().enumerate() {
        let needed = fact.section == Section::Held || !worded.contains(&fact.section);
        if needed && !told.contains(&index) {
            let text = clean(&format!("{}: {}", fact.what, fact.status));
            sections
                .entry(fact.section)
                .or_default()
                .push(format!("{text}{}", named(&[fact])));
        }
    }
    sections
}

fn render(
    store: &Store,
    kind: Kind,
    (from, now): (u64, u64),
    gathered: &Gathered,
    lines: Vec<Line>,
) -> Result<String> {
    let today = store.day(now, 0)?;
    let month = |month: u32| MONTHS[month as usize - 1];
    let said = |unix: u64| -> Result<String> {
        let day = store.day(unix, 0)?;
        Ok(format!(
            "{} {} {}",
            day.day,
            month(day.month),
            store.clock(unix)?
        ))
    };
    let mut text = format!(
        "# {} · {} {} {} {}\n\nCovers {} to {}.\n",
        kind.title(),
        WEEKDAYS[today.weekday as usize - 1],
        today.day,
        month(today.month),
        &today.date[..4],
        said(from)?,
        said(now)?,
    );
    if gathered.facts.is_empty() {
        text.push_str("\nNothing recorded in this period.\n");
    } else {
        let mut sections = sections(&gathered.facts, lines);
        for section in Section::ALL {
            text.push_str(&format!("\n## {}\n\n", section.title()));
            match sections.remove(&section) {
                Some(lines) => {
                    for line in lines {
                        text.push_str(&format!("- {line}\n"));
                    }
                }
                None => text.push_str("Nothing.\n"),
            }
        }
    }
    if !gathered.missing.is_empty() {
        text.push_str(&format!("\nMissing: {}.\n", gathered.missing.join("; ")));
    }
    Ok(text)
}

/// Writes today's note of a kind. One that is there already is only replaced if asked.
pub fn write(
    store: &Store,
    outside: &Outside,
    kind: Kind,
    data: &Path,
    folder: &Path,
    now: u64,
    replace: bool,
) -> Result<Written> {
    let date = store.day(now, 0)?.date;
    let path = file(folder, kind, &date)?;
    if !replace && path.exists() {
        return Ok(Written::Exists(date));
    }
    let from = start(store, kind, now)?;
    let gathered = gather(store, outside, from)?;
    let lines = if gathered.facts.is_empty() {
        Vec::new()
    } else {
        ask(store, outside, kind, &gathered.facts, data, &date, now)?
    };
    let text = render(store, kind, (from, now), &gathered, lines)?;
    fs::create_dir_all(folder).context("could not make the notes folder")?;
    let written = if replace {
        fs::write(&path, text)
    } else {
        // the person may have made the file while the agent was at work
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut file| file.write_all(text.as_bytes()))
    };
    match written {
        Ok(()) => Ok(Written::Wrote(date)),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Ok(Written::Exists(date)),
        Err(error) => Err(error).context("could not write the note"),
    }
}
