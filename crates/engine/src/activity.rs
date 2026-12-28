//! What a running agent is doing, in a few words each, read from the end of its log.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::Value;

/// How much of a log is read, from its end.
const TAIL: u64 = 64 * 1024;

/// What the agent writing this log has done, the latest last. `folder` is its sandbox folder,
/// and is left out of the paths.
pub fn lines(log: &Path, folder: &str) -> Vec<String> {
    let mut done = Vec::new();
    // a line cut in half, at either end, doesn't parse and is left out
    for line in String::from_utf8_lossy(&tail(log).unwrap_or_default()).lines() {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if event["type"] != "assistant" {
            continue;
        }
        let content = event["message"]["content"].as_array();
        done.extend(
            content
                .into_iter()
                .flatten()
                .filter_map(|part| used(part, folder)),
        );
    }
    done
}

fn tail(log: &Path) -> io::Result<Vec<u8>> {
    let mut file = File::open(log)?;
    let length = file.metadata()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL)))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// One use of a tool.
fn used(part: &Value, folder: &str) -> Option<String> {
    if part["type"] != "tool_use" {
        return None;
    }
    let input = &part["input"];
    let text = |name: &str| input[name].as_str();
    // paths inside the agent's folder read better without it
    let file = || {
        let path = text("file_path")?;
        let inside = path
            .split_once(&format!("/{folder}/"))
            .map(|(_, rest)| rest);
        Some(inside.unwrap_or(path).to_string())
    };
    let what = match part["name"].as_str()? {
        "Read" => format!("Reading {}", file()?),
        "Edit" | "Write" => format!("Editing {}", file()?),
        "Grep" => format!("Searching for {}", text("pattern")?),
        "Glob" => format!("Looking for {}", text("pattern")?),
        "Bash" => format!("Running {}", text("command")?.lines().next()?),
        "WebSearch" => format!("Searching the web for {}", text("query")?),
        "StructuredOutput" => "Writing the answer".into(),
        served => {
            let (server, tool) = served.strip_prefix("mcp__")?.split_once("__")?;
            format!("Using {server}: {tool}")
        }
    };
    Some(match what.char_indices().nth(90) {
        Some((end, _)) => format!("{}…", &what[..end]),
        None => what,
    })
}
