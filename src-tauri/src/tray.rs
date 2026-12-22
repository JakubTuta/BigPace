//! The tray icon: what it shows, its menu, and the loop that keeps both and the notifications up
//! to date while the window is out of sight.

use std::thread;
use std::time::Duration;

use bigpace_engine::notices::{self, Tray, TrayState};
use bigpace_engine::overview::Overview;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::{ask_to_quit, notify, read_overview, show};

/// How often the tasks are looked at.
const EVERY: Duration = Duration::from_secs(2);

/// The menu lines whose words change.
struct Lines {
    needs: MenuItem<Wry>,
    running: MenuItem<Wry>,
    waiting: MenuItem<Wry>,
}

/// The app icon with a mark in its corner. The marks differ in shape as well as color: a diamond
/// for "needs you", an hourglass for waiting, a play triangle for running.
fn icon(state: TrayState) -> Image<'static> {
    let base = tauri::include_image!("icons/32x32.png");
    let (width, height) = (base.width(), base.height());
    let mut rgba = base.rgba().to_vec();
    mark(&mut rgba, width, height, state);
    Image::new_owned(rgba, width, height)
}

fn mark(rgba: &mut [u8], width: u32, height: u32, state: TrayState) {
    let color = match state {
        TrayState::Idle => return,
        TrayState::Needs => [0xFF, 0xB6, 0x80],
        TrayState::Waiting => [0xC9, 0xBD, 0xF7],
        TrayState::Running => [0x93, 0xCD, 0xF5],
    };
    let outline = [0x1A, 0x1F, 0x2E];
    let size = width.min(height) as f32;
    let radius = size * 0.23;
    let edge = size * 0.06;
    let center = size - radius - edge;
    // whether a point, measured from the mark's middle, is inside a mark of this radius
    let inside = |x: f32, y: f32, radius: f32| match state {
        TrayState::Needs => x.abs() + y.abs() <= radius * 1.15,
        TrayState::Waiting => y.abs() <= radius && x.abs() <= y.abs().max(radius * 0.3),
        _ => x >= -radius * 0.8 && x <= radius && y.abs() <= (radius - x) * 0.55,
    };
    for (index, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (index as u32 % width) as f32 + 0.5 - center;
        let y = (index as u32 / width) as f32 + 0.5 - center;
        let paint = if inside(x, y, radius) {
            color
        } else if [-edge, 0.0, edge].iter().any(|dx| {
            [-edge, 0.0, edge]
                .iter()
                .any(|dy| inside(x + dx, y + dy, radius))
        }) {
            outline
        } else {
            continue;
        };
        pixel.copy_from_slice(&[paint[0], paint[1], paint[2], 0xFF]);
    }
}

/// Puts the icon in the tray and starts keeping it current.
pub fn start(app: &AppHandle) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let lines = Lines {
        needs: item("needs", "Needs you (0)")?,
        running: item("running", "Running (0)")?,
        waiting: item("waiting", "Waiting (0)")?,
    };
    let menu = Menu::with_items(
        app,
        &[
            &lines.needs,
            &lines.running,
            &lines.waiting,
            &PredefinedMenuItem::separator(app)?,
            &item("new", "New task")?,
            &item("open", "Open Big Pace")?,
            &item("quit", "Quit")?,
        ],
    )?;
    let tray = TrayIconBuilder::with_id("main")
        .icon(icon(TrayState::Idle))
        .tooltip("Big Pace")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "quit" => ask_to_quit(app),
            "new" => {
                show(app);
                let _ = app.emit("new-task", ());
            }
            _ => show(app),
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    let app = app.clone();
    thread::spawn(move || watch(&app, &tray, &lines));
    Ok(())
}

fn watch(app: &AppHandle, tray: &TrayIcon, lines: &Lines) {
    let mut before: Option<Overview> = None;
    let mut shown: Option<Tray> = None;
    loop {
        // a database that is busy or broken is read again next time
        if let Ok(overview) = read_overview() {
            let now = notices::tray(&overview);
            if shown.as_ref() != Some(&now) {
                let _ = tray.set_icon(Some(icon(now.state)));
                let _ = tray.set_tooltip(Some(&now.tooltip));
                let _ = lines.needs.set_text(&now.needs);
                let _ = lines.running.set_text(&now.running);
                let _ = lines.waiting.set_text(&now.waiting);
                shown = Some(now);
            }
            // what you're looking at needs no notification
            let looking = app.get_webview_window("main").is_some_and(|window| {
                window.is_visible().unwrap_or(false) && window.is_focused().unwrap_or(false)
            });
            if let Some(before) = &before
                && !looking
            {
                for notice in notices::notices(before, &overview) {
                    notify::show(app, &notice.title, &notice.body);
                }
            }
            before = Some(overview);
        }
        thread::sleep(EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_has_an_icon_of_its_own() {
        let shapes = [
            TrayState::Idle,
            TrayState::Running,
            TrayState::Waiting,
            TrayState::Needs,
        ]
        .map(|state| {
            let mut pixels = vec![0; 32 * 32 * 4];
            mark(&mut pixels, 32, 32, state);
            // which pixels are painted, whatever their color
            pixels
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| pixel[3] != 0)
                .collect::<Vec<_>>()
        });
        for (index, shape) in shapes.iter().enumerate() {
            assert!(!shapes[index + 1..].contains(shape));
        }
    }
}
