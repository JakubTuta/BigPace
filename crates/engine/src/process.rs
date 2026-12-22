//! Running a child process with a time limit, reading its output as it arrives.

use std::io::{BufRead, BufReader, Read, Write};
use std::ops::ControlFlow;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};

pub struct Finished {
    pub code: Option<i32>,
    pub stderr: String,
    pub timed_out: bool,
}

impl Finished {
    pub fn ok(&self) -> bool {
        self.code == Some(0) && !self.timed_out
    }
}

/// Runs `command`, feeding it `stdin` and passing each line of stdout (newline included) to
/// `on_line`. Returning `Break` kills the process.
pub fn run(
    mut command: Command,
    stdin: &[u8],
    limit: Duration,
    mut on_line: impl FnMut(&[u8]) -> ControlFlow<()>,
) -> Result<Finished> {
    let program = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("could not start {program}"))?;

    let pid = child.id();
    let mut input = child.stdin.take().context("no stdin")?;
    let mut errors = child.stderr.take().context("no stderr")?;
    let mut output = BufReader::new(child.stdout.take().context("no stdout")?);

    thread::scope(|scope| {
        // Separate threads, so a full pipe in one direction can't block the others.
        scope.spawn(move || {
            // A process that exits without reading its input is not an error here.
            let _ = input.write_all(stdin);
        });
        let stderr = scope.spawn(move || {
            let mut bytes = Vec::new();
            let _ = errors.read_to_end(&mut bytes);
            bytes
        });
        let (done, finished) = mpsc::channel::<()>();
        let watchdog = scope.spawn(move || {
            let expired = finished.recv_timeout(limit) == Err(RecvTimeoutError::Timeout);
            if expired {
                kill_tree(pid);
            }
            expired
        });

        let mut line = Vec::new();
        loop {
            line.clear();
            if output.read_until(b'\n', &mut line)? == 0 {
                break;
            }
            if on_line(&line).is_break() {
                kill_tree(pid);
                break;
            }
        }
        let status = child.wait()?;
        drop(done);

        // wsl.exe writes its own messages in UTF-16
        let mut stderr = stderr.join().unwrap_or_default();
        stderr.retain(|&byte| byte != 0);
        Ok(Finished {
            code: status.code(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
            timed_out: watchdog.join().unwrap_or(false),
        })
    })
}

/// Runs `command` and returns everything it printed to stdout.
pub fn capture(command: Command, stdin: &[u8], limit: Duration) -> Result<(Finished, Vec<u8>)> {
    let mut stdout = Vec::new();
    let finished = run(command, stdin, limit, |line| {
        stdout.extend_from_slice(line);
        ControlFlow::Continue(())
    })?;
    Ok((finished, stdout))
}

/// Ends the process and everything it started. Tested with `wsl.exe`: the Linux side ends too.
fn kill_tree(pid: u32) {
    let pid = pid.to_string();
    let mut command = if cfg!(windows) {
        let mut command = Command::new("taskkill");
        command.args(["/T", "/F", "/PID", &pid]);
        command
    } else {
        let mut command = Command::new("kill");
        command.args(["-9", &pid]);
        command
    };
    let _ = command.stdout(Stdio::null()).stderr(Stdio::null()).status();
}
