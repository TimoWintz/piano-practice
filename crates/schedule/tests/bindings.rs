//! The desktop window's TypeScript types are generated from the Rust types
//! it gets and sends (`apps/desktop/src/bindings`): those of `practice`, and
//! Auto schedule's here. This test fails when
//! they are out of date; rewrite them with
//! `UPDATE_BINDINGS=1 cargo test -p schedule --test bindings`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use ts_rs::{Config, TS};

fn generate(dir: &Path) {
    // Ids are i64 in Rust and stay well within a double.
    let cfg = Config::new().with_out_dir(dir).with_large_int("number");
    macro_rules! export {
        ($($t:ty),* $(,)?) => {$(
            <$t as TS>::export_all(&cfg).unwrap();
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
        practice::labels::Annotated,
        practice::take_report::ReportSaved,
        practice::view::PieceView,
        practice::view::SegmentView,
        schedule::overview::Home,
        schedule::session::Action,
        schedule::session::SessionView,
        eval::Rating,
        score::Hand,
        score::Hands,
    );
}

fn files(dir: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "ts") {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                out.insert(name, std::fs::read_to_string(&p).unwrap());
            }
        }
    }
    out
}

fn committed() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/src/bindings")
}

#[test]
fn bindings_are_current() {
    let tmp = tempfile::tempdir().unwrap();
    generate(tmp.path());
    let want = files(tmp.path());
    let dir = committed();
    if std::env::var_os("UPDATE_BINDINGS").is_some() {
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in &want {
            std::fs::write(dir.join(name), text).unwrap();
        }
        return;
    }
    let have = files(&dir);
    let stale: Vec<&String> = want
        .keys()
        .chain(have.keys())
        .filter(|n| want.get(*n) != have.get(*n))
        .collect();
    assert!(
        stale.is_empty(),
        "apps/desktop/src/bindings is out of date ({stale:?}); rewrite it with \
         `UPDATE_BINDINGS=1 cargo test -p schedule --test bindings`"
    );
}
