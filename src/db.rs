use std::str::FromStr;
use std::time::Duration;

use sqlx::SqlitePool;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

use crate::error::AppError;

pub async fn connect(database_url: &str, max_connections: u32) -> Result<SqlitePool, AppError> {
    let options = SqliteConnectOptions::from_str(database_url)
        .map_err(|_| AppError::internal())?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_secs(5));
    SqlitePoolOptions::new()
        .max_connections(max_connections)
        .acquire_timeout(Duration::from_secs(8))
        .connect_with(options)
        .await
        .map_err(AppError::from)
}

pub async fn migrate(pool: &SqlitePool) -> Result<(), AppError> {
    let migrator = sqlx::migrate!("./migrations");
    let mut tx = pool.begin_with("BEGIN IMMEDIATE").await?;
    if schema_present(&mut tx).await? {
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS _sqlx_migrations (
                version BIGINT PRIMARY KEY,
                description TEXT NOT NULL,
                installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                success BOOLEAN NOT NULL,
                checksum BLOB NOT NULL,
                execution_time BIGINT NOT NULL
            )",
        )
        .execute(&mut *tx)
        .await?;
        for migration in migrator
            .migrations
            .iter()
            .filter(|migration| migration.version == 1)
        {
            sqlx::query(
                "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time)
                 VALUES (?, ?, 1, ?, 0)
                 ON CONFLICT(version) DO NOTHING",
            )
            .bind(migration.version)
            .bind(migration.description.as_ref())
            .bind(migration.checksum.as_ref())
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    migrator.run(pool).await.map_err(|error| {
        tracing::error!(%error, "migration failed");
        AppError::internal()
    })
}

async fn schema_present(conn: &mut sqlx::SqliteConnection) -> Result<bool, AppError> {
    for table in [
        "sentence",
        "jmdict_entry",
        "jmdict_term",
        "kanjidict_entry",
        "wiktionary_entry",
        "wiktionary_term",
    ] {
        let found: Option<i64> = sqlx::query_scalar(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ? LIMIT 1",
        )
        .bind(table)
        .fetch_optional(&mut *conn)
        .await?;
        if found.is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}

pub async fn seed_if_empty(pool: &SqlitePool) -> Result<bool, AppError> {
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sentence")
        .fetch_one(pool)
        .await?;
    if count > 0 {
        return Ok(false);
    }
    sqlx::raw_sql(include_str!("../data/seed_dev.sql"))
        .execute(pool)
        .await?;
    Ok(true)
}
