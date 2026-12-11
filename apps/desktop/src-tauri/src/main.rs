//! The desktop app: pick a segment, see it on the score, record a take
//! after a count-in, label it, and see the report on the notation.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod titlebar;

use anyhow::{Context, Result};
use commands::Log;
use std::path::PathBuf;
use tauri::{Manager, WindowEvent};

/// The same event logs as the `piano` CLI: `$PIANO_DB` alone, else the
/// profiles in the platform data directory, opening the one used last.
fn open_log() -> Result<Log> {
    if let Some(p) = std::env::var_os("PIANO_DB").filter(|p| !p.is_empty()) {
        return Log::fixed(PathBuf::from(p));
    }
    let dir = practice::profiles::data_dir()?;
    let last = commands::last_profile(&dir);
    let profile = practice::profiles::get(&dir, &last)
        .or_else(|_| practice::profiles::get(&dir, practice::profiles::DEFAULT_ID))?;
    Log::profile(dir, profile)
}

fn main() -> Result<()> {
    let log = open_log().context("opening the event log")?;
    let state = commands::AppState::new(log)?;
    tauri::Builder::default()
        .manage(state)
        .setup(|app| {
            for w in app.webview_windows().values() {
                let window = w.as_ref().window();
                titlebar::apply(&window, window.theme().unwrap_or(tauri::Theme::Light));
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::ThemeChanged(theme) = event {
                titlebar::apply(window, *theme);
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::library,
            commands::arrange_library,
            commands::add_piece,
            commands::archive_segment,
            commands::restore_segment,
            commands::set_target_tempo,
            commands::set_piece_status,
            commands::preview_piece,
            commands::get_segment,
            commands::midi_ports,
            commands::start_take,
            commands::stop_take,
            commands::virtual_midi,
            commands::takes,
            commands::take_result,
            commands::review_take,
            commands::report_take,
            commands::open_reports,
            commands::profiles,
            commands::switch_profile,
            commands::create_profile,
            commands::rename_profile,
            commands::auto_home,
            commands::session_start,
            commands::session_view,
            commands::session_act,
            commands::session_finish,
        ])
        .run(tauri::generate_context!())
        .context("running the window")?;
    Ok(())
}
