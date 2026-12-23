use rusqlite::{Connection, params};

const CURRENT_VERSION: i64 = 2;

#[cfg(test)]
const V1_SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS tariffs (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    slug          TEXT    NOT NULL UNIQUE,
    name          TEXT    NOT NULL,
    category      TEXT    NOT NULL,
    description   TEXT    NOT NULL,
    months        INTEGER NOT NULL,
    devices       INTEGER NOT NULL DEFAULT 1,
    price_rub     INTEGER NOT NULL,
    old_price_rub INTEGER,
    badge         TEXT,
    features      TEXT    NOT NULL DEFAULT '[]',
    sort_order    INTEGER NOT NULL DEFAULT 0,
    is_active     INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS promos (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    code      TEXT    NOT NULL UNIQUE,
    kind      TEXT    NOT NULL,
    value     INTEGER NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS orders (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    key            TEXT    NOT NULL UNIQUE,
    tariff_id      INTEGER NOT NULL REFERENCES tariffs(id),
    customer_name  TEXT    NOT NULL,
    email          TEXT    NOT NULL,
    telegram       TEXT,
    payment_method TEXT    NOT NULL,
    promo_code     TEXT,
    subtotal_rub   INTEGER NOT NULL,
    discount_rub   INTEGER NOT NULL DEFAULT 0,
    total_rub      INTEGER NOT NULL,
    status         TEXT    NOT NULL DEFAULT 'pending',
    token          TEXT    NOT NULL UNIQUE,
    created_at     TEXT    NOT NULL,
    paid_at        TEXT,
    expires_at     TEXT
);

CREATE INDEX IF NOT EXISTS idx_orders_status ON orders(status);
CREATE INDEX IF NOT EXISTS idx_orders_created_at ON orders(created_at DESC);

CREATE TABLE IF NOT EXISTS whitelist_entries (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    domain     TEXT    NOT NULL UNIQUE,
    category   TEXT    NOT NULL,
    comment    TEXT,
    is_active  INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT    NOT NULL
);
"#;

fn create_tables(conn: &Connection, suffix: &str) -> rusqlite::Result<()> {
    let schema = format!(
        r#"
CREATE TABLE tariffs{suffix} (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    slug          TEXT    NOT NULL UNIQUE,
    name          TEXT    NOT NULL,
    category      TEXT    NOT NULL CHECK (category IN ('vpn', 'whitelist', 'combo')),
    description   TEXT    NOT NULL,
    months        INTEGER NOT NULL CHECK (months > 0),
    devices       INTEGER NOT NULL DEFAULT 1 CHECK (devices >= 0),
    price_rub     INTEGER NOT NULL CHECK (price_rub >= 0),
    old_price_rub INTEGER CHECK (old_price_rub IS NULL OR old_price_rub >= price_rub),
    badge         TEXT,
    sort_order    INTEGER NOT NULL DEFAULT 0,
    is_active     INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1))
);

CREATE TABLE promos{suffix} (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    code      TEXT    NOT NULL COLLATE NOCASE UNIQUE,
    kind      TEXT    NOT NULL CHECK (kind IN ('percent', 'fixed')),
    value     INTEGER NOT NULL,
    is_active INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    CHECK (
        (kind = 'percent' AND value BETWEEN 0 AND 100) OR
        (kind = 'fixed' AND value >= 0)
    )
);

CREATE TABLE whitelist_categories{suffix} (
    id   INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT    NOT NULL UNIQUE
);

CREATE TABLE orders{suffix} (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    key            TEXT    NOT NULL UNIQUE,
    tariff_id      INTEGER NOT NULL REFERENCES tariffs{suffix}(id) ON DELETE RESTRICT,
    customer_name  TEXT    NOT NULL,
    email          TEXT    NOT NULL,
    telegram       TEXT,
    payment_method TEXT    NOT NULL CHECK (payment_method IN ('sbp', 'card', 'crypto')),
    promo_id       INTEGER REFERENCES promos{suffix}(id) ON DELETE RESTRICT,
    subtotal_rub   INTEGER NOT NULL CHECK (subtotal_rub >= 0),
    discount_rub   INTEGER NOT NULL DEFAULT 0 CHECK (discount_rub >= 0 AND discount_rub <= subtotal_rub),
    status         TEXT    NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'active', 'cancelled')),
    token          TEXT    NOT NULL UNIQUE,
    created_at     TEXT    NOT NULL,
    paid_at        TEXT,
    expires_at     TEXT
);

CREATE TABLE whitelist_entries{suffix} (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    domain      TEXT    NOT NULL COLLATE NOCASE UNIQUE,
    category_id INTEGER NOT NULL REFERENCES whitelist_categories{suffix}(id) ON DELETE RESTRICT,
    comment     TEXT,
    is_active   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    updated_at  TEXT    NOT NULL
);

CREATE TABLE tariff_features{suffix} (
    tariff_id INTEGER NOT NULL REFERENCES tariffs{suffix}(id) ON DELETE CASCADE,
    position  INTEGER NOT NULL CHECK (position >= 0),
    feature   TEXT    NOT NULL,
    PRIMARY KEY (tariff_id, position),
    UNIQUE (tariff_id, feature)
) WITHOUT ROWID;
"#
    );
    conn.execute_batch(&schema)
}

fn create_indexes(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        r#"
CREATE INDEX idx_tariffs_catalog ON tariffs(is_active, category, sort_order, id);
CREATE INDEX idx_orders_status_id ON orders(status, id DESC);
CREATE INDEX idx_orders_tariff_status ON orders(tariff_id, status);
CREATE INDEX idx_orders_promo_id ON orders(promo_id);
CREATE INDEX idx_whitelist_active_category_domain
    ON whitelist_entries(is_active, category_id, domain);
"#,
    )
}

pub(super) fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;

    match version {
        0 => {
            let has_legacy_schema: bool = conn.query_row(
                "SELECT EXISTS(
                     SELECT 1 FROM sqlite_master
                     WHERE type = 'table' AND name = 'tariffs'
                 )",
                [],
                |row| row.get(0),
            )?;
            if has_legacy_schema {
                return migrate_legacy(conn);
            }

            let tx = conn.transaction()?;
            create_tables(&tx, "")?;
            create_indexes(&tx)?;
            tx.pragma_update(None, "user_version", CURRENT_VERSION)?;
            tx.commit()
        }
        1 => migrate_legacy(conn),
        CURRENT_VERSION => Ok(()),
        _ => Err(rusqlite::Error::InvalidQuery),
    }
}

fn migrate_legacy(conn: &mut Connection) -> rusqlite::Result<()> {
    conn.pragma_update(None, "foreign_keys", false)?;
    let migration = migrate_v1_to_v2(conn);
    let foreign_keys = conn.pragma_update(None, "foreign_keys", true);
    migration?;
    foreign_keys?;
    ensure_no_foreign_key_violations(conn)
}

fn migrate_v1_to_v2(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    let legacy_sequences = {
        let mut statement = tx.prepare(
            "SELECT name, seq FROM sqlite_sequence
             WHERE name IN ('tariffs', 'promos', 'orders', 'whitelist_entries')",
        )?;
        statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    let legacy_features = {
        let mut statement = tx.prepare("SELECT id, features FROM tariffs ORDER BY id")?;
        statement
            .query_map([], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };

    let invalid_total: bool = tx.query_row(
        "SELECT EXISTS(
             SELECT 1 FROM orders
             WHERE total_rub != subtotal_rub - discount_rub
                OR subtotal_rub < 0
                OR discount_rub < 0
                OR discount_rub > subtotal_rub
         )",
        [],
        |row| row.get(0),
    )?;
    if invalid_total {
        return Err(rusqlite::Error::InvalidQuery);
    }

    let orphaned_promo: bool = tx.query_row(
        "SELECT EXISTS(
             SELECT 1 FROM orders o
             LEFT JOIN promos p ON p.code COLLATE NOCASE = o.promo_code COLLATE NOCASE
             WHERE o.promo_code IS NOT NULL AND p.id IS NULL
         )",
        [],
        |row| row.get(0),
    )?;
    if orphaned_promo {
        return Err(rusqlite::Error::InvalidQuery);
    }

    create_tables(&tx, "_v2")?;
    tx.execute_batch(
        r#"
INSERT INTO tariffs_v2 (
    id, slug, name, category, description, months, devices, price_rub,
    old_price_rub, badge, sort_order, is_active
)
SELECT
    id, slug, name, category, description, months, devices, price_rub,
    old_price_rub, badge, sort_order, is_active
FROM tariffs;

INSERT INTO promos_v2 (id, code, kind, value, is_active)
SELECT id, code, kind, value, is_active FROM promos;

INSERT INTO whitelist_categories_v2 (name)
SELECT DISTINCT category FROM whitelist_entries ORDER BY category;

INSERT INTO whitelist_entries_v2 (id, domain, category_id, comment, is_active, updated_at)
SELECT e.id, e.domain, c.id, e.comment, e.is_active, e.updated_at
FROM whitelist_entries e
JOIN whitelist_categories_v2 c ON c.name = e.category;

INSERT INTO orders_v2 (
    id, key, tariff_id, customer_name, email, telegram, payment_method,
    promo_id, subtotal_rub, discount_rub, status, token, created_at, paid_at, expires_at
)
SELECT
    o.id, o.key, o.tariff_id, o.customer_name, o.email, o.telegram, o.payment_method,
    p.id, o.subtotal_rub, o.discount_rub, o.status, o.token, o.created_at, o.paid_at, o.expires_at
FROM orders o
LEFT JOIN promos_v2 p ON p.code = o.promo_code;
"#,
    )?;

    for (tariff_id, encoded_features) in legacy_features {
        let features: Vec<String> = serde_json::from_str(&encoded_features).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                1,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?;
        for (position, feature) in features.iter().enumerate() {
            tx.execute(
                "INSERT INTO tariff_features_v2 (tariff_id, position, feature) VALUES (?1, ?2, ?3)",
                params![tariff_id, position as i64, feature],
            )?;
        }
    }

    tx.execute_batch(
        r#"
DROP TABLE orders;
DROP TABLE whitelist_entries;
DROP TABLE tariffs;
DROP TABLE promos;

ALTER TABLE tariffs_v2 RENAME TO tariffs;
ALTER TABLE promos_v2 RENAME TO promos;
ALTER TABLE whitelist_categories_v2 RENAME TO whitelist_categories;
ALTER TABLE orders_v2 RENAME TO orders;
ALTER TABLE whitelist_entries_v2 RENAME TO whitelist_entries;
ALTER TABLE tariff_features_v2 RENAME TO tariff_features;
"#,
    )?;
    for (table, sequence) in legacy_sequences {
        let updated = tx.execute(
            "UPDATE sqlite_sequence SET seq = MAX(seq, ?2) WHERE name = ?1",
            params![table, sequence],
        )?;
        if updated == 0 {
            tx.execute(
                "INSERT INTO sqlite_sequence (name, seq) VALUES (?1, ?2)",
                params![table, sequence],
            )?;
        }
    }
    create_indexes(&tx)?;
    ensure_no_foreign_key_violations(&tx)?;
    tx.pragma_update(None, "user_version", CURRENT_VERSION)?;
    tx.commit()
}

fn ensure_no_foreign_key_violations(conn: &Connection) -> rusqlite::Result<()> {
    let mut statement = conn.prepare("PRAGMA foreign_key_check")?;
    let mut rows = statement.query([])?;
    if rows.next()?.is_some() {
        return Err(rusqlite::Error::InvalidQuery);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_schema_enforces_relations_and_constraints() {
        let mut conn = Connection::open_in_memory().expect("SQLite");
        conn.pragma_update(None, "foreign_keys", true)
            .expect("включить внешние ключи");
        migrate(&mut conn).expect("миграция новой базы");

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("версия схемы");
        assert_eq!(version, CURRENT_VERSION);
        let tariff_columns = table_columns(&conn, "tariffs");
        let order_columns = table_columns(&conn, "orders");
        let whitelist_columns = table_columns(&conn, "whitelist_entries");
        assert!(!tariff_columns.iter().any(|column| column == "features"));
        assert!(!order_columns.iter().any(|column| column == "promo_code"));
        assert!(!order_columns.iter().any(|column| column == "total_rub"));
        assert!(order_columns.iter().any(|column| column == "promo_id"));
        assert!(
            whitelist_columns
                .iter()
                .any(|column| column == "category_id")
        );
        assert!(!whitelist_columns.iter().any(|column| column == "category"));
        assert!(
            conn.execute(
                "INSERT INTO tariffs (slug, name, category, description, months, price_rub)
                 VALUES ('bad', 'Bad', 'unknown', 'Bad category', 1, 100)",
                [],
            )
            .is_err()
        );
    }

    #[test]
    fn unversioned_legacy_schema_is_upgraded() {
        let mut conn = Connection::open_in_memory().expect("SQLite");
        conn.execute_batch(V1_SCHEMA).expect("схема v1");
        migrate(&mut conn).expect("миграция старой базы без версии");

        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .expect("версия схемы");
        assert_eq!(version, CURRENT_VERSION);
        ensure_no_foreign_key_violations(&conn).expect("внешние ключи валидны");
    }

    #[test]
    fn v1_migration_preserves_orders_and_normalizes_features_and_categories() {
        let mut conn = Connection::open_in_memory().expect("SQLite");
        conn.execute_batch(V1_SCHEMA).expect("схема v1");
        conn.execute_batch(
            r#"
INSERT INTO tariffs (
    id, slug, name, category, description, months, devices, price_rub,
    features, sort_order, is_active
) VALUES (
    1, 'vpn-test', 'Тест', 'vpn', 'Описание', 1, 1, 100,
    '["Одна функция", "Вторая функция"]', 10, 1
);
INSERT INTO promos (id, code, kind, value, is_active)
VALUES (1, 'TEST10', 'percent', 10, 1);
INSERT INTO orders (
    id, key, tariff_id, customer_name, email, payment_method, promo_code,
    subtotal_rub, discount_rub, total_rub, status, token, created_at
) VALUES (
    1, 'LUCH-TEST-0001', 1, 'Тестовый клиент', 'test@example.org', 'sbp', 'TEST10',
    100, 10, 90, 'pending', 'test-token', '2026-12-23T10:00:00Z'
);
INSERT INTO whitelist_entries (id, domain, category, updated_at)
VALUES (1, 'example.org', 'Тестовая категория', '2026-12-23T10:00:00Z');
INSERT INTO whitelist_entries (id, domain, category, updated_at)
VALUES (50, 'deleted.example.org', 'Тестовая категория', '2026-12-23T10:00:00Z');
DELETE FROM whitelist_entries WHERE id = 50;
PRAGMA user_version = 1;
"#,
        )
        .expect("данные v1");

        conn.pragma_update(None, "foreign_keys", true)
            .expect("включить внешние ключи");
        migrate(&mut conn).expect("миграция v1 -> v2");

        let features: Vec<String> = {
            let mut statement = conn
                .prepare(
                    "SELECT feature FROM tariff_features WHERE tariff_id = 1 ORDER BY position",
                )
                .expect("запрос характеристик");
            statement
                .query_map([], |row| row.get(0))
                .expect("строки характеристик")
                .collect::<rusqlite::Result<Vec<_>>>()
                .expect("характеристики")
        };
        assert_eq!(features, ["Одна функция", "Вторая функция"]);

        let (promo_code, total): (String, i64) = conn
            .query_row(
                "SELECT p.code, o.subtotal_rub - o.discount_rub FROM orders o
                 JOIN promos p ON p.id = o.promo_id WHERE o.id = 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("перенесённый заказ");
        assert_eq!(promo_code, "TEST10");
        assert_eq!(total, 90);

        let category: String = conn
            .query_row(
                "SELECT c.name FROM whitelist_entries e
                 JOIN whitelist_categories c ON c.id = e.category_id WHERE e.id = 1",
                [],
                |row| row.get(0),
            )
            .expect("категория белого списка");
        assert_eq!(category, "Тестовая категория");
        let category_id: i64 = conn
            .query_row(
                "SELECT id FROM whitelist_categories WHERE name = ?1",
                rusqlite::params![category],
                |row| row.get(0),
            )
            .expect("id категории");
        conn.execute(
            "INSERT INTO whitelist_entries (domain, category_id, updated_at)
             VALUES ('next.example.org', ?1, '2026-12-23T10:00:00Z')",
            rusqlite::params![category_id],
        )
        .expect("новая запись после миграции");
        assert!(conn.last_insert_rowid() > 50);
        assert!(
            !table_columns(&conn, "tariffs")
                .iter()
                .any(|column| column == "features")
        );
        assert!(
            !table_columns(&conn, "orders")
                .iter()
                .any(|column| column == "promo_code")
        );
        ensure_no_foreign_key_violations(&conn).expect("внешние ключи валидны");
    }

    fn table_columns(conn: &Connection, table: &str) -> Vec<String> {
        let mut statement = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .expect("описание таблицы");
        statement
            .query_map([], |row| row.get(1))
            .expect("столбцы таблицы")
            .collect::<rusqlite::Result<Vec<_>>>()
            .expect("список столбцов")
    }
}
