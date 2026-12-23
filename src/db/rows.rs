use chrono::{DateTime, Utc};
use rusqlite::Row;

use crate::models::{Category, Order, OrderStatus, Promo, PromoKind, Tariff, WhitelistEntry};

pub(super) fn tariff_from_row(row: &Row<'_>) -> rusqlite::Result<Tariff> {
    let category: String = row.get(3)?;
    let category = Category::parse(&category).ok_or_else(|| invalid_enum(3, "категория тарифа"))?;

    Ok(Tariff {
        id: row.get(0)?,
        slug: row.get(1)?,
        name: row.get(2)?,
        category,
        description: row.get(4)?,
        months: row.get(5)?,
        devices: row.get(6)?,
        price_rub: row.get(7)?,
        old_price_rub: row.get(8)?,
        badge: row.get(9)?,
        features: Vec::new(),
        sort_order: row.get(10)?,
        is_active: row.get::<_, i64>(11)? != 0,
    })
}

pub(super) fn append_tariff_row(tariffs: &mut Vec<Tariff>, row: &Row<'_>) -> rusqlite::Result<()> {
    let id: i64 = row.get(0)?;
    if tariffs.last().is_none_or(|tariff| tariff.id != id) {
        tariffs.push(tariff_from_row(row)?);
    }
    if let Some(feature) = row.get::<_, Option<String>>(12)? {
        tariffs
            .last_mut()
            .expect("строка тарифа должна быть добавлена")
            .features
            .push(feature);
    }
    Ok(())
}

pub(super) fn order_from_row(row: &Row<'_>) -> rusqlite::Result<Order> {
    let category: String = row.get(5)?;
    let category = Category::parse(&category).ok_or_else(|| invalid_enum(5, "категория тарифа"))?;
    let status: String = row.get(15)?;
    let status = OrderStatus::parse(&status).ok_or_else(|| invalid_enum(15, "статус заказа"))?;

    Ok(Order {
        id: row.get(0)?,
        key: row.get(1)?,
        tariff_id: row.get(2)?,
        tariff_name: row.get(3)?,
        tariff_slug: row.get(4)?,
        tariff_category: category,
        months: row.get(6)?,
        customer_name: row.get(7)?,
        email: row.get(8)?,
        telegram: row.get(9)?,
        payment_method: row.get(10)?,
        promo_code: row.get(11)?,
        subtotal_rub: row.get(12)?,
        discount_rub: row.get(13)?,
        total_rub: row.get(14)?,
        status,
        token: row.get(16)?,
        created_at: parse_datetime(&row.get::<_, String>(17)?, 17)?,
        paid_at: parse_optional_datetime(row.get(18)?, 18)?,
        expires_at: parse_optional_datetime(row.get(19)?, 19)?,
    })
}

pub(super) fn promo_from_row(row: &Row<'_>) -> rusqlite::Result<Promo> {
    let kind: String = row.get(2)?;
    let kind = PromoKind::parse(&kind).ok_or_else(|| invalid_enum(2, "тип промокода"))?;
    Ok(Promo {
        id: row.get(0)?,
        code: row.get(1)?,
        kind,
        value: row.get(3)?,
        is_active: row.get::<_, i64>(4)? != 0,
    })
}

pub(super) fn whitelist_from_row(row: &Row<'_>) -> rusqlite::Result<WhitelistEntry> {
    Ok(WhitelistEntry {
        id: row.get(0)?,
        domain: row.get(1)?,
        category: row.get(2)?,
        comment: row.get(3)?,
        updated_at: parse_datetime(&row.get::<_, String>(4)?, 4)?,
    })
}

fn parse_datetime(value: &str, index: usize) -> rusqlite::Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|datetime| datetime.with_timezone(&Utc))
        .map_err(|error| conversion_error(error, index))
}

pub(super) fn parse_optional_datetime(
    value: Option<String>,
    index: usize,
) -> rusqlite::Result<Option<DateTime<Utc>>> {
    value.map(|value| parse_datetime(&value, index)).transpose()
}

fn invalid_enum(index: usize, field: &str) -> rusqlite::Error {
    conversion_error(
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("неизвестное значение поля {field}"),
        ),
        index,
    )
}

fn conversion_error(
    error: impl std::error::Error + Send + Sync + 'static,
    index: usize,
) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(index, rusqlite::types::Type::Text, Box::new(error))
}
