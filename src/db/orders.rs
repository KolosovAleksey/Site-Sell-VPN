use chrono::{DateTime, Months, Utc};
use rusqlite::{OptionalExtension, params};

use crate::{
    error::AppError,
    models::{NewOrder, Order, OrderStatus, Stats, TariffStat},
    services::ids,
};

use super::{Db, rows};

const ORDER_SELECT: &str = "o.id, o.key, o.tariff_id, t.name, t.slug, t.category, t.months,
     o.customer_name, o.email, o.telegram, o.payment_method, p.code,
     o.subtotal_rub, o.discount_rub, o.subtotal_rub - o.discount_rub AS total_rub,
     o.status, o.token,
     o.created_at, o.paid_at, o.expires_at";
const ORDER_FROM: &str = "FROM orders o
     JOIN tariffs t ON t.id = o.tariff_id
     LEFT JOIN promos p ON p.id = o.promo_id";

impl Db {
    pub async fn create_order(&self, order: NewOrder) -> Result<Order, AppError> {
        let created_at = Utc::now().to_rfc3339();

        for _ in 0..5 {
            let key = ids::order_key();
            let lookup_key = key.clone();
            let token = ids::hex_token(24);
            let NewOrder {
                tariff_id,
                customer_name,
                email,
                telegram,
                payment_method,
                promo_id,
                subtotal_rub,
                discount_rub,
            } = order.clone();
            let created_at = created_at.clone();

            let inserted = self
                .conn
                .call(move |conn| {
                    let changed = conn.execute(
                        "INSERT INTO orders (
                            key, tariff_id, customer_name, email, telegram, payment_method,
                            promo_id, subtotal_rub, discount_rub, status, token, created_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', ?10, ?11)
                         ON CONFLICT DO NOTHING",
                        params![
                            key,
                            tariff_id,
                            customer_name,
                            email,
                            telegram,
                            payment_method,
                            promo_id,
                            subtotal_rub,
                            discount_rub,
                            token,
                            created_at,
                        ],
                    )?;
                    Ok(changed == 1)
                })
                .await?;

            if inserted {
                return self
                    .order_by_key(lookup_key)
                    .await?
                    .ok_or_else(|| AppError::Internal("Заказ создан, но не найден".to_owned()));
            }
        }

        Err(AppError::Internal(
            "Не удалось создать заказ. Попробуйте ещё раз.".to_owned(),
        ))
    }

    pub async fn order_by_key(&self, key: String) -> Result<Option<Order>, AppError> {
        self.order_by("o.key", key).await
    }

    pub async fn order_by_token(&self, token: String) -> Result<Option<Order>, AppError> {
        self.order_by("o.token", token).await
    }

    async fn order_by(&self, column: &str, value: String) -> Result<Option<Order>, AppError> {
        let sql = format!("SELECT {ORDER_SELECT} {ORDER_FROM} WHERE {column} = ?1");
        let order = self
            .conn
            .call(move |conn| {
                conn.query_row(&sql, params![value], rows::order_from_row)
                    .optional()
            })
            .await?;
        Ok(order)
    }

    pub async fn list_orders(
        &self,
        status: Option<OrderStatus>,
        limit: i64,
    ) -> Result<Vec<Order>, AppError> {
        let status = status.map(|status| status.as_str());
        let orders = self
            .conn
            .call(move |conn| {
                let sql = format!(
                    "SELECT {ORDER_SELECT} {ORDER_FROM}
                     WHERE (?1 IS NULL OR o.status = ?1)
                     ORDER BY o.id DESC LIMIT ?2"
                );
                let mut statement = conn.prepare(&sql)?;
                let rows = statement.query_map(params![status, limit], rows::order_from_row)?;
                rows.collect::<rusqlite::Result<Vec<Order>>>()
            })
            .await?;
        Ok(orders)
    }

    pub async fn pay_order(&self, key: String) -> Result<Option<Order>, AppError> {
        let lookup_key = key.clone();
        let now = Utc::now();
        self.conn
            .call(move |conn| {
                let found = conn
                    .query_row(
                        "SELECT o.id, t.months, o.status FROM orders o
                         JOIN tariffs t ON t.id = o.tariff_id WHERE o.key = ?1",
                        params![key],
                        |row| {
                            Ok((
                                row.get::<_, i64>(0)?,
                                row.get::<_, i64>(1)?,
                                row.get::<_, String>(2)?,
                            ))
                        },
                    )
                    .optional()?;

                if let Some((id, months, status)) = found
                    && status == OrderStatus::Pending.as_str()
                {
                    let expires = add_months(now, months);
                    conn.execute(
                        "UPDATE orders SET status = 'active', paid_at = ?2, expires_at = ?3 WHERE id = ?1",
                        params![id, now.to_rfc3339(), expires.to_rfc3339()],
                    )?;
                }
                Ok(())
            })
            .await?;

        self.order_by_key(lookup_key).await
    }

    pub async fn set_order_status(&self, id: i64, status: OrderStatus) -> Result<bool, AppError> {
        let now = Utc::now();
        let changed = self
            .conn
            .call(move |conn| {
                if status == OrderStatus::Active {
                    let months: Option<i64> = conn
                        .query_row(
                            "SELECT t.months FROM orders o
                             JOIN tariffs t ON t.id = o.tariff_id WHERE o.id = ?1",
                            params![id],
                            |row| row.get(0),
                        )
                        .optional()?;
                    let Some(months) = months else {
                        return Ok(0);
                    };
                    let expires = add_months(now, months);
                    conn.execute(
                        "UPDATE orders
                         SET status = ?2, paid_at = COALESCE(paid_at, ?3),
                             expires_at = COALESCE(expires_at, ?4)
                         WHERE id = ?1",
                        params![id, status.as_str(), now.to_rfc3339(), expires.to_rfc3339()],
                    )
                } else {
                    conn.execute(
                        "UPDATE orders SET status = ?2 WHERE id = ?1",
                        params![id, status.as_str()],
                    )
                }
            })
            .await?;
        Ok(changed > 0)
    }

    pub async fn stats(&self) -> Result<Stats, AppError> {
        let (totals, by_tariff) = self
            .conn
            .call(|conn| {
                let totals: (i64, i64, i64, i64, i64) = conn.query_row(
                    "SELECT COUNT(*),
                            COALESCE(SUM(status = 'active'), 0),
                            COALESCE(SUM(status = 'pending'), 0),
                            COALESCE(SUM(status = 'cancelled'), 0),
                            COALESCE(SUM(CASE WHEN status = 'active' THEN subtotal_rub - discount_rub ELSE 0 END), 0)
                     FROM orders",
                    [],
                    |row| {
                        Ok((
                            row.get(0)?,
                            row.get(1)?,
                            row.get(2)?,
                            row.get(3)?,
                            row.get(4)?,
                        ))
                    },
                )?;

                let mut statement = conn.prepare(
                    "SELECT t.name, COUNT(o.id), COALESCE(SUM(o.subtotal_rub - o.discount_rub), 0)
                     FROM tariffs t
                     LEFT JOIN orders o ON o.tariff_id = t.id AND o.status = 'active'
                     GROUP BY t.id ORDER BY 3 DESC, t.sort_order",
                )?;
                let by_tariff = statement
                    .query_map([], |row| {
                        Ok(TariffStat {
                            name: row.get(0)?,
                            orders: row.get(1)?,
                            revenue_rub: row.get(2)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<TariffStat>>>()?;

                Ok((totals, by_tariff))
            })
            .await?;

        let (total, active, pending, cancelled, revenue) = totals;
        let conversion = if total > 0 {
            (active * 100 / total) as u8
        } else {
            0
        };

        Ok(Stats {
            total_orders: total,
            active_orders: active,
            pending_orders: pending,
            cancelled_orders: cancelled,
            revenue_rub: revenue,
            conversion,
            by_tariff,
        })
    }
}

fn add_months(now: DateTime<Utc>, months: i64) -> DateTime<Utc> {
    let months = u32::try_from(months).unwrap_or(1).max(1);
    now.checked_add_months(Months::new(months)).unwrap_or(now)
}
