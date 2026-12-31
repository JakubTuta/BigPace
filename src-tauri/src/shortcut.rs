//! The desktop shortcut first-run setup offers. Windows writes `.lnk` files through COM, which
//! PowerShell reaches without another library. Paths go in as variables, never in the script.

use std::path::Path;

use anyhow::{Result, ensure};
use bigpace_engine::process;

const NAME: &str = "Big Pace.lnk";

/// Off removes only a shortcut that leads to this app.
const SCRIPT: &str = "
$ErrorActionPreference = 'Stop'
$link = (New-Object -ComObject WScript.Shell).CreateShortcut($env:BIGPACE_LINK)
if ($env:BIGPACE_ON -eq '1') {
    $link.TargetPath = $env:BIGPACE_APP
    $link.WorkingDirectory = Split-Path $env:BIGPACE_APP
    $link.Save()
} elseif ($link.TargetPath -eq $env:BIGPACE_APP) {
    Remove-Item -LiteralPath $env:BIGPACE_LINK
}
";

pub fn set(desktop: &Path, app: &Path, on: bool) -> Result<()> {
    let done = process::command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .env("BIGPACE_LINK", desktop.join(NAME))
        .env("BIGPACE_APP", app)
        .env("BIGPACE_ON", if on { "1" } else { "0" })
        .output()?;
    ensure!(
        done.status.success(),
        "could not change the desktop shortcut: {}",
        String::from_utf8_lossy(&done.stderr).trim()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shortcut_is_made_and_only_ours_is_removed() {
        let desktop = tempfile::tempdir().unwrap();
        let link = desktop.path().join(NAME);
        let ours = Path::new(r"C:\Windows\notepad.exe");
        let other = Path::new(r"C:\Windows\explorer.exe");

        set(desktop.path(), ours, false).unwrap();
        assert!(!link.exists());
        set(desktop.path(), ours, true).unwrap();
        assert!(link.exists());
        set(desktop.path(), other, false).unwrap();
        assert!(link.exists());
        set(desktop.path(), ours, false).unwrap();
        assert!(!link.exists());
    }
}
