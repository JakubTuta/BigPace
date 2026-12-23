//! What the Settings page and first-run setup ask for.

use std::path::PathBuf;

use anyhow::{Context, Result};
use bigpace_engine::billing::Billing;
use bigpace_engine::claude::{self, ClaudeCli};
use bigpace_engine::models::{self, ModelRow};
use bigpace_engine::notes;
use bigpace_engine::settings::Settings;
use bigpace_engine::store::Spend;
use bigpace_engine::system::{self, Tool};
use bigpace_engine::worker::now;
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_global_shortcut::GlobalShortcutExt;

use crate::{notes_page, open_store, said, startup};

pub const QUICK_ADD: &str = "ctrl+shift+d";

#[derive(Serialize)]
pub struct Page {
    settings: Settings,
    models: Vec<ModelRow>,
    start_at_login: bool,
    /// Where notes go when no folder is chosen.
    documents_notes: PathBuf,
    /// What API credits were spent on lately.
    spent: Spend,
}

#[tauri::command(async)]
pub fn read_settings(app: AppHandle) -> Result<Page, String> {
    said((|| {
        let documents = notes_page::documents(&app)?;
        let store = open_store()?;
        Ok(Page {
            settings: store.settings()?,
            spent: store.spent(now())?,
            models: models::table(),
            start_at_login: startup::enabled(),
            documents_notes: notes::folder(&Default::default(), &documents),
        })
    })())
}

/// Claims or gives back the shortcut that works from any program.
pub fn quick_add(app: &AppHandle, on: bool) -> Result<()> {
    let shortcuts = app.global_shortcut();
    if on == shortcuts.is_registered(QUICK_ADD) {
        return Ok(());
    }
    if on {
        shortcuts
            .register(QUICK_ADD)
            .context("Ctrl+Shift+D is taken by another program")
    } else {
        shortcuts
            .unregister(QUICK_ADD)
            .context("could not give back Ctrl+Shift+D")
    }
}

/// Returns the settings as they were saved.
#[tauri::command(async)]
pub fn save_settings(app: AppHandle, settings: Settings) -> Result<Settings, String> {
    said((|| {
        let settings = settings.cleaned()?;
        // a shortcut that can't be had is not saved as if it were
        quick_add(&app, settings.quick_add)?;
        let store = open_store()?;
        notes::rescheduled(&store, &store.settings()?.notes, &settings.notes, now())?;
        store.save_settings(&settings)?;
        // whatever was wrong with the credits, the person has looked since
        store.set_credits_refused_until(0)?;
        Ok(settings)
    })())
}

#[tauri::command(async)]
pub fn setup_needed() -> Result<bool, String> {
    said(open_store().and_then(|store| store.setup_needed()))
}

#[tauri::command(async)]
pub fn finish_setup() -> Result<(), String> {
    said(open_store().and_then(|store| store.finish_setup()))
}

#[tauri::command(async)]
pub fn set_start_at_login(on: bool) -> Result<bool, String> {
    said(startup::set(on).map(|()| startup::enabled()))
}

/// Whether Claude in the sandbox is signed in with a claude.ai plan.
#[tauri::command(async)]
pub fn check_sign_in() -> Result<(), String> {
    said(ClaudeCli::check_login(Billing::Plan))
}

#[tauri::command(async)]
pub fn api_key_saved() -> Result<bool, String> {
    said(claude::api_key_saved())
}

/// Keeps the key in the sandbox. `false` if Anthropic could not be reached to check it.
#[tauri::command(async)]
pub fn save_api_key(key: String) -> Result<bool, String> {
    said((|| {
        let checked = claude::save_api_key(&key)?;
        open_store()?.set_credits_refused_until(0)?;
        Ok(checked)
    })())
}

/// Forgets the key, and so goes back to the plan alone. Returns the settings as they then are.
#[tauri::command(async)]
pub fn remove_api_key() -> Result<Settings, String> {
    said((|| {
        claude::remove_api_key()?;
        let store = open_store()?;
        let settings = Settings {
            billing: Billing::Plan,
            switch_at_limit: false,
            ..store.settings()?
        };
        store.save_settings(&settings)?;
        Ok(settings)
    })())
}

#[derive(Serialize)]
pub struct Checked {
    at: String,
    tools: Vec<Tool>,
}

#[tauri::command(async)]
pub fn system_check() -> Result<Checked, String> {
    said((|| {
        let store = open_store()?;
        let tools = system::check(store.settings()?.billing);
        Ok(Checked {
            at: store.clock(now())?,
            tools,
        })
    })())
}
