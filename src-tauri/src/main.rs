//! The Big Pace desktop app: screens over the engine. Everything it decides is decided there.

// no console window behind the app
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chat_page;
mod issues;
mod new_project_page;
mod notes_page;
mod notify;
mod project_page;
mod reviews_page;
mod settings_page;
mod shortcut;
mod startup;
mod today_page;
mod tray;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, ensure};
use bigpace_engine::actions;
use bigpace_engine::billing::Billing;
use bigpace_engine::chat;
use bigpace_engine::claude;
use bigpace_engine::commands;
use bigpace_engine::detail::{self, Detail, Kind};
use bigpace_engine::github::Gh;
use bigpace_engine::handoff::{self, Handoff};
use bigpace_engine::lookover;
use bigpace_engine::marks::TabId;
use bigpace_engine::newproject;
use bigpace_engine::newtask::{self, Confirm, Form, NewTask, Options, SetupForm};
use bigpace_engine::notices;
use bigpace_engine::overview::{self, Overview};
use bigpace_engine::process;
use bigpace_engine::runtime;
use bigpace_engine::screen;
use bigpace_engine::store::{self, Store};
use bigpace_engine::worker::now;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WindowEvent};
use tauri_plugin_dialog::DialogExt;

/// How long before looking again whether the app should be the one working on tasks.
const WORKER_RETRY: Duration = Duration::from_secs(5);

fn open_store() -> Result<Store> {
    Store::open(&store::database(&store::data_folder()?))
}

fn logs_folder() -> Result<PathBuf> {
    Ok(store::logs(&store::data_folder()?))
}

/// What a command answers with: the screens show an error as its text.
fn said<T>(result: Result<T>) -> Result<T, String> {
    result.map_err(|error| format!("{error:#}"))
}

/// The same for a command of more than one step.
fn attempt<T>(work: impl FnOnce() -> Result<T>) -> Result<T, String> {
    said(work())
}

/// The one of a kind of job that may run at a time, or `busy` if it is running.
fn only_one<'a>(running: &'a Mutex<()>, busy: &str) -> Result<MutexGuard<'a, ()>> {
    match running.try_lock() {
        Ok(turn) => Ok(turn),
        Err(TryLockError::Poisoned(broken)) => Ok(broken.into_inner()),
        Err(TryLockError::WouldBlock) => Err(anyhow!("{busy}")),
    }
}

/// Asks for a folder. Nothing if the person changed their mind.
fn pick_folder(app: &AppHandle, window: &WebviewWindow, title: &str) -> Result<Option<PathBuf>> {
    let chosen = app
        .dialog()
        .file()
        .set_parent(window)
        .set_title(title)
        .blocking_pick_folder();
    Ok(chosen.map(|folder| folder.into_path()).transpose()?)
}

fn read_overview() -> Result<Overview> {
    overview::overview(&open_store()?, now())
}

/// Brings the window back, wherever it is.
fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// The window, with New task open in it.
fn new_task(app: &AppHandle) {
    show(app);
    let _ = app.emit("new-task", ());
}

/// Quits, asking first if work would be left standing.
fn ask_to_quit(app: &AppHandle) {
    let question = open_store().and_then(|store| {
        let logs = logs_folder()?;
        let answering = chat::answering(&store, &logs)?;
        notices::quit_question(&store, answering, newproject::drafting(&logs))
    });
    match question {
        Ok(Some(question)) => {
            show(app);
            let _ = app.emit("quit-asked", question);
        }
        // nothing to lose, or no telling: don't keep someone who wants to leave
        _ => app.exit(0),
    }
}

/// Asks claude.ai how much of the plan is used, while the window is there to show it. The
/// limits are the account's, so they move without the app doing anything.
#[tauri::command(async)]
fn refresh_usage(window: tauri::Window) -> Result<(), String> {
    attempt(|| {
        let visible = window.is_visible().unwrap_or(false);
        if !visible || window.is_minimized().unwrap_or(false) {
            return Ok(());
        }
        let store = open_store()?;
        // the plan's limits are of no interest while API credits pay for everything
        if store.settings()?.billing == Billing::Credits {
            return Ok(());
        }
        let reading = claude::read_plan_usage()?;
        store.save_plan_reading(&reading, now())
    })
}

/// What the task list shows. Off the main thread, so a busy database never freezes the screens.
#[tauri::command(async)]
fn overview() -> Result<Overview, String> {
    said(read_overview())
}

#[tauri::command(async)]
fn new_task_options() -> Result<Options, String> {
    said(open_store().and_then(|store| newtask::options(&store)))
}

/// The task that was made or changed, for the screens to say and to open.
#[derive(Serialize)]
struct Created {
    id: u64,
    title: String,
}

#[tauri::command(async)]
fn create_task(new: NewTask) -> Result<Created, String> {
    said(
        open_store()
            .and_then(|store| newtask::create(&store, new))
            .map(|task| Created {
                id: task.id,
                title: task.title,
            }),
    )
}

/// A task as the form shows it.
#[tauri::command(async)]
fn task_form(id: u64) -> Result<Form, String> {
    said(open_store().and_then(|store| newtask::form(&store, id)))
}

#[tauri::command(async)]
fn change_task(id: u64, new: NewTask) -> Result<Created, String> {
    said(
        open_store()
            .and_then(|store| newtask::change(&store, id, new))
            .map(|task| Created {
                id: task.id,
                title: task.title,
            }),
    )
}

/// What setup suggests for a task, and what can be chosen instead.
#[tauri::command(async)]
fn setup_form(id: u64) -> Result<SetupForm, String> {
    said(open_store().and_then(|store| newtask::setup_form(&store, id)))
}

/// The person's answer to the suggestion. `seen` is the state they were looking at.
#[tauri::command(async)]
fn confirm_setup(id: u64, chosen: Confirm, seen: String) -> Result<(), String> {
    attempt(|| {
        let store = open_store()?;
        ensure!(
            detail::stamp(&store.task(id)?) == seen,
            "The task changed while you were looking at it. Check it and try again."
        );
        newtask::confirm(&store, id, chosen).map(drop)
    })
}

/// Puts the tasks waiting in a queue in the order they were dragged into.
#[tauri::command(async)]
fn reorder_queue(name: String, order: Vec<u64>) -> Result<(), String> {
    said(open_store().and_then(|store| commands::reorder(&store, &name, &order)))
}

/// The button on a paused queue's line in the list.
#[tauri::command(async)]
fn continue_queue(name: String) -> Result<(), String> {
    said(open_store().and_then(|store| commands::continue_queue(&store, &name)))
}

/// The answer to "quit-asked".
#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

/// What the main panel shows for one task.
#[tauri::command(async)]
fn detail(id: u64) -> Result<Detail, String> {
    attempt(|| {
        let logs = logs_folder()?;
        detail::detail(&open_store()?, &logs, id, now())
    })
}

/// A picture the reviewer took of a task's change, as the page shows it.
#[tauri::command(async)]
fn read_picture(id: u64, name: String) -> Result<String, String> {
    attempt(|| screen::read(&store::data_folder()?, &format!("t-{id}"), &name))
}

/// The person has looked at a tab: what is in it is no longer new.
#[tauri::command(async)]
fn see_tab(id: u64, tab: TabId) -> Result<(), String> {
    said(open_store().and_then(|store| store.see(id, tab)))
}

/// A button of the main panel. Returns what to tell the person, if anything.
#[tauri::command(async)]
fn act(
    id: u64,
    kind: Kind,
    text: String,
    tests: bool,
    remember: bool,
    seen: String,
) -> Result<String, String> {
    attempt(|| {
        let store = open_store()?;
        if kind == Kind::OpenPr {
            open_pr(&store, id)?;
            return Ok(String::new());
        }
        if kind == Kind::OpenInEditor {
            return open_in_editor(&store, id);
        }
        // Stop and pause need to know whether a worker is on tasks, and to keep one from
        // starting on this one while it is changed.
        let lock = match kind {
            Kind::Stop | Kind::Pause => store::try_lock(&store::data_folder()?)?,
            _ => None,
        };
        let sandbox = runtime::sandbox(&store::data_folder()?);
        let outside = actions::Outside {
            forge: &Gh,
            sandbox: &sandbox,
            worker_running: lock.is_none(),
        };
        let press = actions::Press {
            kind,
            text: &text,
            tests,
            remember,
            seen: &seen,
        };
        actions::perform(&store, &outside, id, &press)
    })
}

/// Writes a task out for the person to paste into Claude Code, taking its unfinished work over
/// first. `seen` is the state they were looking at.
#[tauri::command(async)]
fn hand_off(id: u64, seen: String) -> Result<Handoff, String> {
    attempt(|| {
        let store = open_store()?;
        ensure!(
            detail::stamp(&store.task(id)?) == seen,
            "The task changed while you were looking at it. Check it and try again."
        );
        let sandbox = runtime::sandbox(&store::data_folder()?);
        store.by_you(|| handoff::of_task(&store, &sandbox, &Gh, id))
    })
}

/// The same for a task that isn't saved: the form's, or a chat's card.
#[tauri::command(async)]
fn hand_off_new(new: NewTask) -> Result<Handoff, String> {
    said(open_store().and_then(|store| handoff::of_new(&store, &new)))
}

/// Opens a copy of the task's change in VS Code.
fn open_in_editor(store: &Store, id: u64) -> Result<String> {
    let folder = lookover::open(&store::data_folder()?, store, id)?;
    process::leave_open("code.cmd", &["-n".as_ref(), folder.as_os_str()]).with_context(|| {
        format!(
            "VS Code could not be started. The copy is in {}",
            folder.display()
        )
    })?;
    Ok("Opening it in VS Code.".into())
}

/// Opens the task's pull request in the browser. The screens name a task, never an address.
fn open_pr(store: &Store, id: u64) -> Result<()> {
    let pr = store.task(id)?.pr.context("there is no pull request")?;
    ensure!(
        pr.url.starts_with("https://github.com/"),
        "not a GitHub address: {}",
        pr.url
    );
    open_in_explorer(&pr.url)
}

fn open_in_explorer(what: &str) -> Result<()> {
    // Through Explorer: a browser started as our own child would close with the app.
    process::command("explorer")
        .arg(what)
        .spawn()
        .context("could not open it")?;
    Ok(())
}

/// Writes down what went wrong: a windowed app has no console to say it on.
fn log_error(what: &str) {
    if let Ok(data) = store::data_folder() {
        runtime::log(&data, what);
    }
}

/// Works on queued tasks while the app is open. If `bigpace work` already does, waits its turn.
fn work() {
    thread::spawn(|| {
        // copies of changes whose tasks are over since the app was last open
        if let Err(error) =
            store::data_folder().and_then(|data| lookover::tidy(&data, &open_store()?))
        {
            log_error(&format!("{error:#}"));
        }
        let mut said = String::new();
        loop {
            let worked = store::data_folder().and_then(|data| {
                let failed = |what: &str| runtime::log(&data, what);
                runtime::drive(&data, None, true, &|_| {}, &failed, &|_, _| {})
            });
            if let Err(error) = worked {
                // it is tried again and again: once is enough to say why
                let error = format!("{error:#}");
                if error != said {
                    log_error(&error);
                    said = error;
                }
            }
            thread::sleep(WORKER_RETRY);
        }
    });
}

/// Closing the window only hides it: the work goes on, and Quit is in the tray.
fn hide_on_close(window: &tauri::Window, event: &WindowEvent) {
    static SAID: AtomicBool = AtomicBool::new(false);
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        let _ = window.hide();
        // once, so that nobody thinks it has gone
        if !SAID.swap(true, Ordering::Relaxed) {
            notify::show(
                window.app_handle(),
                "Big Pace is still running",
                "Quit it from its icon in the tray.",
            );
        }
    }
}

fn main() {
    tauri::Builder::default()
        // first, so a second start only brings the running app forward
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show(app)))
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if let Err(error) = store::data_folder().and_then(|data| notify::register(&data)) {
                log_error(&format!("{error:#}"));
            }
            work();
            tray::start(app.handle())?;
            notes_page::start(app.handle());
            // the window starts hidden; started at login, it stays so
            if !std::env::args().any(|arg| arg == startup::HIDDEN) {
                show(app.handle());
            }
            Ok(())
        })
        .on_window_event(hide_on_close)
        .invoke_handler(tauri::generate_handler![
            overview,
            refresh_usage,
            detail,
            see_tab,
            act,
            hand_off,
            hand_off_new,
            new_task_options,
            create_task,
            continue_queue,
            task_form,
            change_task,
            setup_form,
            confirm_setup,
            reorder_queue,
            quit,
            project_page::project_views,
            project_page::choose_project_folder,
            project_page::add_project,
            project_page::change_checks,
            project_page::change_branches,
            project_page::remove_project,
            project_page::scout_project,
            project_page::change_overrides,
            project_page::change_env_file,
            project_page::change_lookup,
            project_page::change_trusted,
            project_page::change_memory,
            project_page::accept_suggestion,
            project_page::dismiss_suggestion,
            project_page::change_server,
            project_page::change_instructions,
            project_page::try_command,
            project_page::change_screen,
            project_page::try_screen,
            read_picture,
            settings_page::read_settings,
            settings_page::setup_needed,
            settings_page::finish_setup,
            settings_page::save_settings,
            settings_page::read_rules,
            settings_page::save_rule,
            settings_page::remove_rule,
            settings_page::read_skill,
            settings_page::server_tools,
            settings_page::set_start_at_login,
            settings_page::set_desktop_shortcut,
            settings_page::check_sign_in,
            settings_page::api_key_saved,
            settings_page::save_api_key,
            settings_page::remove_api_key,
            settings_page::system_check,
            issues::read_issue,
            issues::open_issue,
            issues::read_comments,
            issues::send_comments,
            reviews_page::read_review,
            reviews_page::draft_review,
            reviews_page::open_pull,
            today_page::read_today,
            new_project_page::read_new_project,
            new_project_page::start_new_project,
            new_project_page::answer_new_project,
            new_project_page::stop_new_project,
            new_project_page::back_new_project,
            new_project_page::discard_new_project,
            new_project_page::create_new_project,
            new_project_page::choose_parent_folder,
            chat_page::read_chats,
            chat_page::read_chat,
            chat_page::send_message,
            chat_page::stop_chat,
            chat_page::delete_chat,
            chat_page::start_proposal,
            chat_page::start_proposals,
            chat_page::link_proposal,
            notes_page::list_notes,
            notes_page::read_note,
            notes_page::save_note,
            notes_page::write_note,
            notes_page::open_notes_folder,
            notes_page::choose_notes_folder
        ])
        .run(tauri::generate_context!())
        .expect("could not start Big Pace");
}
