//! The SQLite database: WAL mode, migrations at start-up, and helpers for the columns every table shares.

use std::time::Duration;

use jiff::Timestamp;
use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

pub type Db = SqlitePool;

pub async fn open(path: &std::path::Path) -> anyhow::Result<Db> {
    let opts = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(8)
        .connect_with(opts)
        .await
        .map_err(|e| anyhow::anyhow!("opening {}: {e}", path.display()))?;
    sqlx::migrate!("./migrations").run(&pool).await?;
    Ok(pool)
}

/// An in-memory database for tests, migrated.
#[cfg(test)]
pub async fn memory() -> Db {
    let opts = <SqliteConnectOptions as std::str::FromStr>::from_str("sqlite::memory:").unwrap().foreign_keys(true);
    // One connection: every connection to :memory: is its own database.
    let pool = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await.unwrap();
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();
    pool
}

/// A transaction that writes: `BEGIN IMMEDIATE` takes the write lock up front, so a busy database is waited for
/// (busy_timeout). A plain deferred `BEGIN` that reads first and then writes fails at once with SQLITE_BUSY_SNAPSHOT
/// (517) when another connection committed in between, which busy_timeout never retries (30 Nov 2026: `report set`
/// answered "internal error" while the runner wrote).
pub async fn write_tx(db: &Db) -> sqlx::Result<sqlx::Transaction<'static, sqlx::Sqlite>> {
    db.begin_with("BEGIN IMMEDIATE").await
}

pub fn now_ms() -> i64 {
    Timestamp::now().as_millisecond()
}

pub fn ts(ms: i64) -> Timestamp {
    Timestamp::from_millisecond(ms).unwrap_or(Timestamp::UNIX_EPOCH)
}

pub fn ts_opt(ms: Option<i64>) -> Option<Timestamp> {
    ms.map(ts)
}

/// A serde enum's snake_case name, for TEXT columns.
pub fn enum_str<T: serde::Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(serde_json::Value::String(s)) => s,
        other => panic!("enum_str on a value that isn't a unit variant: {other:?}"),
    }
}

/// The reverse of [`enum_str`]. A value the code doesn't know is a corrupt row, reported as an error.
pub fn parse_enum<T: serde::de::DeserializeOwned>(s: &str) -> anyhow::Result<T> {
    serde_json::from_value(serde_json::Value::String(s.to_string()))
        .map_err(|e| anyhow::anyhow!("unknown value {s:?} in the database: {e}"))
}

pub fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("serialising a quietdeck type")
}

pub fn from_json<T: serde::de::DeserializeOwned>(s: &str) -> anyhow::Result<T> {
    serde_json::from_str(s).map_err(|e| anyhow::anyhow!("corrupt JSON in the database: {e}"))
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn a_path_with_spaces_and_a_question_mark_opens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("my data?/deck.db");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        super::open(&path).await.unwrap();
        assert!(path.exists());
    }
}

#[cfg(test)]
mod write_tx_tests {
    use super::*;

    #[tokio::test]
    async fn a_write_transaction_that_reads_first_waits_instead_of_failing() {
        let dir = tempfile::tempdir().unwrap();
        let db = open(&dir.path().join("t.db")).await.unwrap();
        sqlx::query("CREATE TABLE t (n INTEGER)").execute(&db).await.unwrap();
        let mut tx = write_tx(&db).await.unwrap();
        let _: Vec<(i64,)> = sqlx::query_as("SELECT n FROM t").fetch_all(&mut *tx).await.unwrap();
        // Another connection writes meanwhile: it waits for the lock instead of slipping in between.
        let other = tokio::spawn({
            let db = db.clone();
            async move { sqlx::query("INSERT INTO t (n) VALUES (2)").execute(&db).await }
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        sqlx::query("INSERT INTO t (n) VALUES (1)").execute(&mut *tx).await.expect("no SQLITE_BUSY_SNAPSHOT");
        tx.commit().await.unwrap();
        other.await.unwrap().unwrap();
        let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM t").fetch_one(&db).await.unwrap();
        assert_eq!(n, 2);
    }
}
