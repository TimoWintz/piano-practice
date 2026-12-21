//! The `meta` table: the profile's name and the app's own state, kept
//! outside the event log.

use crate::Store;
use anyhow::{bail, Context, Result};
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;

/// Refuse the `meta` keys the store uses itself.
fn app_meta_key(key: &str) -> Result<()> {
    if matches!(key, "schema_version" | "profile_name") {
        bail!("meta key {key:?} belongs to the store");
    }
    Ok(())
}

impl Store {
    /// The profile name kept in the log at `path`, read without changing
    /// the file: no tables are made and nothing is migrated.
    pub fn read_profile_name(path: &Path) -> Result<Option<String>> {
        let conn = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .with_context(|| format!("opening {}", path.display()))?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        let has_meta: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = 'meta'",
            [],
            |r| r.get(0),
        )?;
        if !has_meta {
            return Ok(None);
        }
        Ok(conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'profile_name'",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// The name of the player this log belongs to, if one was given. Each
    /// profile is a log of its own (see `practice::profiles`).
    pub fn profile_name(&self) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'profile_name'",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Name the player this log belongs to. Unlike the event tables, `meta`
    /// can change.
    pub fn set_profile_name(&self, name: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES ('profile_name', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [name],
        )?;
        Ok(())
    }

    /// A value the app keeps in the log's `meta` table, outside the event
    /// log: the profile's own state, such as the items Auto schedule was
    /// told to skip today.
    pub fn meta_value(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    /// Keep a value in the `meta` table, replacing the one before. Keys the
    /// store uses itself (`schema_version`, `profile_name`) are refused.
    pub fn set_meta_value(&self, key: &str, value: &str) -> Result<()> {
        app_meta_key(key)?;
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    /// Forget a value kept with [`Store::set_meta_value`]; nothing happens
    /// if there is none. Keys the store uses itself are refused.
    pub fn delete_meta_value(&self, key: &str) -> Result<()> {
        app_meta_key(key)?;
        self.conn
            .execute("DELETE FROM meta WHERE key = ?1", [key])?;
        Ok(())
    }
}
