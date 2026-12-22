//! Running a child process with a time limit, reading its output as it arrives.

use std::io::{BufRead, BufReader, Read, Write};
use std::ops::ControlFlow;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

/// How often a running process is checked for its time limit and for being cancelled.
const POLL: Duration = Duration::from_millis(200);

/// A command that opens no console window of its own. Without this the desktop app, which has no
/// console, would flash one for every `wsl`, `git` and `gh` it runs.
pub fn command(program: &str) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::Console::GetConsoleWindow;
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

        // SAFETY: takes no arguments and only reads the process's own console.
        // With a console, leave things as they are, so Ctrl+C still reaches the child.
        if unsafe { GetConsoleWindow() }.is_null() {
            command.creation_flags(CREATE_NO_WINDOW);
        }
    }
    command
}

/// Set from another thread to end the processes of a task that is being stopped or paused.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn set(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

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
/// `on_line`. Returning `Break` kills the process, as does `cancel`.
pub fn run(
    mut command: Command,
    stdin: &[u8],
    limit: Duration,
    cancel: &Cancel,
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
            let started = Instant::now();
            while finished.recv_timeout(POLL) == Err(RecvTimeoutError::Timeout) {
                let expired = started.elapsed() >= limit;
                if expired || cancel.is_set() {
                    kill_tree(pid);
                    return expired;
                }
            }
            false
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
pub fn capture(
    command: Command,
    stdin: &[u8],
    limit: Duration,
    cancel: &Cancel,
) -> Result<(Finished, Vec<u8>)> {
    let mut stdout = Vec::new();
    let finished = run(command, stdin, limit, cancel, |line| {
        stdout.extend_from_slice(line);
        ControlFlow::Continue(())
    })?;
    Ok((finished, stdout))
}

/// Makes Windows end every child process when this one ends, however it ends. Without this, a
/// crashed or closed app would leave agents running in the sandbox.
#[cfg(windows)]
pub fn end_children_with_this_process() -> Result<()> {
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    // SAFETY: plain Win32 calls. The pointers passed are null or point at `limits`, which lives
    // through the call. The job handle is deliberately never closed: Windows closes it when this
    // process ends, and that is what ends the children.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        anyhow::ensure!(!job.is_null(), "could not create a job object");
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let set = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        );
        anyhow::ensure!(set != 0, "could not set up the job object");
        let joined = AssignProcessToJobObject(job, GetCurrentProcess());
        anyhow::ensure!(joined != 0, "could not join the job object");
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn end_children_with_this_process() -> Result<()> {
    Ok(())
}

/// Ends the process and everything it started. Ending `wsl.exe` only hangs up the Linux process
/// (SIGHUP). Tested with a real agent: Claude exits within about two seconds, and the commands it
/// was running end with it. Stop, pause and the time limit all rely on this.
fn kill_tree(pid: u32) {
    let pid = pid.to_string();
    let mut command = if cfg!(windows) {
        let mut command = self::command("taskkill");
        command.args(["/T", "/F", "/PID", &pid]);
        command
    } else {
        let mut command = self::command("kill");
        command.args(["-9", &pid]);
        command
    };
    let _ = command.stdout(Stdio::null()).stderr(Stdio::null()).status();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slow() -> Command {
        if cfg!(windows) {
            let mut command = Command::new("ping");
            command.args(["-n", "30", "127.0.0.1"]);
            command
        } else {
            let mut command = Command::new("sleep");
            command.arg("30");
            command
        }
    }

    #[test]
    fn a_cancelled_or_overdue_process_is_ended() {
        let started = Instant::now();
        let cancel = Cancel::default();
        let other = cancel.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            other.set();
        });
        let (finished, _) = capture(slow(), b"", Duration::from_secs(60), &cancel).unwrap();
        assert!(!finished.ok() && !finished.timed_out);

        let short = Duration::from_millis(300);
        let (finished, _) = capture(slow(), b"", short, &Cancel::default()).unwrap();
        assert!(finished.timed_out);
        assert!(started.elapsed() < Duration::from_secs(20));
    }
}
