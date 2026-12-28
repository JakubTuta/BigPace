//! Using a project's app on screen: how it is started, and the pictures agents take of it.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, ensure};
use base64::Engine as _;
use serde::Serialize;
use url::Url;

use crate::projects;
use crate::sandbox::Sandbox;
use crate::task::{Project, Review, Screen};

/// The most one picture may take.
pub const LARGEST_PICTURE: usize = 5_000_000;
/// The most kept for one "Done when" item, and for a task.
const MOST_PER_ITEM: usize = 4;
const MOST: usize = 20;
const LONGEST_COMMAND: usize = 500;
/// The sandbox folder the app is tried in; apart from the ones commands and the scout use.
const TRIAL: &str = "try-screen";

/// What was typed for a project, checked. None where both are left empty.
pub fn cleaned(start: &str, address: &str) -> Result<Option<Screen>> {
    let (start, address) = (start.trim(), address.trim());
    if start.is_empty() && address.is_empty() {
        return Ok(None);
    }
    ensure!(
        !start.is_empty() && !address.is_empty(),
        "Fill in both the command and the address, or neither."
    );
    ensure!(
        !start.contains(['\n', '\r']) && start.chars().count() <= LONGEST_COMMAND,
        "The command is one line of up to {LONGEST_COMMAND} characters."
    );
    let url = Url::parse(address).context("The address is like http://localhost:3000")?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")),
        "The address is on this machine, like http://localhost:3000. The sandbox reaches \
         nothing else."
    );
    Ok(Some(Screen {
        start: start.into(),
        address: address.into(),
    }))
}

/// `text` as one word of a shell command.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The command that starts the app and opens it in the browser.
pub fn command(screen: &Screen) -> String {
    format!(
        "browse {} --serve {}",
        quoted(&screen.address),
        quoted(&screen.start)
    )
}

/// A picture's name as it is kept, if what an agent wrote is one.
fn plain(name: &str) -> Option<&str> {
    let name = name.trim();
    let name = name.rsplit('/').next().unwrap_or(name);
    let name = name.strip_suffix(".png").unwrap_or(name);
    let fine = name.len() <= 80
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    fine.then_some(name)
}

/// A picture is agent output: it has to be what it says, and not too big.
fn is_picture(bytes: &[u8]) -> bool {
    bytes.len() <= LARGEST_PICTURE && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

fn folder(data: &Path, task: &str) -> PathBuf {
    data.join("pictures").join(task)
}

/// Takes the pictures a review names out of the task. A name stays in the review only if its
/// picture was kept.
pub fn keep(sandbox: &dyn Sandbox, data: &Path, task: &str, review: &mut Review) -> Result<()> {
    let folder = folder(data, task);
    // an earlier round's pictures show the change as it was
    let _ = fs::remove_dir_all(&folder);
    let mut kept: Vec<String> = Vec::new();
    for verdict in &mut review.done_when {
        let mut shown: Vec<String> = Vec::new();
        for name in &verdict.pictures {
            let Some(name) = plain(name) else {
                continue;
            };
            if shown.len() == MOST_PER_ITEM || shown.iter().any(|one| one == name) {
                continue;
            }
            if !kept.iter().any(|one| one == name) {
                if kept.len() == MOST {
                    continue;
                }
                let Some(bytes) = sandbox.picture(task, name)? else {
                    continue;
                };
                if !is_picture(&bytes) {
                    continue;
                }
                fs::create_dir_all(&folder)?;
                fs::write(folder.join(format!("{name}.png")), bytes)?;
                kept.push(name.into());
            }
            shown.push(name.into());
        }
        verdict.pictures = shown;
    }
    Ok(())
}

/// Removes what was kept of a task's pictures.
pub fn forget(data: &Path, task: &str) {
    let _ = fs::remove_dir_all(folder(data, task));
}

fn data_url(bytes: &[u8]) -> String {
    let text = base64::engine::general_purpose::STANDARD.encode(bytes);
    format!("data:image/png;base64,{text}")
}

/// A kept picture, as a page can show it.
pub fn read(data: &Path, task: &str, name: &str) -> Result<String> {
    let name = plain(name).context("that is no picture's name")?;
    let file = folder(data, task).join(format!("{name}.png"));
    let bytes = fs::read(file).context("that picture is gone")?;
    ensure!(is_picture(&bytes), "that is no picture");
    Ok(data_url(&bytes))
}

/// How trying a project's app went.
#[derive(Debug, Serialize)]
pub struct TriedScreen {
    pub passed: bool,
    /// The end of what was printed, for when it failed.
    pub output: String,
    pub seconds: u64,
    #[serde(serialize_with = "as_data_url")]
    pub picture: Option<Vec<u8>>,
}

fn as_data_url<S: serde::Serializer>(picture: &Option<Vec<u8>>, to: S) -> Result<S::Ok, S::Error> {
    picture.as_deref().map(data_url).serialize(to)
}

/// Starts the app on a fresh copy of the base branch, as a task would, and takes a picture.
pub fn try_out(sandbox: &dyn Sandbox, project: &Project, screen: &Screen) -> Result<TriedScreen> {
    let began = Instant::now();
    projects::in_trial(sandbox, project, TRIAL, || {
        let setup = project.checks.setup.as_deref();
        let ran = projects::run_trial(sandbox, TRIAL, setup, Some(&command(screen)))?;
        // `browse` takes this one when it is given no script
        let picture = match ran.passed {
            true => sandbox
                .picture(TRIAL, "page")?
                .filter(|bytes| is_picture(bytes)),
            false => None,
        };
        Ok(TriedScreen {
            passed: picture.is_some(),
            output: ran.output,
            seconds: began.elapsed().as_secs(),
            picture,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_command_with_an_address_on_this_machine_is_taken() {
        assert_eq!(cleaned("  ", "").unwrap(), None);
        let screen = cleaned(" npm start ", "http://localhost:3000/shop")
            .unwrap()
            .unwrap();
        assert_eq!(screen.start, "npm start");
        for (start, address) in [
            ("npm start", ""),
            ("", "http://localhost:3000"),
            ("npm start", "http://example.com"),
            ("npm start", "file:///etc/passwd"),
            ("npm start", "http://localhost.example.com"),
            ("npm start\nrm -rf /", "http://localhost:3000"),
        ] {
            assert!(cleaned(start, address).is_err(), "{start} {address}");
        }
    }

    #[test]
    fn the_command_keeps_the_person_s_quotes() {
        let screen = Screen {
            start: "PORT=1 npm run 'a b'".into(),
            address: "http://localhost:1".into(),
        };
        assert_eq!(
            command(&screen),
            r"browse 'http://localhost:1' --serve 'PORT=1 npm run '\''a b'\'''"
        );
    }

    #[test]
    fn a_picture_s_name_can_t_lead_anywhere() {
        assert_eq!(plain("done-1-menu.png"), Some("done-1-menu"));
        assert_eq!(plain(".bigpace-screenshots/after"), Some("after"));
        for name in ["", "..", ".hidden", "a b", "x;y", &"a".repeat(81)] {
            assert_eq!(plain(name), None, "{name}");
        }
    }
}
