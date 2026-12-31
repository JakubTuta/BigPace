//! What the Settings page and first-run setup ask for.

use std::path::PathBuf;

use anyhow::Result;
use bigpace_engine::billing::Billing;
use bigpace_engine::claude::{self, ClaudeCli};
use bigpace_engine::mcp::{self, RemoteTool};
use bigpace_engine::models::{self, ModelRow};
use bigpace_engine::notes;
use bigpace_engine::rules::{self, Imported, Rule};
use bigpace_engine::settings::{self, McpServer, Settings};
use bigpace_engine::store::Spend;
use bigpace_engine::system::{self, Tool};
use bigpace_engine::worker::now;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{attempt, notes_page, open_store, said, shortcut, startup};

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
    attempt(|| {
        let documents = notes_page::documents(&app)?;
        let store = open_store()?;
        Ok(Page {
            settings: store.settings()?,
            spent: store.spent(now())?,
            models: models::table(),
            start_at_login: startup::enabled(),
            documents_notes: notes::folder(&Default::default(), &documents),
        })
    })
}

#[tauri::command(async)]
pub fn read_rules() -> Result<rules::Page, String> {
    said(open_store().and_then(|store| rules::page(&store)))
}

/// Returns the page as it then is, as removing one does.
#[tauri::command(async)]
pub fn save_rule(rule: Rule) -> Result<rules::Page, String> {
    attempt(|| {
        let store = open_store()?;
        rules::save(&store, rule)?;
        rules::page(&store)
    })
}

#[tauri::command(async)]
pub fn remove_rule(id: u64) -> Result<rules::Page, String> {
    attempt(|| {
        let store = open_store()?;
        store.delete_rule(id)?;
        rules::page(&store)
    })
}

/// A skill from a folder or a link, to be read before it is saved.
#[tauri::command(async)]
pub fn read_skill(from: String) -> Result<Imported, String> {
    said(rules::read_skill(&from))
}

/// What a connected server offers, for its tools to be ticked.
#[tauri::command(async)]
pub fn server_tools(server: McpServer) -> Result<Vec<RemoteTool>, String> {
    said(settings::server(&server).and_then(|server| mcp::offered(&mcp::Https, &server)))
}

/// Returns the settings as they were saved.
#[tauri::command(async)]
pub fn save_settings(settings: Settings) -> Result<Settings, String> {
    attempt(|| {
        let settings = settings.cleaned()?;
        let store = open_store()?;
        notes::rescheduled(&store, &store.settings()?.notes, &settings.notes, now())?;
        store.save_settings(&settings)?;
        // whatever was wrong with the credits, the person has looked since
        store.set_credits_refused_until(0)?;
        Ok(settings)
    })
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

#[tauri::command(async)]
pub fn set_desktop_shortcut(app: AppHandle, on: bool) -> Result<(), String> {
    attempt(|| shortcut::set(&app.path().desktop_dir()?, &std::env::current_exe()?, on))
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
    attempt(|| {
        let checked = claude::save_api_key(&key)?;
        open_store()?.set_credits_refused_until(0)?;
        Ok(checked)
    })
}

/// Forgets the key, and so goes back to the plan alone. Returns the settings as they then are.
#[tauri::command(async)]
pub fn remove_api_key() -> Result<Settings, String> {
    attempt(|| {
        claude::remove_api_key()?;
        let store = open_store()?;
        let settings = Settings {
            billing: Billing::Plan,
            switch_at_limit: false,
            ..store.settings()?
        };
        store.save_settings(&settings)?;
        Ok(settings)
    })
}

#[derive(Serialize)]
pub struct Checked {
    at: String,
    tools: Vec<Tool>,
}

#[tauri::command(async)]
pub fn system_check() -> Result<Checked, String> {
    attempt(|| {
        let store = open_store()?;
        let tools = system::check(store.settings()?.billing);
        Ok(Checked {
            at: store.clock(now())?,
            tools,
        })
    })
}
