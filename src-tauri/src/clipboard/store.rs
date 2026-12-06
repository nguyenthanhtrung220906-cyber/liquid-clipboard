use super::{
    crypto,
    model::{ItemSummary, StoredItem, RECORD_LIMIT},
};
use bincode::Options;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use std::{
    error::Error,
    io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

pub type StoreResult<T> = Result<T, Box<dyn Error + Send + Sync>>;

const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS metadata (name TEXT PRIMARY KEY, encrypted BLOB NOT NULL);
    CREATE TABLE IF NOT EXISTS history (
        id INTEGER PRIMARY KEY,
        updated INTEGER NOT NULL,
        pinned INTEGER NOT NULL DEFAULT 0,
        fingerprint BLOB NOT NULL UNIQUE,
        ciphertext BLOB NOT NULL
    );
    CREATE INDEX IF NOT EXISTS history_updated ON history (updated DESC, id DESC);";

#[derive(Clone, Copy)]
pub struct Limits {
    pub count: u32,
    pub days: u32,
    pub bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            count: 1000,
            days: 30,
            bytes: 256 * 1024 * 1024,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum CaptureResult {
    Stored,
    Duplicate,
    Full,
}

pub struct Store {
    connection: Connection,
    key: Zeroizing<[u8; 32]>,
}

impl Store {
    pub fn open(path: &Path) -> StoreResult<Self> {
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(2))?;
        connection.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=256; PRAGMA journal_size_limit=8388608; PRAGMA secure_delete=ON;",
        )?;
        let page_size: i64 = connection.pragma_query_value(None, "page_size", |row| row.get(0))?;
        connection.pragma_update(None, "max_page_count", (272i64 * 1024 * 1024) / page_size)?;
        let schema_version: u32 =
            connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if schema_version > 1 {
            return Err(io::Error::other("Unsupported history schema").into());
        }
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if schema_version == 0 {
            transaction.execute_batch(SCHEMA)?;
            transaction.pragma_update(None, "user_version", 1)?;
        }
        let encrypted = transaction
            .query_row(
                "SELECT encrypted FROM metadata WHERE name = 'fingerprint-key'",
                [],
                |row| row.get::<_, Vec<u8>>(0),
            )
            .optional()?;
        let mut key = Zeroizing::new([0; 32]);
        if let Some(encrypted) = encrypted {
            let plaintext = crypto::unprotect(&encrypted)?;
            if plaintext.len() != key.len() {
                return Err(io::Error::other("Invalid protected fingerprint key").into());
            }
            key.copy_from_slice(&plaintext);
        } else {
            getrandom::fill(&mut *key).map_err(|error| io::Error::other(error.to_string()))?;
            let encrypted = crypto::protect(key.as_ref())?;
            transaction.execute(
                "INSERT INTO metadata VALUES ('fingerprint-key', ?)",
                [encrypted],
            )?;
        }
        transaction.commit()?;
        Ok(Self { connection, key })
    }

    pub fn record(
        &mut self,
        item: StoredItem,
        limits: Limits,
        time: i64,
    ) -> StoreResult<CaptureResult> {
        let encoded_formats = Zeroizing::new(codec().serialize(&item.formats)?);
        let fingerprint = blake3::keyed_hash(&self.key, &encoded_formats);
        let tx = self.connection.transaction()?;
        if tx.execute(
            "UPDATE history SET updated = ? WHERE fingerprint = ?",
            params![time, fingerprint.as_bytes().as_slice()],
        )? > 0
        {
            tx.commit()?;
            return Ok(CaptureResult::Duplicate);
        }
        let plaintext = Zeroizing::new(codec().serialize(&item)?);
        let ciphertext = crypto::protect(&plaintext)?;
        let ciphertext_bytes = ciphertext.len() as u64;
        prune_age_and_count(&tx, limits, time)?;
        if !reserve_budget(&tx, limits.bytes, ciphertext_bytes)? {
            return Ok(CaptureResult::Full);
        }
        tx.execute(
            "INSERT INTO history (updated, fingerprint, ciphertext) VALUES (?, ?, ?)",
            params![time, fingerprint.as_bytes().as_slice(), ciphertext],
        )?;
        tx.commit()?;
        Ok(CaptureResult::Stored)
    }

    pub fn list(&self, limit: u32, offset: u32) -> StoreResult<Vec<ItemSummary>> {
        let mut query = self.connection.prepare(
            "SELECT id, updated, pinned, ciphertext FROM history ORDER BY updated DESC, id DESC LIMIT ? OFFSET ?"
        )?;
        let mut rows = query.query(params![limit.clamp(1, 100), offset])?;
        let mut results = Vec::new();
        let mut bytes = 0usize;
        while let Some(row) = rows.next()? {
            let ciphertext: Vec<u8> = row.get(3)?;
            let plaintext = crypto::unprotect(&ciphertext)?;
            let item: StoredItem = codec().deserialize(&plaintext)?;
            let summary = item.summary(row.get(0)?, row.get(1)?, row.get(2)?);
            bytes = bytes.saturating_add(summary.content.len());
            results.push(summary);
            if bytes >= 8 * 1024 * 1024 {
                break;
            }
        }
        Ok(results)
    }

    pub fn toggle_pin(&mut self, id: i64) -> StoreResult<()> {
        self.connection
            .execute("UPDATE history SET pinned = NOT pinned WHERE id = ?", [id])?;
        Ok(())
    }

    pub fn remove(&mut self, id: i64) -> StoreResult<()> {
        self.connection
            .execute("DELETE FROM history WHERE id = ?", [id])?;
        Ok(())
    }

    pub fn clear(&mut self, preserve_pins: bool) -> StoreResult<()> {
        self.connection.execute(
            "DELETE FROM history WHERE pinned = 0 OR ? = 0",
            [preserve_pins],
        )?;
        self.connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }
}

pub fn now() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
    )
    .unwrap_or(i64::MAX)
}

fn codec() -> impl Options {
    bincode::DefaultOptions::new()
        .with_limit(RECORD_LIMIT)
        .reject_trailing_bytes()
}

fn prune_age_and_count(tx: &Transaction<'_>, limits: Limits, now: i64) -> StoreResult<()> {
    let threshold = now.saturating_sub(i64::from(limits.days) * 24 * 60 * 60 * 1000);
    tx.execute(
        "DELETE FROM history WHERE pinned = 0 AND updated < ?",
        [threshold],
    )?;
    tx.execute(
        "DELETE FROM history WHERE id IN (
        SELECT id FROM history WHERE pinned = 0 ORDER BY updated DESC, id DESC LIMIT -1 OFFSET ?
    )",
        [limits.count.saturating_sub(1)],
    )?;
    Ok(())
}

fn reserve_budget(tx: &Transaction<'_>, limit: u64, wanted: u64) -> StoreResult<bool> {
    let used: i64 = tx.query_row(
        "SELECT coalesce(sum(length(ciphertext)), 0) FROM history",
        [],
        |row| row.get(0),
    )?;
    let needed = u64::try_from(used)?
        .saturating_add(wanted)
        .saturating_sub(limit);
    if needed == 0 {
        return Ok(true);
    }
    if wanted > limit {
        return Ok(false);
    }
    let mut statement = tx.prepare(
        "SELECT id, length(ciphertext) FROM history WHERE pinned = 0 ORDER BY updated, id",
    )?;
    let mut rows = statement.query([])?;
    let mut reclaimed = 0u64;
    let mut ids = Vec::new();
    while let Some(row) = rows.next()? {
        ids.push(row.get::<_, i64>(0)?);
        reclaimed += u64::try_from(row.get::<_, i64>(1)?)?;
        if reclaimed >= needed {
            break;
        }
    }
    if reclaimed < needed {
        return Ok(false);
    }
    drop(rows);
    drop(statement);
    for id in ids {
        tx.execute("DELETE FROM history WHERE id = ?", [id])?;
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipboard::model::Formats;
    use std::fs;

    fn item(text: &str) -> StoredItem {
        StoredItem {
            formats: Formats {
                text: Some(text.into()),
                ..Formats::default()
            },
            source: Some("SyntheticSource.exe".into()),
            override_kind: None,
        }
    }

    #[test]
    fn refuses_corruption_without_replacing_the_database() -> StoreResult<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("broken.sqlite3");
        let bytes = b"synthetic invalid database contents";
        fs::write(&path, bytes)?;
        assert!(Store::open(&path).is_err());
        assert_eq!(fs::read(&path)?, bytes);
        Ok(())
    }

    #[test]
    fn restart_dedupe_pins_encryption_and_full_rollback() -> StoreResult<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("test.sqlite3");
        let marker = "LC_SYNTHETIC_UNIQUE_DATA_9081727";
        let mut store = Store::open(&path)?;
        let limits = Limits {
            count: 1,
            ..Limits::default()
        };
        let start = now();
        assert_eq!(
            store.record(item(marker), limits, start)?,
            CaptureResult::Stored
        );
        let first = store.list(10, 0)?.pop().expect("first row");
        store.toggle_pin(first.id.parse()?)?;
        assert_eq!(
            store.record(item(marker), limits, start + 1)?,
            CaptureResult::Duplicate
        );
        store.record(item("Second synthetic row"), limits, start + 2)?;
        assert_eq!(
            store.record(
                item("Oversized for synthetic policy"),
                Limits { bytes: 1, ..limits },
                start + 3
            )?,
            CaptureResult::Full
        );
        for file in fs::read_dir(directory.path())? {
            let bytes = fs::read(file?.path())?;
            for forbidden in [marker, "SyntheticSource.exe", "Second synthetic row"] {
                assert!(!bytes
                    .windows(forbidden.len())
                    .any(|window| window == forbidden.as_bytes()));
            }
        }
        drop(store);
        let mut store = Store::open(&path)?;
        let rows = store.list(10, 0)?;
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].content, marker);
        assert!(rows[1].pinned);
        store.clear(true)?;
        assert_eq!(store.list(10, 0)?.len(), 1);
        Ok(())
    }
}
