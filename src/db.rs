mod catalog;
mod migrations;
mod orders;
mod rows;
mod seed;
mod whitelist;

use std::{path::Path, sync::Arc};

use tokio_rusqlite::Connection;

use crate::error::AppError;

#[derive(Clone)]
pub struct Db {
    conn: Arc<Connection>,
}

impl Db {
    pub async fn open(path: impl AsRef<Path>) -> Result<Self, AppError> {
        let conn = Connection::open(path)
            .await
            .map_err(tokio_rusqlite::Error::from)?;
        Self::init(conn).await
    }

    pub async fn open_in_memory() -> Result<Self, AppError> {
        let conn = Connection::open_in_memory()
            .await
            .map_err(tokio_rusqlite::Error::from)?;
        Self::init(conn).await
    }

    async fn init(conn: Connection) -> Result<Self, AppError> {
        conn.call(|connection| {
            connection.execute_batch(
                "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;",
            )
        })
        .await?;

        let db = Self {
            conn: Arc::new(conn),
        };
        db.migrate().await?;
        db.seed().await?;
        Ok(db)
    }

    async fn migrate(&self) -> Result<(), AppError> {
        self.conn.call(migrations::migrate).await?;
        Ok(())
    }

    async fn seed(&self) -> Result<(), AppError> {
        self.conn.call(seed::seed).await?;
        Ok(())
    }

    pub async fn ping(&self) -> Result<(), AppError> {
        self.conn
            .call(|connection| connection.query_row("SELECT 1", [], |row| row.get::<_, i64>(0)))
            .await?;
        Ok(())
    }
}
