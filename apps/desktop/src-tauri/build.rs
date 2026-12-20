//! When the window is embedded in the binary (a build with the
//! `tauri/custom-protocol` feature, which `npm run tauri build` turns on),
//! type-check it and build it first with Vite, so that
//! `cargo build -p piano-desktop --features tauri/custom-protocol` alone
//! gives a complete app. It is skipped when the build is up to date (as
//! after `npm run tauri build`, which builds the window itself first), and
//! for dev builds, where Vite serves the window.

use std::path::Path;
use std::process::Command;
use std::time::SystemTime;

fn main() {
    if !tauri_build::is_dev() {
        build_window();
    }
    tauri_build::build()
}

/// What the window is built from, and what its type check reads: the
/// browser preview's mock, which the window imports in dev builds.
const SOURCES: [&str; 11] = [
    "src",
    "index.html",
    "package.json",
    "package-lock.json",
    "vite.config.ts",
    "tsconfig.json",
    "tsconfig.app.json",
    "test/mock.ts",
    "test/mockauto.ts",
    "test/fixtures.ts",
    "test/fixtures.json",
];

fn build_window() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri sits in apps/desktop");
    let mut newest = SystemTime::UNIX_EPOCH;
    for f in SOURCES {
        let p = app.join(f);
        // A missing path would make cargo rerun this script on every build.
        if p.exists() {
            println!("cargo:rerun-if-changed={}", p.display());
            newest = newest.max(modified(&p));
        }
    }
    let built = app.join("dist").join("index.html");
    if built.exists() && modified(&built) >= newest {
        return;
    }
    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    if !app.join("node_modules").exists() {
        run(app, npm, &["ci"]);
    }
    // Vite bundles TypeScript without checking it: check the window's
    // sources first, not the tests, which `npm run build` checks too.
    run(app, npm, &["exec", "--", "tsc", "-p", "tsconfig.app.json"]);
    run(app, npm, &["exec", "--", "vite", "build"]);
}

/// The latest modification time of a file, or of anything in a directory.
fn modified(p: &Path) -> SystemTime {
    let own = p
        .metadata()
        .and_then(|m| m.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    match std::fs::read_dir(p) {
        Ok(entries) => entries
            .flatten()
            .map(|e| modified(&e.path()))
            .fold(own, SystemTime::max),
        Err(_) => own,
    }
}

fn run(dir: &Path, npm: &str, args: &[&str]) {
    let what = format!("{npm} {}", args.join(" "));
    let out = Command::new(npm)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| {
            panic!("could not run `{what}` to build the window ({e}); install Node.js 20 or later")
        });
    if !out.status.success() {
        panic!(
            "`{what}` failed in {}:\n{}\n{}",
            dir.display(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
