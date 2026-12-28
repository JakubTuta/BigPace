//! The notes as files: where they are, and reading and saving them.

use std::fs::{self};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};

use super::Entry;
use super::Kind;
use crate::settings::NoteSettings;

/// The sandbox folder the agent runs in. It holds nothing: the facts are in the prompt.
pub(super) const FOLDER: &str = "notes";

/// Where the notes are: the folder chosen in Settings, or `dev-notes` in Documents.
pub fn folder(settings: &NoteSettings, documents: &Path) -> PathBuf {
    settings
        .folder
        .clone()
        .unwrap_or_else(|| documents.join("dev-notes"))
}

/// The file of a note. The date is checked, so that no name leads out of the folder.
pub(super) fn file(folder: &Path, kind: Kind, date: &str) -> Result<PathBuf> {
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
