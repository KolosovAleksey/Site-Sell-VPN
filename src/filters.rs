use std::fmt::Display;

use chrono::{DateTime, NaiveDateTime, Utc};

fn plural(count: i64, one: &'static str, few: &'static str, many: &'static str) -> &'static str {
    let n = count.abs() % 100;
    let last = n % 10;
    if (11..=19).contains(&n) {
        many
    } else if last == 1 {
        one
    } else if (2..=4).contains(&last) {
        few
    } else {
        many
    }
}

fn number<T: Display>(value: T) -> i64 {
    value
        .to_string()
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '-')
        .collect::<String>()
        .parse()
        .unwrap_or(0)
}

fn group_digits(digits: &str) -> String {
    let mut grouped = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push('\u{a0}');
        }
        grouped.push(ch);
    }
    grouped
}

fn parse_datetime(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text)
        .map(|datetime| datetime.with_timezone(&Utc))
        .ok()
        .or_else(|| {
            NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f UTC")
                .map(|naive| naive.and_utc())
                .ok()
        })
}

fn money_text<T: Display>(value: T) -> String {
    let amount = number(value).abs().to_string();
    format!("{}\u{a0}₽", group_digits(&amount))
}

fn months_text<T: Display>(value: T) -> String {
    plural(number(value), "месяц", "месяца", "месяцев").to_owned()
}

fn devices_text<T: Display>(value: T) -> String {
    plural(number(value), "устройство", "устройства", "устройств").to_owned()
}

fn days_text<T: Display>(value: T) -> String {
    plural(number(value), "день", "дня", "дней").to_owned()
}

fn datetime_text<T: Display>(value: T) -> String {
    let text = value.to_string();
    parse_datetime(&text)
        .map(|datetime| datetime.format("%d.%m.%Y, %H:%M").to_string())
        .unwrap_or(text)
}

#[askama::filter_fn]
pub fn money<T: Display>(value: T, _: &dyn askama::Values) -> askama::Result<String> {
    Ok(money_text(value))
}

#[askama::filter_fn]
pub fn months<T: Display>(value: T, _: &dyn askama::Values) -> askama::Result<String> {
    Ok(months_text(value))
}

#[askama::filter_fn]
pub fn devices<T: Display>(value: T, _: &dyn askama::Values) -> askama::Result<String> {
    Ok(devices_text(value))
}

#[askama::filter_fn]
pub fn days<T: Display>(value: T, _: &dyn askama::Values) -> askama::Result<String> {
    Ok(days_text(value))
}

#[askama::filter_fn]
pub fn datetime<T: Display>(value: T, _: &dyn askama::Values) -> askama::Result<String> {
    Ok(datetime_text(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_groups_thousands() {
        assert_eq!(money_text(249), "249\u{a0}₽");
        assert_eq!(money_text(1690), "1\u{a0}690\u{a0}₽");
        assert_eq!(money_text(1_234_567), "1\u{a0}234\u{a0}567\u{a0}₽");
        assert_eq!(money_text(0), "0\u{a0}₽");
    }

    #[test]
    fn plurals_follow_russian_rules() {
        assert_eq!(months_text(1), "месяц");
        assert_eq!(months_text(3), "месяца");
        assert_eq!(months_text(12), "месяцев");
        assert_eq!(devices_text(5), "устройств");
        assert_eq!(devices_text(21), "устройство");
        assert_eq!(days_text(2), "дня");
        assert_eq!(days_text(11), "дней");
    }

    #[test]
    fn datetime_is_formatted_for_humans() {
        assert_eq!(
            datetime_text("2026-12-16T15:07:00+00:00"),
            "16.12.2026, 15:07"
        );
        assert_eq!(
            datetime_text("2026-12-16 15:07:00 UTC"),
            "16.12.2026, 15:07"
        );
        assert_eq!(datetime_text("не дата"), "не дата");
    }
}
