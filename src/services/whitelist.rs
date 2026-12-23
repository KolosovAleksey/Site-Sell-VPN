use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::models::WhitelistEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Txt,
    Json,
    Csv,
    Mikrotik,
    OpenWrt,
    Keenetic,
}

impl Format {
    pub const ALL: [Self; 6] = [
        Self::Txt,
        Self::Json,
        Self::Csv,
        Self::Mikrotik,
        Self::OpenWrt,
        Self::Keenetic,
    ];

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.slug() == value)
    }

    pub fn slug(self) -> &'static str {
        match self {
            Self::Txt => "txt",
            Self::Json => "json",
            Self::Csv => "csv",
            Self::Mikrotik => "mikrotik",
            Self::OpenWrt => "openwrt",
            Self::Keenetic => "keenetic",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Txt => "Текст",
            Self::Json => "JSON",
            Self::Csv => "CSV",
            Self::Mikrotik => "MikroTik",
            Self::OpenWrt => "OpenWrt",
            Self::Keenetic => "Keenetic",
        }
    }

    pub fn filename(self) -> &'static str {
        match self {
            Self::Txt => "luch-whitelist.txt",
            Self::Json => "luch-whitelist.json",
            Self::Csv => "luch-whitelist.csv",
            Self::Mikrotik => "luch-whitelist.rsc",
            Self::OpenWrt => "luch-whitelist.dnsmasq.conf",
            Self::Keenetic => "luch-whitelist.keenetic.txt",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Json => "application/json; charset=utf-8",
            Self::Csv => "text/csv; charset=utf-8",
            _ => "text/plain; charset=utf-8",
        }
    }
}

pub fn render(format: Format, entries: &[WhitelistEntry], generated_at: DateTime<Utc>) -> String {
    match format {
        Format::Txt => txt(entries, generated_at),
        Format::Json => json(entries, generated_at),
        Format::Csv => csv(entries),
        Format::Mikrotik => mikrotik(entries, generated_at),
        Format::OpenWrt => openwrt(entries, generated_at),
        Format::Keenetic => keenetic(entries, generated_at),
    }
}

fn txt(entries: &[WhitelistEntry], generated_at: DateTime<Utc>) -> String {
    let mut out = format!(
        "# ЛУЧ — белый список доменов\n# Обновлено: {}\n# Записей: {}\n\n",
        generated_at.to_rfc3339(),
        entries.len()
    );
    for entry in entries {
        out.push_str(&entry.domain);
        out.push('\n');
    }
    out
}

#[derive(Serialize)]
struct JsonFile<'a> {
    version: String,
    count: usize,
    entries: Vec<JsonEntry<'a>>,
}

#[derive(Serialize)]
struct JsonEntry<'a> {
    domain: &'a str,
    category: &'a str,
    comment: Option<&'a str>,
}

fn json(entries: &[WhitelistEntry], generated_at: DateTime<Utc>) -> String {
    let file = JsonFile {
        version: generated_at.to_rfc3339(),
        count: entries.len(),
        entries: entries
            .iter()
            .map(|entry| JsonEntry {
                domain: &entry.domain,
                category: &entry.category,
                comment: entry.comment.as_deref(),
            })
            .collect(),
    };
    serde_json::to_string_pretty(&file).unwrap_or_else(|_| "{}".to_owned())
}

fn csv_field(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn csv(entries: &[WhitelistEntry]) -> String {
    let mut out = String::from("domain,category,comment\n");
    for entry in entries {
        out.push_str(&csv_field(&entry.domain));
        out.push(',');
        out.push_str(&csv_field(&entry.category));
        out.push(',');
        out.push_str(&csv_field(entry.comment.as_deref().unwrap_or("")));
        out.push('\n');
    }
    out
}

fn quote(value: &str) -> String {
    value.replace(['"', '\\'], "")
}

fn mikrotik(entries: &[WhitelistEntry], generated_at: DateTime<Utc>) -> String {
    let mut out = String::new();
    out.push_str("# ЛУЧ — белый список для MikroTik RouterOS 7\n");
    out.push_str(&format!("# Обновлено: {}\n", generated_at.to_rfc3339()));
    out.push_str("# Импорт: /import file=luch-whitelist.rsc\n\n");
    out.push_str(":local listName \"luch-white\"\n");
    out.push_str("/ip firewall address-list\n");
    out.push_str(
        ":foreach entry in=[/ip firewall address-list find list=$listName] do={ /ip firewall address-list remove $entry }\n",
    );
    for entry in entries {
        let comment = entry.comment.as_deref().unwrap_or(&entry.category);
        out.push_str(&format!(
            "/ip firewall address-list add list=$listName address=\"{}\" comment=\"{}\"\n",
            entry.domain,
            quote(comment)
        ));
    }
    out.push_str(
        "\n# Пример: пустить трафик к белому списку напрямую, мимо VPN\n# /ip firewall mangle add chain=prerouting dst-address-list=$listName action=accept comment=\"luch: direct\"\n",
    );
    out
}

fn openwrt(entries: &[WhitelistEntry], generated_at: DateTime<Utc>) -> String {
    let mut out = String::new();
    out.push_str("# ЛУЧ — белый список для OpenWrt (dnsmasq + nftables)\n");
    out.push_str(&format!("# Обновлено: {}\n", generated_at.to_rfc3339()));
    out.push_str("# Сохраните как /etc/dnsmasq.d/luch-whitelist.conf\n");
    out.push_str("# Затем выполните: /etc/init.d/dnsmasq restart\n\n");
    for entry in entries {
        out.push_str(&format!("nftset=/{}/4#inet#fw4#luch_white\n", entry.domain));
    }
    out
}

fn keenetic(entries: &[WhitelistEntry], generated_at: DateTime<Utc>) -> String {
    let mut out = String::new();
    out.push_str("# ЛУЧ — белый список для Keenetic\n");
    out.push_str(&format!("# Обновлено: {}\n", generated_at.to_rfc3339()));
    out.push_str("# Выполните команды в CLI роутера: skip исключает адрес из VPN-туннеля\n\n");
    for entry in entries {
        out.push_str(&format!("skip {}\n", entry.domain));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries() -> Vec<WhitelistEntry> {
        vec![
            WhitelistEntry {
                id: 1,
                domain: "ya.ru".to_owned(),
                category: "Поиск".to_owned(),
                comment: None,
                updated_at: Utc::now(),
            },
            WhitelistEntry {
                id: 2,
                domain: "gosuslugi.ru".to_owned(),
                category: "Госуслуги".to_owned(),
                comment: Some("кабинет \"Мои документы\"".to_owned()),
                updated_at: Utc::now(),
            },
        ]
    }

    #[test]
    fn formats_are_recognized_by_slug() {
        assert_eq!(Format::parse("mikrotik"), Some(Format::Mikrotik));
        assert_eq!(Format::parse("exe"), None);
        assert_eq!(Format::ALL.len(), 6);
    }

    #[test]
    fn txt_lists_domains() {
        let out = render(Format::Txt, &entries(), Utc::now());
        assert!(out.contains("# Записей: 2"));
        assert!(out.contains("\nya.ru\n"));
    }

    #[test]
    fn json_is_valid_and_complete() {
        let out = render(Format::Json, &entries(), Utc::now());
        let parsed: serde_json::Value = serde_json::from_str(&out).expect("валидный JSON");
        assert_eq!(parsed["count"], 2);
        assert_eq!(parsed["entries"][0]["domain"], "ya.ru");
    }

    #[test]
    fn csv_escapes_quotes() {
        let out = render(Format::Csv, &entries(), Utc::now());
        assert!(out.starts_with("domain,category,comment\n"));
        assert!(out.contains("\"кабинет \"\"Мои документы\"\"\""));
    }

    #[test]
    fn mikrotik_script_is_safe_and_complete() {
        let out = render(Format::Mikrotik, &entries(), Utc::now());
        assert!(out.contains("/ip firewall address-list add list=$listName address=\"ya.ru\""));
        assert!(out.contains("comment=\"кабинет Мои документы\""));
        assert!(!out.contains("\"Мои документы\"\""));
    }

    #[test]
    fn router_formats_contain_every_domain() {
        for format in [Format::OpenWrt, Format::Keenetic] {
            let out = render(format, &entries(), Utc::now());
            for entry in entries() {
                assert!(out.contains(&entry.domain), "{format:?} потерял домен");
            }
        }
    }
}
