//! The committed bindings are the ones [`desktop_bindings::generate`]
//! writes; rewrite them with `UPDATE_BINDINGS=1 cargo test -p
//! desktop-bindings`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/bindings")
}

#[test]
fn bindings_are_current() {
    let tmp = tempfile::tempdir().unwrap();
    desktop_bindings::generate(tmp.path()).unwrap();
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
         `UPDATE_BINDINGS=1 cargo test -p desktop-bindings`"
    );
}
