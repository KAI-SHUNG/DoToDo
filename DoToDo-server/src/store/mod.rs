pub mod channels;
pub mod idempotency;
pub mod items;
pub mod notifications;
pub mod sessions;
pub mod settings;

use crate::error::AppError;
use sqlx::{
    Sqlite, SqlitePool, Transaction,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
};
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

#[derive(Clone)]
pub struct SqliteStore {
    pub pool: SqlitePool,
}

impl SqliteStore {
    pub async fn connect_file(path: &Path) -> Result<Self, AppError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::Internal(e.to_string()))?;
        }
        let url = format!("sqlite://{}", path.to_string_lossy().replace('\\', "/"));
        Self::connect_url(&url).await
    }

    pub async fn connect_memory() -> Result<Self, AppError> {
        Self::connect_url("sqlite::memory:").await
    }

    async fn connect_url(url: &str) -> Result<Self, AppError> {
        let opts = SqliteConnectOptions::from_str(url)
            .map_err(|e| AppError::Internal(e.to_string()))?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));

        let max_conns = if url == "sqlite::memory:" { 1 } else { 8 };
        let pool = SqlitePoolOptions::new()
            .max_connections(max_conns)
            .connect_with(opts)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        Ok(Self { pool })
    }

    pub async fn migrate(&self) -> Result<(), AppError> {
        const INIT_SQL: &str = include_str!("../../migrations/0001_init.sql");
        const FTS_SQL: &str = include_str!("../../migrations/0002_fts.sql");
        sqlx::raw_sql(INIT_SQL)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("migration 0001 failed: {e}")))?;
        sqlx::raw_sql(FTS_SQL)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("migration 0002 failed: {e}")))?;
        Ok(())
    }

    pub async fn ping(&self) -> Result<(), AppError> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    pub async fn get_kv_i64(&self, key: &str) -> Result<i64, AppError> {
        let val: String = sqlx::query_scalar("SELECT value FROM kv WHERE key = ?")
            .bind(key)
            .fetch_one(&self.pool)
            .await?;
        val.parse::<i64>()
            .map_err(|e| AppError::Internal(format!("invalid kv int {key}: {e}")))
    }

    pub async fn current_rev(&self) -> Result<u64, AppError> {
        Ok(self.get_kv_i64("current_rev").await?.max(0) as u64)
    }

    pub async fn min_available_rev(&self) -> Result<u64, AppError> {
        Ok(self.get_kv_i64("min_available_rev").await?.max(0) as u64)
    }

    pub async fn password_epoch(&self) -> Result<i64, AppError> {
        self.get_kv_i64("password_epoch").await
    }

    pub async fn bump_password_epoch(&self) -> Result<i64, AppError> {
        let next: String = sqlx::query_scalar(
            "UPDATE kv SET value = CAST(CAST(value AS INTEGER) + 1 AS TEXT) \
             WHERE key = 'password_epoch' RETURNING value",
        )
        .fetch_one(&self.pool)
        .await?;
        next.parse::<i64>()
            .map_err(|e| AppError::Internal(e.to_string()))
    }

    pub(crate) async fn next_rev_tx(tx: &mut Transaction<'_, Sqlite>) -> Result<u64, AppError> {
        let next: String = sqlx::query_scalar(
            "UPDATE kv SET value = CAST(CAST(value AS INTEGER) + 1 AS TEXT) \
             WHERE key = 'current_rev' RETURNING value",
        )
        .fetch_one(&mut **tx)
        .await?;
        let n: u64 = next
            .parse()
            .map_err(|e| AppError::Internal(format!("invalid rev: {e}")))?;
        Ok(n)
    }
}
