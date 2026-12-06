use super::{
    crypto,
    model::{ItemSummary, Kind, StoredItem, RECORD_LIMIT},
};
use bincode::Options;
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use std::{
    cell::RefCell,
    collections::HashMap,
    error::Error,
    io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use zeroize::{Zeroize, Zeroizing};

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

#[cfg(test)]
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
    search_cache: RefCell<SearchCache>,
}

const CACHE_LIMIT: usize = 8 * 1024 * 1024;
const FIELD_LIMIT: usize = 64 * 1024;

#[derive(Default)]
struct SearchCache {
    entries: HashMap<i64, IndexedRow>,
    bytes: usize,
}

struct IndexedRow {
    summary: ItemSummary,
    searchable: Zeroizing<String>,
    complete: bool,
}

impl SearchCache {
    fn insert(&mut self, id: i64, entry: IndexedRow) {
        self.remove(id);
        let bytes = entry.bytes();
        if self.entries.len() >= 4096 || self.bytes.saturating_add(bytes) > CACHE_LIMIT {
            *self = Self::default();
        }
        self.bytes += bytes;
        self.entries.insert(id, entry);
    }

    fn remove(&mut self, id: i64) {
        if let Some(previous) = self.entries.remove(&id) {
            self.bytes -= previous.bytes();
        }
    }
}

impl IndexedRow {
    fn new(item: StoredItem, id: i64, updated: i64, pinned: bool) -> Self {
        let mut searchable = Zeroizing::new(String::new());
        let mut complete = true;
        let kind = format!("{:?}", item.kind()).to_lowercase();
        let fields = [
            Some(kind.as_str()),
            Some(item.source.as_deref().unwrap_or("Unknown")),
            item.formats.text.as_deref(),
        ];
        for field in fields
            .into_iter()
            .flatten()
            .chain(item.formats.files.iter().map(String::as_str))
        {
            if searchable.len().saturating_add(field.len()) > FIELD_LIMIT {
                complete = false;
                continue;
            }
            searchable.push_str(&field.to_lowercase());
            searchable.push('\0');
        }
        let mut summary = item.summary(id, updated, pinned);
        if summary.content.len() > 1024 {
            summary.content = summary.content.chars().take(512).collect();
        }
        summary.files = None;
        Self {
            summary,
            searchable,
            complete,
        }
    }

    fn bytes(&self) -> usize {
        self.searchable.capacity()
            + self.summary.content.capacity()
            + self.summary.source.capacity()
            + 256
    }
}

impl Drop for IndexedRow {
    fn drop(&mut self) {
        self.summary.content.zeroize();
        self.summary.source.zeroize();
    }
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
        Ok(Self {
            connection,
            key,
            search_cache: RefCell::default(),
        })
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
        let id = tx.last_insert_rowid();
        tx.commit()?;
        self.search_cache.get_mut().remove(id);
        Ok(CaptureResult::Stored)
    }

    #[cfg(test)]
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

    pub fn get(&self, id: i64) -> StoreResult<Option<StoredItem>> {
        self.connection
            .query_row("SELECT ciphertext FROM history WHERE id = ?", [id], |row| {
                row.get::<_, Vec<u8>>(0)
            })
            .optional()?
            .map(|ciphertext| decode(&ciphertext))
            .transpose()
    }

    pub fn search(
        &self,
        offset: u32,
        category: &str,
        term: &str,
    ) -> StoreResult<(Vec<ItemSummary>, Option<u32>)> {
        let mut statement = self.connection.prepare(
            "SELECT id, updated, pinned, ciphertext FROM history ORDER BY updated DESC, id DESC LIMIT 256 OFFSET ?"
        )?;
        let mut rows = statement.query([offset])?;
        let query = term.trim().to_lowercase();
        let mut cache = self.search_cache.borrow_mut();
        let mut scanned = 0;
        let mut items = Vec::new();
        while let Some(row) = rows.next()? {
            scanned += 1;
            let id: i64 = row.get(0)?;
            let updated: i64 = row.get(1)?;
            let pinned: bool = row.get(2)?;
            if category == "Pinned" && !pinned {
                continue;
            }
            if !cache.entries.contains_key(&id) {
                let ciphertext: Vec<u8> = row.get(3)?;
                cache.insert(
                    id,
                    IndexedRow::new(decode(&ciphertext)?, id, updated, pinned),
                );
            }
            let entry = &cache.entries[&id];
            if category != "All"
                && category != "Pinned"
                && category != format!("{:?}", entry.summary.kind)
            {
                continue;
            }
            if !query.is_empty() && !entry.searchable.contains(&query) {
                if entry.complete {
                    continue;
                }
                let ciphertext: Vec<u8> = row.get(3)?;
                let item = decode(&ciphertext)?;
                if !text_matches(item.source.as_deref(), &query)
                    && !text_matches(item.formats.text.as_deref(), &query)
                    && !item
                        .formats
                        .files
                        .iter()
                        .any(|file| text_matches(Some(file), &query))
                {
                    continue;
                }
            }
            let mut summary = entry.summary.clone();
            summary.pinned = pinned;
            summary.created_at = updated;
            items.push(summary);
            if items.len() == 40 {
                break;
            }
        }
        let next = (scanned == 256 || items.len() == 40).then_some(offset.saturating_add(scanned));
        Ok((items, next))
    }

    pub fn set_kind(&mut self, id: i64, kind: Option<Kind>) -> StoreResult<()> {
        let mut item = self
            .get(id)?
            .ok_or_else(|| io::Error::other("Item unavailable"))?;
        item.override_kind = kind;
        let plaintext = Zeroizing::new(codec().serialize(&item)?);
        let ciphertext = crypto::protect(&plaintext)?;
        self.connection.execute(
            "UPDATE history SET ciphertext = ? WHERE id = ?",
            params![ciphertext, id],
        )?;
        self.search_cache.get_mut().remove(id);
        Ok(())
    }

    pub fn toggle_pin(&mut self, id: i64) -> StoreResult<()> {
        self.connection
            .execute("UPDATE history SET pinned = NOT pinned WHERE id = ?", [id])?;
        Ok(())
    }

    pub fn remove(&mut self, id: i64) -> StoreResult<()> {
        self.connection
            .execute("DELETE FROM history WHERE id = ?", [id])?;
        self.search_cache.get_mut().remove(id);
        Ok(())
    }

    pub fn clear(&mut self, preserve_pins: bool) -> StoreResult<()> {
        self.connection.execute(
            "DELETE FROM history WHERE pinned = 0 OR ? = 0",
            [preserve_pins],
        )?;
        self.connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        self.clear_cache();
        Ok(())
    }

    pub fn prune(&mut self, limits: Limits, now: i64) -> StoreResult<()> {
        let tx = self.connection.transaction()?;
        prune_age_and_count(
            &tx,
            Limits {
                count: limits.count.saturating_add(1),
                ..limits
            },
            now,
        )?;
        let _ = reserve_budget(&tx, limits.bytes, 0)?;
        tx.commit()?;
        self.clear_cache();
        Ok(())
    }

    pub fn clear_cache(&self) {
        *self.search_cache.borrow_mut() = SearchCache::default();
    }
}

fn text_matches(value: Option<&str>, query: &str) -> bool {
    value.is_some_and(|text| text.to_lowercase().contains(query))
}

fn decode(ciphertext: &[u8]) -> StoreResult<StoredItem> {
    let plaintext = crypto::unprotect(ciphertext)?;
    Ok(codec().deserialize(&plaintext)?)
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
    fn search_pages_past_nonmatching_encrypted_rows() -> StoreResult<()> {
        let directory = tempfile::tempdir()?;
        let mut store = Store::open(&directory.path().join("pages.sqlite3"))?;
        let limits = Limits::default();
        let start = now();
        store.record(item("oldest test match"), limits, start)?;
        for index in 1..=257 {
            store.record(
                item(&format!("synthetic row {index}")),
                limits,
                start + index,
            )?;
        }
        let (first, offset) = store.search(0, "All", "oldest test match")?;
        assert!(first.is_empty());
        let (next, end) = store.search(offset.expect("cursor"), "All", "oldest test match")?;
        assert_eq!(next.len(), 1);
        assert_eq!(end, None);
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
