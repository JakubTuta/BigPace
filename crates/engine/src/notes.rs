//! Notes for the daily, weekly and monthly meeting. Code gathers the facts and says what each
//! one is; a small agent only words them. A note is a Markdown file the person can change.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agent::{AgentEnd, AgentRequest, AgentRunner};
use crate::billing::{self, Pay, Ran};
use crate::github::{Pull, plain};
use crate::models::Role;
use crate::projects::git;
use crate::prompts;
use crate::sandbox::Sandbox;
use crate::settings::{NoteSettings, When};
use crate::state::{Need, State};
use crate::store::Store;
use crate::task::{Project, Task};

/// The sandbox folder the agent runs in. It holds nothing: the facts are in the prompt.
const FOLDER: &str = "notes";
/// Of one project, the newest ones told of.
const MOST_COMMITS: usize = 100;
/// Project and number names after a line, at most.
const MOST_NAMED: usize = 6;
const LONGEST_LINE: usize = 300;
/// How often an automatic note is tried, and how long in between, in seconds.
const TRIES: u32 = 3;
const RETRY: u64 = 10 * 60;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Daily,
    Weekly,
    Monthly,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Daily, Kind::Weekly, Kind::Monthly];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Daily => "daily",
            Kind::Weekly => "weekly",
            Kind::Monthly => "monthly",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Kind::Daily => "Daily",
            Kind::Weekly => "Weekly",
            Kind::Monthly => "Monthly",
        }
    }
}

/// What a fact is about. Where one line covers several, the last of them in this order counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Section {
    Done,
    Left,
    Held,
}

impl Section {
    const ALL: [Section; 3] = [Section::Done, Section::Left, Section::Held];

    fn title(self) -> &'static str {
        match self {
            Section::Done => "Done",
            Section::Left => "Left to do",
            Section::Held => "Held up",
        }
    }
}

struct Fact {
    section: Section,
    project: String,
    /// "task 12", "PR #41".
    named: Vec<String>,
    /// A title or a commit's subject: written by anyone.
    what: String,
    /// Where it stands, in the app's words.
    status: String,
    more: Option<String>,
}

#[derive(Default)]
struct Gathered {
    facts: Vec<Fact>,
    /// What couldn't be read, so that nobody takes the note for complete.
    missing: Vec<String>,
}

/// What writing a note needs from outside.
pub struct Outside<'a> {
    pub sandbox: &'a dyn Sandbox,
    pub agent: &'a dyn AgentRunner,
    /// A repository's pull requests: those open, and those merged since a time.
    pub pulls: &'a dyn Fn(&str, &str) -> Result<Vec<Pull>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Written {
    Wrote(String),
    /// There is a note of this kind for that day, and it was left alone.
    Exists(String),
}

/// A note there is a file of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub kind: Kind,
    /// As `YYYY-MM-DD`.
    pub date: String,
}

/// Where the notes are: the folder chosen in Settings, or `dev-notes` in Documents.
pub fn folder(settings: &NoteSettings, documents: &Path) -> PathBuf {
    settings
        .folder
        .clone()
        .unwrap_or_else(|| documents.join("dev-notes"))
}

/// The file of a note. The date is checked, so that no name leads out of the folder.
fn file(folder: &Path, kind: Kind, date: &str) -> Result<PathBuf> {
    ensure!(is_date(date), "that is no date");
    Ok(folder.join(format!("{date}-{}.md", kind.name())))
}

fn is_date(date: &str) -> bool {
    date.len() == 10
        && date.bytes().enumerate().all(|(index, byte)| match index {
            4 | 7 => byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// The notes in the folder, newest first. Other files there are none of the app's business.
pub fn list(folder: &Path) -> Result<Vec<Entry>> {
    let files = match fs::read_dir(folder) {
        Ok(files) => files,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).context("could not read the notes folder"),
    };
    let mut notes = Vec::new();
    for found in files {
        let name = found?.file_name().to_string_lossy().into_owned();
        let parts = name.strip_suffix(".md").and_then(|name| {
            let (date, kind) = (name.get(..10)?, name.get(10..)?.strip_prefix('-')?);
            let kind = Kind::ALL.into_iter().find(|one| one.name() == kind)?;
            is_date(date).then(|| Entry {
                kind,
                date: date.to_string(),
            })
        });
        notes.extend(parts);
    }
    notes.sort_by(|a, b| {
        let order = |kind| Kind::ALL.iter().position(|one| *one == kind);
        b.date
            .cmp(&a.date)
            .then_with(|| order(a.kind).cmp(&order(b.kind)))
    });
    Ok(notes)
}

pub fn read(folder: &Path, kind: Kind, date: &str) -> Result<String> {
    let text = fs::read_to_string(file(folder, kind, date)?).context("could not read the note")?;
    // some editors put a mark in front
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

/// Saves what the person typed, unless the file is no longer what they started from.
pub fn save(folder: &Path, kind: Kind, date: &str, seen: &str, text: &str) -> Result<()> {
    ensure!(
        read(folder, kind, date)? == seen,
        "The file changed while you were editing it. Copy your text, then open the note again."
    );
    fs::write(file(folder, kind, date)?, text).context("could not save the note")
}

/// Where the period of a note starts: it always ends now.
fn start(store: &Store, kind: Kind, now: u64) -> Result<u64> {
    let date = match kind {
        // the previous workday, so that Monday's covers Friday and the weekend
        Kind::Daily => {
            let mut back = 1;
            loop {
                let day = store.day(now, back)?;
                if day.weekday <= 5 {
                    break day.date;
                }
                back += 1;
            }
        }
        Kind::Weekly => store.day(now, 7)?.date,
        Kind::Monthly => store.month_before(&store.day(now, 0)?.date)?,
    };
    store.moment(&date, "00:00")
}

fn cut(text: &str, at: usize) -> String {
    text.chars().take(at).collect()
}

fn first_line(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    Some(cut(line, 300))
}

/// What a task is in a note, if it is in one.
fn task_fact(store: &Store, task: &Task, from: u64) -> Result<Option<Fact>> {
    let since = match task.since {
        0 => store.last_event(task.id)?,
        since => since,
    };
    let review = task.review.as_ref().and_then(|r| first_line(&r.summary));
    let (section, status, more) = match &task.state {
        State::Done | State::Merged if since < from => return Ok(None),
        State::Done => (Section::Done, "finished, its branch kept".into(), review),
        State::Merged => (Section::Done, "merged".into(), review),
        State::Stopped { .. } => return Ok(None),
        State::New => (Section::Left, "not set up yet".into(), None),
        State::SetupReady => (Section::Left, "setup waits for your approval".into(), None),
        State::Ready => (Section::Left, "ready to start".into(), None),
        State::PlanReady => (
            Section::Left,
            "plan waits for your approval".into(),
            task.plan.as_ref().and_then(|p| first_line(&p.summary)),
        ),
        State::PrOpen => (Section::Left, "pull request ready to merge".into(), review),
        State::Checking { .. } => (
            Section::Left,
            "pull request open, checks running".into(),
            review,
        ),
        State::NeedsYou { need, .. } => {
            let why = match need {
                Need::Question { text } => first_line(text),
                Need::TestDisputed { reason, .. }
                | Need::Blocked { reason }
                | Need::StepFailed { reason } => first_line(reason),
                _ => None,
            };
            (Section::Held, format!("needs you: {}", need.label()), why)
        }
        State::Paused { .. } => (Section::Held, "paused by you".into(), None),
        State::Waiting { .. } => (Section::Held, "waiting for the usage limit".into(), None),
        state => (
            Section::Left,
            state.label(task.max_rounds),
            task.results.last().cloned(),
        ),
    };
    Ok(Some(Fact {
        section,
        project: task.project.clone(),
        named: vec![format!("task {}", task.id)],
        what: task.title.clone(),
        status,
        more,
    }))
}

struct Commit {
    author_at: u64,
    subject: String,
}

/// The person's commits since `from`, newest first, without those on the branches of tasks.
fn commits(project: &Project, from: u64) -> Result<Vec<Commit>> {
    let since = format!("--since=@{from}");
    let author = format!("--author={}", project.author_email);
    let log = git(
        &project.repo,
        &[
            "log",
            "--exclude=agent/t-*",
            "--branches",
            "--exclude=*/agent/t-*",
            "--remotes",
            "--no-merges",
            "--fixed-strings",
            "--regexp-ignore-case",
            &author,
            &since,
            "--pretty=format:%ae%x00%at%x00%s",
        ],
    )?;
    Ok(log
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\0');
            let (email, author_at, subject) = (parts.next()?, parts.next()?, parts.next()?);
            // git only asked whether the address is in there somewhere
            email
                .eq_ignore_ascii_case(&project.author_email)
                .then(|| Commit {
                    author_at: author_at.parse().unwrap_or(0),
                    subject: subject.to_string(),
                })
        })
        // a commit rebased lately was still written when it was written
        .filter(|commit| commit.author_at >= from)
        .collect())
}

fn gather(store: &Store, outside: &Outside, from: u64) -> Result<Gathered> {
    let mut gathered = Gathered::default();
    let tasks = store.tasks()?;
    let since = store.utc(from)?;
    for project in store.projects()? {
        let name = &project.name;
        let mut pulls = match &project.github {
            Some(repo) => (outside.pulls)(repo, &since).unwrap_or_else(|_| {
                gathered.missing.push(format!(
                    "pull requests of {name} (GitHub could not be read)"
                ));
                Vec::new()
            }),
            None => Vec::new(),
        };
        let own: Vec<&Task> = tasks.iter().filter(|task| &task.project == name).collect();
        // numbers a commit may carry that are told of elsewhere
        let numbers: HashSet<u64> = pulls
            .iter()
            .map(|pull| pull.number)
            .chain(
                own.iter()
                    .filter_map(|task| task.pr.as_ref().map(|pr| pr.number)),
            )
            .collect();
        for task in &own {
            let mut fact = task_fact(store, task, from)?;
            // a task and its pull request are one piece of work
            if let Some(pr) = &task.pr
                && !matches!(task.state, State::Stopped { .. })
            {
                let pull = pulls
                    .iter()
                    .position(|pull| pull.number == pr.number)
                    .map(|index| pulls.remove(index));
                if let Some(fact) = &mut fact {
                    fact.named.push(format!("PR #{}", pr.number));
                    match pull {
                        Some(pull) if pull.merged => {
                            fact.section = Section::Done;
                            fact.status = "merged".into();
                        }
                        Some(pull) if !pull.held.is_empty() => {
                            fact.section = Section::Held;
                            fact.status = format!("pull request: {}", pull.held.join(", "));
                        }
                        _ => {}
                    }
                }
            }
            gathered.facts.extend(fact);
        }
        for pull in pulls {
            let (section, status) = if pull.merged {
                (Section::Done, "pull request merged".into())
            } else if !pull.held.is_empty() {
                (
                    Section::Held,
                    format!("pull request: {}", pull.held.join(", ")),
                )
            } else if pull.draft {
                (Section::Left, "draft pull request".into())
            } else {
                (Section::Left, "pull request open".into())
            };
            gathered.facts.push(Fact {
                section,
                project: name.clone(),
                named: vec![format!("PR #{}", pull.number)],
                what: pull.title,
                status,
                more: None,
            });
        }
        // what the app committed for a task is told of as the task
        let written: HashSet<String> = own
            .iter()
            .flat_map(|task| {
                let title = plain(&task.title);
                [
                    format!("test: {title}"),
                    format!("{title}: fixes"),
                    format!("{title}: review fixes"),
                    title,
                ]
            })
            .collect();
        let told = |subject: &str| {
            written.contains(subject)
                || numbers
                    .iter()
                    .any(|number| subject.ends_with(&format!("(#{number})")))
        };
        let found = commits(&project, from).unwrap_or_else(|_| {
            gathered.missing.push(format!(
                "commits of {name} (its repository could not be read)"
            ));
            Vec::new()
        });
        let mut found: Vec<Commit> = found
            .into_iter()
            .filter(|commit| !told(&commit.subject))
            .collect();
        if found.len() > MOST_COMMITS {
            found.truncate(MOST_COMMITS);
            gathered.missing.push(format!(
                "older commits of {name} (only the newest {MOST_COMMITS} are told of)"
            ));
        }
        gathered.facts.extend(found.into_iter().map(|commit| Fact {
            section: Section::Done,
            project: name.clone(),
            named: Vec::new(),
            what: commit.subject,
            status: "committed".into(),
            more: None,
        }));
    }
    Ok(gathered)
}

fn id(index: usize) -> String {
    format!("f{}", index + 1)
}

fn prompt(kind: Kind, facts: &[Fact]) -> String {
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
    if let Pay::Wait(until) = billing::pay(store, now)? {
        bail!(
            "the usage limit is reached: try again after {}",
            store.clock(until)?
        );
    }
    let mut request = |billing| -> Result<AgentRequest> {
        Ok(AgentRequest {
            task: FOLDER.into(),
            role: Role::Notes,
            model: Role::Notes.model(Default::default(), false),
            effort: Role::Notes.effort(Default::default()),
            prompt: prompt(kind, facts),
            instructions: prompts::instructions(Role::Notes, None),
            schema: prompts::schema(Role::Notes),
            log: data
                .join("logs")
                .join(FOLDER)
                .join(format!("{date}-{}.jsonl", kind.name())),
            resume: None,
            billing,
        })
    };
    let repo = empty_repository(data)?;
    outside
        .sandbox
        .create(FOLDER, &repo, "refs/heads/main", "notes")?;
    let ran = billing::run(store, outside.agent, 0, now, &mut request, &mut |_| Ok(()));
    // a failure to tidy up must not hide the answer
    let _ = outside.sandbox.remove(FOLDER);
    let report = match ran? {
        Ran::Done { report, .. } => report,
        Ran::Wait { until, why } => bail!(
            "{}: try again after {}",
            why.as_deref().unwrap_or("the usage limit is reached"),
            store.clock(until)?
        ),
    };
    match report.end {
        AgentEnd::Ok(value) => {
            let answer: Answer =
                serde_json::from_value(value).context("the note's answer has the wrong shape")?;
            Ok(answer.lines)
        }
        AgentEnd::UsageLimit { .. } => bail!("the usage limit is reached"),
        AgentEnd::Blocked(reason) | AgentEnd::Failed(reason) | AgentEnd::Unpaid(reason) => {
            bail!("{reason}")
        }
    }
}

/// Text from outside, as one line that links nowhere and holds no HTML.
fn clean(text: &str) -> String {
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
fn named(facts: &[&Fact]) -> String {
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

/// The last moment at or before `now` that a note of this kind was due.
fn latest(store: &Store, kind: Kind, when: &When, now: u64) -> Result<Option<u64>> {
    // far enough back for a month's
    for back in 0..=40 {
        let day = store.day(now, back)?;
        let fits = match kind {
            Kind::Daily => day.weekday <= 5,
            Kind::Weekly => day.weekday == when.day,
            Kind::Monthly => day.day == when.day,
        };
        if fits {
            let moment = store.moment(&day.date, &when.time)?;
            if moment <= now {
                return Ok(Some(moment));
            }
        }
    }
    Ok(None)
}

/// The automatic notes that are to be written now, each with the moment it was due. A daily one
/// that was missed is only caught up on its own day; the others until the next is due.
pub fn due(store: &Store, settings: &NoteSettings, now: u64) -> Result<Vec<(Kind, u64)>> {
    let mut due = Vec::new();
    if !settings.automatic {
        return Ok(due);
    }
    for kind in Kind::ALL {
        let when = settings.when(kind);
        if !when.on {
            continue;
        }
        let Some(moment) = latest(store, kind, when, now)? else {
            continue;
        };
        let stale = kind == Kind::Daily && store.day(moment, 0)?.date != store.day(now, 0)?.date;
        if moment > store.note_mark(kind.name())? && !stale {
            due.push((kind, moment));
        }
    }
    Ok(due)
}

/// Called when the settings are saved: a time that has passed by then is not caught up.
pub fn rescheduled(
    store: &Store,
    before: &NoteSettings,
    after: &NoteSettings,
    now: u64,
) -> Result<()> {
    for kind in Kind::ALL {
        let active = |settings: &NoteSettings| settings.automatic && settings.when(kind).on;
        if active(after) && (!active(before) || before.when(kind) != after.when(kind)) {
            store.set_note_mark(kind.name(), now)?;
        }
    }
    Ok(())
}

/// What the person is told about an automatic note.
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    Ready(Kind),
    Failed(Kind, String),
}

/// Writing notes at their times, and trying again where that fails.
#[derive(Default)]
pub struct Automatic {
    /// Tries so far, and when the next one is.
    failed: HashMap<(Kind, u64), (u32, u64)>,
}

impl Automatic {
    pub fn tick(
        &mut self,
        store: &Store,
        settings: &NoteSettings,
        now: u64,
        write: &mut dyn FnMut(Kind) -> Result<Written>,
    ) -> Result<Vec<Told>> {
        let mut told = Vec::new();
        for (kind, moment) in due(store, settings, now)? {
            // waiting out the limit is no failure
            if matches!(billing::pay(store, now)?, Pay::Wait(_)) {
                break;
            }
            let key = (kind, moment);
            if self.failed.get(&key).is_some_and(|&(_, next)| next > now) {
                continue;
            }
            match write(kind) {
                Ok(written) => {
                    store.set_note_mark(kind.name(), moment)?;
                    self.failed.remove(&key);
                    if matches!(written, Written::Wrote(_)) {
                        told.push(Told::Ready(kind));
                    }
                }
                Err(_) if matches!(billing::pay(store, now)?, Pay::Wait(_)) => break,
                Err(error) => {
                    let (tries, next) = self.failed.entry(key).or_default();
                    *tries += 1;
                    *next = now + RETRY;
                    if *tries >= TRIES {
                        store.set_note_mark(kind.name(), moment)?;
                        self.failed.remove(&key);
                        told.push(Told::Failed(kind, format!("{error:#}")));
                    }
                }
            }
        }
        Ok(told)
    }
}

#[cfg(test)]
mod tests;
