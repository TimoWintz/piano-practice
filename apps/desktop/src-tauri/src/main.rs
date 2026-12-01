//! The desktop app: pick a segment, see it on the score, record a take
//! after a count-in, label it, and see the report on the notation.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use anyhow::{Context, Result};
use std::path::PathBuf;

/// The same event log as the `piano` CLI: `$PIANO_DB`, else the platform
/// data directory.
fn db_path() -> Result<PathBuf> {
    if let Ok(p) = std::env::var("PIANO_DB") {
        return Ok(PathBuf::from(p));
    }
    let dir = dirs::data_dir().context("no data directory on this platform; set PIANO_DB")?;
    Ok(dir.join("piano-practice").join("piano.sqlite3"))
}

fn main() -> Result<()> {
    let path = db_path()?;
    let st = store::Store::open(&path)?;
    let state = commands::AppState::new(st, path.display().to_string())?;
    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::library,
            commands::add_piece,
            commands::get_segment,
            commands::midi_ports,
            commands::start_take,
            commands::stop_take,
            commands::virtual_midi,
            commands::takes,
            commands::take_result,
            commands::save_label,
        ])
        .run(tauri::generate_context!())
        .context("running the window")?;
    Ok(())
}
