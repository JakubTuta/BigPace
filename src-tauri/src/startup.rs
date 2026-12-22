//! "Start at login": an entry in the person's own part of the registry, which is the only
//! place it is kept, so that turning it off in Windows shows here too.

use std::process::Command;

use anyhow::{Context, Result, ensure};
use bigpace_engine::process;

/// Started with this, the app waits in the tray.
pub const HIDDEN: &str = "--tray";

const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Big Pace";

fn reg(action: &str) -> Command {
    let mut command = process::command("reg");
    command.args([action, KEY, "/v", NAME]);
    command
}

pub fn enabled() -> bool {
    reg("query")
        .output()
        .is_ok_and(|done| done.status.success())
}

pub fn set(on: bool) -> Result<()> {
    let mut command = if on {
        let app = std::env::current_exe()?;
        let app = app.to_str().context("the app's path is not text")?;
        let mut command = reg("add");
        command.args(["/t", "REG_SZ", "/d", &format!("\"{app}\" {HIDDEN}")]);
        command
    } else if enabled() {
        reg("delete")
    } else {
        return Ok(());
    };
    let done = command.arg("/f").output()?;
    ensure!(done.status.success(), "could not change the login entry");
    Ok(())
}
