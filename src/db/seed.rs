use std::collections::HashMap;

use rusqlite::{Connection, params};

use crate::models::{Category, PromoKind};

struct SeedTariff {
    slug: &'static str,
    name: &'static str,
    category: Category,
    description: &'static str,
    months: i64,
    devices: i64,
    price_rub: i64,
    old_price_rub: Option<i64>,
    badge: Option<&'static str>,
    features: &'static [&'static str],
    sort_order: i64,
}

const TARIFFS: &[SeedTariff] = &[
    SeedTariff {
        slug: "vpn-start",
        name: "Старт",
        category: Category::Vpn,
        description: "Одно устройство на месяц — попробовать и остаться.",
        months: 1,
        devices: 1,
        price_rub: 249,
        old_price_rub: None,
        badge: None,
        features: &[
            "1 устройство",
            "Все локации",
            "WireGuard и VLESS",
            "Поддержка в Telegram",
        ],
        sort_order: 10,
    },
    SeedTariff {
        slug: "vpn-optimum",
        name: "Оптимум",
        category: Category::Vpn,
        description: "Несколько устройств на три месяца — самый частый выбор.",
        months: 3,
        devices: 5,
        price_rub: 590,
        old_price_rub: Some(747),
        badge: Some("Хит"),
        features: &[
            "5 устройств",
            "Все локации",
            "Белые IP-адреса",
            "Приоритетная поддержка",
        ],
        sort_order: 20,
    },
    SeedTariff {
        slug: "vpn-year",
        name: "Год",
        category: Category::Vpn,
        description: "Годовая подписка с максимальной выгодой.",
        months: 12,
        devices: 10,
        price_rub: 1690,
        old_price_rub: Some(2988),
        badge: Some("−43%"),
        features: &[
            "10 устройств",
            "Все локации",
            "Белые IP-адреса",
            "Запас на сбои 7 дней",
        ],
        sort_order: 30,
    },
    SeedTariff {
        slug: "white-month",
        name: "Белый список · месяц",
        category: Category::Whitelist,
        description: "Актуальные домены для роутера с автообновлением.",
        months: 1,
        devices: 0,
        price_rub: 390,
        old_price_rub: None,
        badge: None,
        features: &[
            "MikroTik, OpenWrt, Keenetic",
            "JSON и CSV для скриптов",
            "Обновление каждые 15 минут",
            "Инструкция по настройке",
        ],
        sort_order: 40,
    },
    SeedTariff {
        slug: "white-year",
        name: "Белый список · год",
        category: Category::Whitelist,
        description: "Годовая подписка на обновления списка.",
        months: 12,
        devices: 0,
        price_rub: 2900,
        old_price_rub: Some(4680),
        badge: Some("Выгодно"),
        features: &[
            "MikroTik, OpenWrt, Keenetic",
            "JSON и CSV для скриптов",
            "Обновление каждые 15 минут",
            "История изменений",
        ],
        sort_order: 50,
    },
    SeedTariff {
        slug: "combo-year",
        name: "Комбо",
        category: Category::Combo,
        description: "VPN на год и белый список для домашнего роутера.",
        months: 12,
        devices: 10,
        price_rub: 3490,
        old_price_rub: Some(4590),
        badge: Some("Максимум"),
        features: &[
            "10 устройств",
            "Белый список для роутера",
            "Все форматы выгрузки",
            "Приоритетная поддержка",
        ],
        sort_order: 60,
    },
];

const PROMOS: &[(&str, PromoKind, i64)] = &[
    ("LUCH20", PromoKind::Percent, 20),
    ("START100", PromoKind::Fixed, 100),
    ("EDUCATION", PromoKind::Percent, 50),
];

const WHITELIST_SEED: &[(&str, &str)] = &[
    ("gosuslugi.ru", "Госуслуги"),
    ("mos.ru", "Госуслуги"),
    ("nalog.gov.ru", "Госуслуги"),
    ("cbr.ru", "Госуслуги"),
    ("sfr.gov.ru", "Госуслуги"),
    ("rosreestr.gov.ru", "Госуслуги"),
    ("zakupki.gov.ru", "Госуслуги"),
    ("mvd.ru", "Госуслуги"),
    ("pochta.ru", "Госуслуги"),
    ("sberbank.ru", "Банки"),
    ("online.sberbank.ru", "Банки"),
    ("tbank.ru", "Банки"),
    ("vtb.ru", "Банки"),
    ("alfabank.ru", "Банки"),
    ("gazprombank.ru", "Банки"),
    ("psbank.ru", "Банки"),
    ("sovcombank.ru", "Банки"),
    ("mkb.ru", "Банки"),
    ("yoomoney.ru", "Банки"),
    ("nspk.ru", "Банки"),
    ("mir.ru", "Банки"),
    ("ozon.ru", "Маркетплейсы"),
    ("wildberries.ru", "Маркетплейсы"),
    ("market.yandex.ru", "Маркетплейсы"),
    ("avito.ru", "Маркетплейсы"),
    ("dns-shop.ru", "Маркетплейсы"),
    ("mvideo.ru", "Маркетплейсы"),
    ("lamoda.ru", "Маркетплейсы"),
    ("samokat.ru", "Маркетплейсы"),
    ("vkusvill.ru", "Маркетплейсы"),
    ("lenta.com", "Маркетплейсы"),
    ("magnit.ru", "Маркетплейсы"),
    ("cdek.ru", "Доставка"),
    ("boxberry.ru", "Доставка"),
    ("dpd.ru", "Доставка"),
    ("taxi.yandex.ru", "Такси и навигация"),
    ("2gis.ru", "Такси и навигация"),
    ("citymobil.ru", "Такси и навигация"),
    ("auto.ru", "Такси и навигация"),
    ("drom.ru", "Такси и навигация"),
    ("yandex.ru", "Поиск и сервисы"),
    ("ya.ru", "Поиск и сервисы"),
    ("google.com", "Поиск и сервисы"),
    ("bing.com", "Поиск и сервисы"),
    ("translate.yandex.ru", "Поиск и сервисы"),
    ("metrika.yandex.ru", "Поиск и сервисы"),
    ("vk.com", "Соцсети и мессенджеры"),
    ("ok.ru", "Соцсети и мессенджеры"),
    ("t.me", "Соцсети и мессенджеры"),
    ("telegram.org", "Соцсети и мессенджеры"),
    ("max.ru", "Соцсети и мессенджеры"),
    ("dzen.ru", "Соцсети и мессенджеры"),
    ("mail.ru", "Почта и облака"),
    ("cloud.mail.ru", "Почта и облака"),
    ("disk.yandex.ru", "Почта и облака"),
    ("docs.yandex.ru", "Почта и облака"),
    ("gmail.com", "Почта и облака"),
    ("rutube.ru", "Медиа"),
    ("vkvideo.ru", "Медиа"),
    ("kinopoisk.ru", "Медиа"),
    ("ivi.ru", "Медиа"),
    ("okko.tv", "Медиа"),
    ("start.ru", "Медиа"),
    ("1tv.ru", "Медиа"),
    ("ntv.ru", "Медиа"),
    ("matchtv.ru", "Медиа"),
    ("ria.ru", "Медиа"),
    ("tass.ru", "Медиа"),
    ("rbc.ru", "Медиа"),
    ("kommersant.ru", "Медиа"),
    ("vedomosti.ru", "Медиа"),
    ("rg.ru", "Медиа"),
    ("music.yandex.ru", "Медиа"),
    ("github.com", "Работа и разработка"),
    ("gitlab.com", "Работа и разработка"),
    ("stackoverflow.com", "Работа и разработка"),
    ("habr.com", "Работа и разработка"),
    ("vc.ru", "Работа и разработка"),
    ("reg.ru", "Работа и разработка"),
    ("nic.ru", "Работа и разработка"),
    ("timeweb.ru", "Работа и разработка"),
    ("selectel.ru", "Работа и разработка"),
    ("cloud.ru", "Работа и разработка"),
    ("mts.ru", "Операторы связи"),
    ("beeline.ru", "Операторы связи"),
    ("megafon.ru", "Операторы связи"),
    ("t2.ru", "Операторы связи"),
    ("yota.ru", "Операторы связи"),
    ("rostelecom.ru", "Операторы связи"),
    ("mgts.ru", "Операторы связи"),
    ("edu.gov.ru", "Образование"),
    ("school.mos.ru", "Образование"),
    ("dnevnik.ru", "Образование"),
    ("uchi.ru", "Образование"),
    ("stepik.org", "Образование"),
    ("rzd.ru", "Путешествия"),
    ("aeroflot.ru", "Путешествия"),
    ("pobeda.aero", "Путешествия"),
    ("s7.ru", "Путешествия"),
    ("aviasales.ru", "Путешествия"),
    ("tutu.ru", "Путешествия"),
    ("ostrovok.ru", "Путешествия"),
    ("gismeteo.ru", "Погода"),
];

pub(super) fn seed(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    let now = chrono::Utc::now().to_rfc3339();

    let tariff_count: i64 = tx.query_row("SELECT COUNT(*) FROM tariffs", [], |row| row.get(0))?;
    if tariff_count == 0 {
        for tariff in TARIFFS {
            tx.execute(
                "INSERT INTO tariffs (
                    slug, name, category, description, months, devices, price_rub,
                    old_price_rub, badge, sort_order
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    tariff.slug,
                    tariff.name,
                    tariff.category.as_str(),
                    tariff.description,
                    tariff.months,
                    tariff.devices,
                    tariff.price_rub,
                    tariff.old_price_rub,
                    tariff.badge,
                    tariff.sort_order,
                ],
            )?;
            let tariff_id = tx.last_insert_rowid();
            for (position, feature) in tariff.features.iter().enumerate() {
                tx.execute(
                    "INSERT INTO tariff_features (tariff_id, position, feature) VALUES (?1, ?2, ?3)",
                    params![tariff_id, position as i64, feature],
                )?;
            }
        }
    }

    let promo_count: i64 = tx.query_row("SELECT COUNT(*) FROM promos", [], |row| row.get(0))?;
    if promo_count == 0 {
        for (code, kind, value) in PROMOS {
            tx.execute(
                "INSERT INTO promos (code, kind, value) VALUES (?1, ?2, ?3)",
                params![code, kind.as_str(), value],
            )?;
        }
    }

    let entry_count: i64 = tx.query_row("SELECT COUNT(*) FROM whitelist_entries", [], |row| {
        row.get(0)
    })?;
    if entry_count == 0 {
        let mut category_ids = HashMap::new();
        for (domain, category) in WHITELIST_SEED {
            let category_id = if let Some(id) = category_ids.get(category) {
                *id
            } else {
                tx.execute(
                    "INSERT INTO whitelist_categories (name) VALUES (?1)",
                    params![category],
                )?;
                let id = tx.last_insert_rowid();
                category_ids.insert(*category, id);
                id
            };
            tx.execute(
                "INSERT INTO whitelist_entries (domain, category_id, updated_at) VALUES (?1, ?2, ?3)",
                params![domain, category_id, now],
            )?;
        }
    }

    tx.commit()
}
