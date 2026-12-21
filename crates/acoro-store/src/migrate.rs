// SPDX-License-Identifier: GPL-3.0-or-later

//! Ordered, embedded SQL migrations tracked with `PRAGMA user_version`.

use std::path::Path;

use crate::{Result, Store, StoreError};

/// One step of the schema.
pub(crate) struct Migration {
    /// Version the file has after this step.
    pub version: u32,
    /// SQL of the step.
    pub sql: &'static str,
}

/// Every migration, in order. Never edit a published one; add a new one.
pub(crate) const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    sql: include_str!("../migrations/0001_initial.sql"),
}];

/// Version after the last migration.
pub(crate) const LATEST: u32 = 1;

/// Brings the file to the last version in `migrations`.
pub(crate) fn run(store: &mut Store, migrations: &[Migration]) -> Result<()> {
    let latest = migrations.last().map_or(0, |migration| migration.version);
    let current = store.schema_version()?;
    if current > latest {
        return Err(StoreError::TooNew {
            found: current,
            supported: latest,
        });
    }
    if current == latest {
        return Ok(());
    }
    if current > 0
        && let Some(path) = store.path.clone()
    {
        backup(store, &path, current)?;
    }
    for migration in migrations
        .iter()
        .filter(|migration| migration.version > current)
    {
        let transaction = store.conn.transaction()?;
        transaction.execute_batch(migration.sql)?;
        transaction.pragma_update(None, "user_version", migration.version)?;
        transaction.commit()?;
        tracing::info!(version = migration.version, "database migrated");
    }
    Ok(())
}

/// Copies the encrypted file to `<file>.bak-v<version>` after moving the
/// write-ahead log into it, so the copy is complete on its own.
fn backup(store: &Store, path: &Path, version: u32) -> Result<()> {
    store.checkpoint()?;
    let mut target = path.as_os_str().to_owned();
    target.push(format!(".bak-v{version}"));
    std::fs::copy(path, &target).map_err(StoreError::Backup)?;
    tracing::info!(version, "database copied before migrating");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [7; 32];

    const NEXT: &[Migration] = &[
        Migration {
            version: 1,
            sql: include_str!("../migrations/0001_initial.sql"),
        },
        Migration {
            version: 2,
            sql: "CREATE TABLE test_only (id INTEGER PRIMARY KEY) STRICT;",
        },
    ];

    #[test]
    fn a_file_with_data_is_copied_before_migrating() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("acoro.db");
        {
            let mut store = Store::open(&path, &KEY).unwrap();
            store
                .write(|w| {
                    w.upsert_account(&crate::NewAccount {
                        id: "cuenta",
                        connector: "org.ejemplo.prueba",
                        source: "mail",
                        name: "Correo",
                    })
                })
                .unwrap();
        }
        let store = Store::open_with(&path, &KEY, NEXT).unwrap();
        assert_eq!(store.schema_version().unwrap(), 2);

        // The copy is the version-1 file, still encrypted with the same key.
        let copy = dir.path().join("acoro.db.bak-v1");
        assert!(copy.exists());
        let old = Store::open_with(&copy, &KEY, &NEXT[..1]).unwrap();
        assert_eq!(old.schema_version().unwrap(), 1);
        assert!(old.reader().account("cuenta").unwrap().is_some());
    }

    #[test]
    fn a_new_file_is_not_copied() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("acoro.db");
        Store::open(&path, &KEY).unwrap();
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        assert!(
            names.iter().all(|name| !name.contains(".bak-v")),
            "{names:?}"
        );
    }

    #[test]
    fn a_file_from_a_newer_app_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("acoro.db");
        Store::open_with(&path, &KEY, NEXT).unwrap();
        let error = Store::open(&path, &KEY).unwrap_err();
        assert!(matches!(
            error,
            StoreError::TooNew {
                found: 2,
                supported: 1
            }
        ));
    }
}
