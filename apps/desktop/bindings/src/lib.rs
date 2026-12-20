//! The desktop window's TypeScript types (`apps/desktop/src/bindings`),
//! generated from the Rust types it gets and sends: those of `practice`
//! and `schedule`, with every type they hold. `tests/current.rs` fails when
//! the committed ones are out of date; rewrite them with
//! `UPDATE_BINDINGS=1 cargo test -p desktop-bindings`.

use std::path::Path;
use ts_rs::{Config, ExportError, TS};

/// Write every binding the window uses into `dir`.
pub fn generate(dir: &Path) -> Result<(), ExportError> {
    // Ids are i64 in Rust and stay well within a double.
    let cfg = Config::new().with_out_dir(dir).with_large_int("number");
    macro_rules! export {
        ($($t:ty),* $(,)?) => {$(
            <$t as TS>::export_all(&cfg)?;
        )*};
    }
    export!(
        practice::app::Arrangement,
        practice::app::Library,
        practice::app::Ports,
        practice::app::Profiles,
        practice::app::Review,
        practice::app::Saved,
        practice::app::TakeRequest,
        practice::app::TakeResult,
        practice::app::TakeSummary,
        practice::capture::CaptureEvent,
        practice::catalogue::Query,
        practice::items::ItemChange,
        practice::items::PieceStatusChange,
        practice::take_report::ReportSaved,
        practice::view::PieceView,
        practice::view::SegmentView,
        schedule::overview::Home,
        schedule::session::Action,
        schedule::session::SessionView,
        domain::PieceStatus,
        eval::Rating,
        score::Hand,
        score::Hands,
    );
    Ok(())
}
