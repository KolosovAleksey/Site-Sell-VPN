use rusqlite::{OptionalExtension, params};

use crate::models::{Category, Promo, Tariff};

use super::{Db, rows};

const TARIFF_SELECT: &str =
    "t.id, t.slug, t.name, t.category, t.description, t.months, t.devices, t.price_rub,
     t.old_price_rub, t.badge, t.sort_order, t.is_active, tf.feature";
const TARIFF_FROM: &str = "FROM tariffs t LEFT JOIN tariff_features tf ON tf.tariff_id = t.id";

impl Db {
    pub async fn list_tariffs(
        &self,
        category: Option<Category>,
    ) -> Result<Vec<Tariff>, crate::error::AppError> {
        let category = category.map(|category| category.as_str().to_owned());
        let tariffs = self
            .conn
            .call(move |conn| {
                let sql = format!(
                    "SELECT {TARIFF_SELECT} {TARIFF_FROM}
                     WHERE t.is_active = 1 AND (?1 IS NULL OR t.category = ?1)
                     ORDER BY t.sort_order, t.id, tf.position"
                );
                let mut statement = conn.prepare(&sql)?;
                let mut rows = statement.query(params![category])?;
                let mut tariffs = Vec::new();
                while let Some(row) = rows.next()? {
                    rows::append_tariff_row(&mut tariffs, row)?;
                }
                Ok(tariffs)
            })
            .await?;
        Ok(tariffs)
    }

    pub async fn tariff_by_slug(
        &self,
        slug: String,
    ) -> Result<Option<Tariff>, crate::error::AppError> {
        let tariff = self
            .conn
            .call(move |conn| {
                let sql = format!(
                    "SELECT {TARIFF_SELECT} {TARIFF_FROM}
                     WHERE t.slug = ?1 AND t.is_active = 1
                     ORDER BY tf.position"
                );
                let mut statement = conn.prepare(&sql)?;
                let mut rows = statement.query(params![slug])?;
                let mut tariffs = Vec::new();
                while let Some(row) = rows.next()? {
                    rows::append_tariff_row(&mut tariffs, row)?;
                }
                Ok(tariffs.pop())
            })
            .await?;
        Ok(tariff)
    }

    pub async fn promo_by_code(
        &self,
        code: String,
    ) -> Result<Option<Promo>, crate::error::AppError> {
        let promo = self
            .conn
            .call(move |conn| {
                conn.query_row(
                    "SELECT id, code, kind, value, is_active
                     FROM promos WHERE code = ?1 AND is_active = 1",
                    params![code],
                    rows::promo_from_row,
                )
                .optional()
            })
            .await?;
        Ok(promo)
    }
}
