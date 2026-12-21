// SPDX-License-Identifier: GPL-3.0-or-later

//! The encrypted local database of Acoro.
//!
//! One SQLite file encrypted with SQLCipher. The caller passes the 32-byte
//! key, which the app keeps in the system keychain; this crate never touches
//! the keychain. The schema follows section 8 of the plan, with full-text
//! search over the messages that ignores accents.
//!
//! Reads go through [`Store::reader`]. Writes go through [`Store::write`],
//! which runs a closure inside one transaction: either everything in it is
//! saved, or nothing is.

mod facts;
mod migrate;
mod ops;
mod records;
mod search;

use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, ErrorCode, TransactionBehavior};

pub use ops::{Reader, Writer};
pub use records::*;
pub use search::{CANDIDATES, MAX_RESULTS, fts_query};

/// Length of the database key in bytes.
pub const KEY_LEN: usize = 32;

/// Version of the schema this crate creates and reads.
pub const SCHEMA_VERSION: u32 = migrate::LATEST;

/// Why the database could not be used.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The key is not the one the file was encrypted with, or the file is not
    /// a database.
    #[error("the key does not open this database")]
    WrongKey,
    /// The SQLite library was built without SQLCipher.
    #[error("this build of SQLite cannot encrypt")]
    NoEncryption,
    /// The file comes from a newer version of the app.
    #[error("the database is at version {found}; this app reads up to {supported}")]
    TooNew {
        /// Version in the file.
        found: u32,
        /// Newest version this crate knows.
        supported: u32,
    },
    /// The copy made before a migration failed, so the migration did not run.
    #[error("could not copy the database before migrating it: {0}")]
    Backup(#[source] std::io::Error),
    /// A stored value is not what the code expects.
    #[error("unexpected value in the database: {0}")]
    Corrupt(String),
    /// A row the caller named does not exist.
    #[error("not found: {0}")]
    NotFound(String),
    /// Any other SQLite error.
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
}

/// Result of this crate.
pub type Result<T, E = StoreError> = std::result::Result<T, E>;

/// Connection to the database.
pub struct Store {
    conn: Connection,
    path: Option<PathBuf>,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").field("path", &self.path).finish()
    }
}

impl Store {
    /// Opens or creates the encrypted database at `path` with `key`.
    ///
    /// The file is migrated to the newest schema. Before migrating a file
    /// that already has data, it is copied to `<file>.bak-v<old version>`.
    pub fn open(path: impl AsRef<Path>, key: &[u8; KEY_LEN]) -> Result<Store> {
        Store::open_with(path.as_ref(), key, migrate::MIGRATIONS)
    }

    /// Opens a database that lives only in memory, for tests.
    pub fn open_in_memory() -> Result<Store> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        let mut store = Store { conn, path: None };
        migrate::run(&mut store, migrate::MIGRATIONS)?;
        Ok(store)
    }

    fn open_with(
        path: &Path,
        key: &[u8; KEY_LEN],
        migrations: &[migrate::Migration],
    ) -> Result<Store> {
        let conn = Connection::open(path)?;
        // SQLCipher reads a raw 256-bit key written as x'…' in hex, which
        // skips the key derivation meant for passwords.
        let mut hex = String::with_capacity(KEY_LEN * 2 + 3);
        hex.push_str("x'");
        for byte in key {
            hex.push_str(&format!("{byte:02X}"));
        }
        hex.push('\'');
        conn.pragma_update(None, "key", &hex)?;
        drop(hex);

        let cipher: Option<String> = conn
            .query_row("PRAGMA cipher_version", [], |row| row.get(0))
            .ok();
        if cipher.is_none_or(|version| version.is_empty()) {
            return Err(StoreError::NoEncryption);
        }
        // Reading the schema is the first access that needs the key.
        if let Err(error) = conn.query_row("SELECT count(*) FROM sqlite_schema", [], |row| {
            row.get::<_, i64>(0)
        }) {
            return Err(match error.sqlite_error_code() {
                Some(ErrorCode::NotADatabase) => StoreError::WrongKey,
                _ => StoreError::Sqlite(error),
            });
        }

        conn.busy_timeout(Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.pragma_update(None, "temp_store", "MEMORY")?;
        conn.pragma_update(None, "cache_size", -16_384)?;
        let mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            return Err(StoreError::Corrupt(format!(
                "journal mode {mode} instead of WAL"
            )));
        }
        conn.pragma_update(None, "synchronous", "NORMAL")?;

        let mut store = Store {
            conn,
            path: Some(path.to_owned()),
        };
        migrate::run(&mut store, migrations)?;
        Ok(store)
    }

    /// Path of the file, or none for an in-memory database.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Version of the schema in the file.
    pub fn schema_version(&self) -> Result<u32> {
        Ok(self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?)
    }

    /// Journal mode in use (`wal` for files).
    pub fn journal_mode(&self) -> Result<String> {
        Ok(self
            .conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))?)
    }

    /// Read access outside a transaction.
    pub fn reader(&self) -> Reader<'_> {
        Reader::new(&self.conn)
    }

    /// Runs `work` inside one write transaction. It commits when `work`
    /// returns `Ok` and rolls back when it returns `Err`.
    pub fn write<T, E>(&mut self, work: impl FnOnce(&Writer<'_>) -> Result<T, E>) -> Result<T, E>
    where
        E: From<StoreError>,
    {
        let transaction = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(StoreError::from)?;
        let value = work(&Writer::new(&transaction))?;
        transaction.commit().map_err(StoreError::from)?;
        Ok(value)
    }

    /// Moves the write-ahead log into the main file and truncates it.
    pub fn checkpoint(&self) -> Result<()> {
        self.conn
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }

    /// Merges the search index into one segment. Slow; for maintenance only.
    pub fn optimize_search(&self) -> Result<()> {
        self.conn.execute(
            "INSERT INTO messages_fts (messages_fts) VALUES ('optimize')",
            [],
        )?;
        Ok(())
    }
}
