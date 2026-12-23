//! Windows notifications under the app's own name.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use bigpace_engine::process;
use tauri::AppHandle;
use tauri_winrt_notification::Toast;

use crate::show as show_window;

/// The same as the identifier in tauri.conf.json.
const APP_ID: &str = "app.bigpace.desktop";
const ICON: &[u8] = include_bytes!("../icons/128x128.png");

/// Tells Windows the name and picture to put on the app's notifications. An app that isn't
/// installed has to do this itself, under the person's own part of the registry; without it they
/// are shown as coming from PowerShell, or not at all.
pub fn register(data: &Path) -> Result<()> {
    std::fs::create_dir_all(data)?;
    let icon = data.join("icon.png");
    std::fs::write(&icon, ICON)?;
    let key = format!(r"HKCU\Software\Classes\AppUserModelId\{APP_ID}");
    let icon = icon
        .to_str()
        .context("the data folder's path is not text")?;
    for (name, value) in [("DisplayName", "Big Pace"), ("IconUri", icon)] {
        let done = process::command("reg")
            .args(["add", &key, "/v", name, "/d", value, "/f"])
            .output()?;
        ensure!(
            done.status.success(),
            "could not register for notifications"
        );
    }
    Ok(())
}

/// Shows a notification; a click on it opens the window. Failing to is no reason to stop
/// anything, and everything it says is in the window too.
pub fn show(app: &AppHandle, title: &str, body: &str) {
    let app = app.clone();
    let shown = Toast::new(APP_ID)
        .title(title)
        .text1(body)
        .on_activated(move |_| {
            show_window(&app);
            Ok(())
        })
        .show();
    if let Err(error) = shown {
        crate::log_error(&format!("notification: {error}"));
    }
}
