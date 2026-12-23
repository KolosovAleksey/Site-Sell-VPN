use chrono::Utc;
use rusqlite::{OptionalExtension, params};

use crate::{
    error::AppError,
    models::{WhitelistEntry, WhitelistMeta},
};

use super::{Db, rows};

impl Db {
    pub async fn list_whitelist(&self) -> Result<Vec<WhitelistEntry>, AppError> {
        let entries = self
            .conn
            .call(|conn| {
                let mut statement = conn.prepare(
                    "SELECT e.id, e.domain, c.name, e.comment, e.updated_at
                     FROM whitelist_entries e
                     JOIN whitelist_categories c ON c.id = e.category_id
                     WHERE e.is_active = 1
                     ORDER BY c.name, e.domain",
                )?;
                let rows = statement.query_map([], rows::whitelist_from_row)?;
                rows.collect::<rusqlite::Result<Vec<WhitelistEntry>>>()
            })
            .await?;
        Ok(entries)
    }

    pub async fn whitelist_meta(&self) -> Result<WhitelistMeta, AppError> {
        let meta = self
            .conn
            .call(|conn| {
                conn.query_row(
                    "SELECT COUNT(*), MAX(updated_at)
                     FROM whitelist_entries WHERE is_active = 1",
                    [],
                    |row| {
                        Ok(WhitelistMeta {
                            count: row.get(0)?,
                            updated_at: super::rows::parse_optional_datetime(row.get(1)?, 1)?,
                        })
                    },
                )
            })
            .await?;
        Ok(meta)
    }

    pub async fn add_whitelist_entry(
        &self,
        domain: String,
        category: String,
        comment: Option<String>,
    ) -> Result<bool, AppError> {
        let now = Utc::now().to_rfc3339();
        let changed = self
            .conn
            .call(move |conn| {
                let tx = conn.transaction()?;
                tx.execute(
                    "INSERT INTO whitelist_categories (name) VALUES (?1)
                     ON CONFLICT(name) DO NOTHING",
                    params![category],
                )?;
                let category_id: i64 = tx.query_row(
                    "SELECT id FROM whitelist_categories WHERE name = ?1",
                    params![category],
                    |row| row.get(0),
                )?;
                let changed = tx.execute(
                    "INSERT INTO whitelist_entries (domain, category_id, comment, updated_at)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(domain) DO UPDATE SET
                         category_id = excluded.category_id,
                         comment = excluded.comment,
                         updated_at = excluded.updated_at,
                         is_active = 1",
                    params![domain, category_id, comment, now],
                )?;
                tx.commit()?;
                Ok(changed)
            })
            .await?;
        Ok(changed > 0)
    }

    pub async fn delete_whitelist_entry(&self, id: i64) -> Result<bool, AppError> {
        let changed = self
            .conn
            .call(move |conn| {
                let tx = conn.transaction()?;
                let category_id: Option<i64> = tx
                    .query_row(
                        "SELECT category_id FROM whitelist_entries WHERE id = ?1",
                        params![id],
                        |row| row.get(0),
                    )
                    .optional()?;
                let Some(category_id) = category_id else {
                    tx.commit()?;
                    return Ok(false);
                };

                let deleted =
                    tx.execute("DELETE FROM whitelist_entries WHERE id = ?1", params![id])?;
                tx.execute(
                    "DELETE FROM whitelist_categories
                     WHERE id = ?1
                       AND NOT EXISTS (
                           SELECT 1 FROM whitelist_entries WHERE category_id = ?1
                       )",
                    params![category_id],
                )?;
                tx.commit()?;
                Ok(deleted > 0)
            })
            .await?;
        Ok(changed)
    }
}
