//! Local profiles: several players on one computer, each with the pieces
//! and segments they added, their takes and their reviews.
//!
//! A profile is an event log of its own, so nothing in the log needs to
//! know about profiles and each player's validation and (later) schedule
//! stay apart. The first profile is the log that existed before profiles,
//! `piano.sqlite3` in the data directory; the others are
//! `profiles/<id>.sqlite3` beside it. A profile's name is kept in its log.

use anyhow::{anyhow, bail, Context, Result};
use std::path::{Path, PathBuf};
use store::Store;

/// The id of the first profile: the log in `piano.sqlite3`.
pub const DEFAULT_ID: &str = "default";
/// What the first profile is called until it is given a name.
pub const DEFAULT_NAME: &str = "Default";
const DEFAULT_FILE: &str = "piano.sqlite3";
const SUBDIR: &str = "profiles";
const EXT: &str = "sqlite3";
/// The longest name accepted, in characters.
pub const MAX_NAME: usize = 40;

#[derive(Clone, Debug, PartialEq, serde::Serialize, ts_rs::TS)]
pub struct Profile {
    /// `default`, or the stem of its file under `profiles/`.
    pub id: String,
    pub name: String,
    #[serde(skip)]
    pub path: PathBuf,
}

/// Where the profiles live: `$PIANO_DATA_DIR`, else `piano-practice` in
/// the platform data directory.
pub fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = std::env::var_os("PIANO_DATA_DIR").filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(dir));
    }
    let dir = dirs::data_dir().context("no data directory on this platform; set PIANO_DB")?;
    Ok(dir.join("piano-practice"))
}

fn path_of(dir: &Path, id: &str) -> PathBuf {
    if id == DEFAULT_ID {
        dir.join(DEFAULT_FILE)
    } else {
        dir.join(SUBDIR).join(format!("{id}.{EXT}"))
    }
}

/// What a profile is called when its log has no name: the first one
/// `Default`, the others their id.
pub fn unnamed(id: &str) -> String {
    if id == DEFAULT_ID { DEFAULT_NAME } else { id }.to_string()
}

/// The profile with this id. The first one always exists, even before its
/// log is made. Its log is only read, not opened for writing.
pub fn get(dir: &Path, id: &str) -> Result<Profile> {
    let path = path_of(dir, id);
    if id != DEFAULT_ID && (!valid_id(id) || !path.is_file()) {
        bail!("no profile {id:?}");
    }
    let name = if path.is_file() {
        Store::read_profile_name(&path)?.unwrap_or_else(|| unnamed(id))
    } else {
        unnamed(id)
    };
    Ok(Profile {
        id: id.to_string(),
        name,
        path,
    })
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Every profile: the first one, then the others by name.
pub fn list(dir: &Path) -> Result<Vec<Profile>> {
    let mut others = Vec::new();
    let sub = dir.join(SUBDIR);
    if sub.is_dir() {
        for entry in
            std::fs::read_dir(&sub).with_context(|| format!("reading {}", sub.display()))?
        {
            let path = entry?.path();
            if path.extension().and_then(|e| e.to_str()) != Some(EXT) {
                continue;
            }
            let Some(id) = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            if !valid_id(&id) || id == DEFAULT_ID || !path.is_file() {
                continue;
            }
            // A log whose name cannot be read is still listed, by its id:
            // opening it says what is wrong, and the others stay usable.
            others.push(get(dir, &id).unwrap_or_else(|_| Profile {
                name: unnamed(&id),
                id,
                path,
            }));
        }
    }
    others.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    let first = get(dir, DEFAULT_ID).unwrap_or_else(|_| Profile {
        id: DEFAULT_ID.to_string(),
        name: DEFAULT_NAME.to_string(),
        path: path_of(dir, DEFAULT_ID),
    });
    let mut all = vec![first];
    all.extend(others);
    Ok(all)
}

/// The profile called `name` (in any case), or with that id.
pub fn find(dir: &Path, name: &str) -> Result<Profile> {
    let all = list(dir)?;
    let wanted = name.trim().to_lowercase();
    all.iter()
        .find(|p| p.name.to_lowercase() == wanted)
        .or_else(|| all.iter().find(|p| p.id == wanted))
        .cloned()
        .ok_or_else(|| {
            let names: Vec<_> = all.iter().map(|p| p.name.as_str()).collect();
            anyhow!(
                "no profile called {name:?}; there are: {}",
                names.join(", ")
            )
        })
}

/// A name as it is kept: trimmed, not empty, not too long, and not already
/// taken by another profile (`except`, when renaming).
fn checked_name(dir: &Path, name: &str, except: Option<&str>) -> Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        bail!("a profile needs a name");
    }
    if name.chars().count() > MAX_NAME {
        bail!("a profile's name can have at most {MAX_NAME} characters");
    }
    if let Some(p) = list(dir)?
        .into_iter()
        .find(|p| Some(p.id.as_str()) != except && p.name.to_lowercase() == name.to_lowercase())
    {
        bail!("there is already a profile called {:?}", p.name);
    }
    Ok(name)
}

/// The id for a new profile: its name in lower-case letters and digits,
/// made unique.
fn new_id(dir: &Path, name: &str) -> String {
    let mut stem = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            stem.push(c);
        } else if !stem.is_empty() && !stem.ends_with('-') {
            stem.push('-');
        }
    }
    let stem = stem.trim_end_matches('-');
    let stem = if stem.is_empty() { "profile" } else { stem };
    let mut id = stem.to_string();
    let mut n = 2;
    while id == DEFAULT_ID || reserved_on_windows(&id) || path_of(dir, &id).exists() {
        id = format!("{stem}-{n}");
        n += 1;
    }
    id
}

/// Names Windows keeps for devices, whatever the extension: a file
/// `con.sqlite3` cannot be made there.
fn reserved_on_windows(id: &str) -> bool {
    matches!(id, "con" | "prn" | "aux" | "nul")
        || ((id.starts_with("com") || id.starts_with("lpt"))
            && id.len() == 4
            && id.as_bytes()[3].is_ascii_digit())
}

/// Make a profile with nothing added yet.
pub fn create(dir: &Path, name: &str) -> Result<Profile> {
    let name = checked_name(dir, name, None)?;
    let id = new_id(dir, &name);
    let path = path_of(dir, &id);
    let st = Store::open(&path)?;
    st.set_profile_name(&name)?;
    Ok(Profile { id, name, path })
}

/// Give a profile another name; its id and log stay.
pub fn rename(dir: &Path, id: &str, name: &str) -> Result<Profile> {
    rename_in(dir, id, name, None)
}

/// [`rename`], writing the name through `open` when it is given: the
/// profile's log as already open for writing, so that no second writer is
/// opened beside it.
pub fn rename_in(dir: &Path, id: &str, name: &str, open: Option<&Store>) -> Result<Profile> {
    let mut p = get(dir, id)?;
    let name = checked_name(dir, name, Some(id))?;
    match open {
        Some(st) => st.set_profile_name(&name)?,
        None => Store::open(&p.path)?.set_profile_name(&name)?,
    }
    p.name = name;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_profile_is_the_old_log() {
        let dir = tempfile::tempdir().unwrap();
        let all = list(dir.path()).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, DEFAULT_ID);
        assert_eq!(all[0].name, DEFAULT_NAME);
        assert_eq!(all[0].path, dir.path().join("piano.sqlite3"));
    }

    #[test]
    fn profiles_are_listed_by_name_after_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let zoe = create(d, "  Zoë   Martin ").unwrap();
        assert_eq!(zoe.name, "Zoë Martin");
        assert_eq!(zoe.id, "zo-martin");
        create(d, "anna").unwrap();
        let names: Vec<_> = list(d).unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Default", "anna", "Zoë Martin"]);
        assert_eq!(find(d, "ANNA").unwrap().id, "anna");
        assert_eq!(find(d, "zo-martin").unwrap().name, "Zoë Martin");
        assert!(find(d, "Bob").is_err());
    }

    #[test]
    fn names_are_unique_and_ids_never_clash() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert!(create(d, "Default").is_err());
        assert!(create(d, " ").is_err());
        rename(d, DEFAULT_ID, "Tim").unwrap();
        // "Default" is free as a name now, but not as an id.
        assert_eq!(create(d, "Default").unwrap().id, "default-2");
        let a = create(d, "A.B").unwrap();
        let b = create(d, "a b").unwrap();
        assert_eq!((a.id.as_str(), b.id.as_str()), ("a-b", "a-b-2"));
        assert_eq!(create(d, "Ännchen").unwrap().id, "nnchen");
        assert_eq!(create(d, "李").unwrap().id, "profile");
        assert!(rename(d, "a-b", "TIM").is_err());
        assert_eq!(rename(d, "a-b", "a.b").unwrap().name, "a.b");
        assert!(get(d, "../piano").is_err());
        assert_eq!(create(d, "Con").unwrap().id, "con-2");
        assert_eq!(create(d, "LPT1").unwrap().id, "lpt1-2");
        assert_eq!(create(d, "Comet").unwrap().id, "comet");
    }

    #[test]
    fn a_stray_entry_does_not_stop_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        create(d, "Anna").unwrap();
        std::fs::create_dir_all(d.join("profiles/folder.sqlite3")).unwrap();
        std::fs::write(d.join("profiles/broken.sqlite3"), "not a database").unwrap();
        std::fs::write(d.join("profiles/notes.txt"), "").unwrap();
        let ids: Vec<_> = list(d).unwrap().into_iter().map(|p| p.id).collect();
        assert_eq!(ids, ["default", "Anna".to_lowercase().as_str(), "broken"]);
        assert!(get(d, "folder").is_err());
        // Listing reads the logs without making their tables.
        assert!(!d.join("piano.sqlite3").exists());
    }

    #[test]
    fn each_profile_keeps_its_own_segments() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let anna = create(d, "Anna").unwrap();
        let first = Store::open(&get(d, DEFAULT_ID).unwrap().path).unwrap();
        let piece = crate::repertoire::pick(&["twinkle-twinkle".into()], false).unwrap();
        crate::repertoire::add_piece(&first, &piece[0]).unwrap();
        assert!(!first.segments().unwrap().is_empty());
        assert!(Store::open(&anna.path)
            .unwrap()
            .segments()
            .unwrap()
            .is_empty());
    }
}
