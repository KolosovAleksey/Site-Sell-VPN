pub fn name(value: &str) -> Result<String, &'static str> {
    let trimmed = value.trim();
    let length = trimmed.chars().count();
    if !(2..=64).contains(&length) {
        return Err("Укажите имя: от 2 до 64 символов");
    }
    if trimmed.chars().any(char::is_control) {
        return Err("Имя содержит недопустимые символы");
    }
    Ok(trimmed.to_owned())
}

pub fn email(value: &str) -> Result<String, &'static str> {
    let email = value.trim().to_ascii_lowercase();
    let invalid = "Проверьте адрес электронной почты";

    if email.is_empty() || email.len() > 254 || email.chars().any(char::is_whitespace) {
        return Err(invalid);
    }

    let (local, domain) = email.split_once('@').ok_or(invalid)?;
    if local.is_empty()
        || local.len() > 64
        || !local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._%+-".contains(c))
    {
        return Err(invalid);
    }

    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|label| label.is_empty()) {
        return Err(invalid);
    }
    if !domain
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
    {
        return Err(invalid);
    }
    if labels
        .last()
        .is_none_or(|tld| tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()))
    {
        return Err(invalid);
    }

    Ok(email)
}

pub fn telegram(value: &str) -> Result<Option<String>, &'static str> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let handle = trimmed
        .trim_start_matches('@')
        .trim_start_matches("https://t.me/")
        .trim_start_matches("http://t.me/")
        .trim_start_matches("t.me/")
        .trim_start_matches('@');

    let valid = (5..=32).contains(&handle.len())
        && handle
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid {
        return Err("Ник в Telegram: 5–32 символа, латиница, цифры и подчёркивание");
    }

    Ok(Some(format!("@{handle}")))
}

pub fn domain(value: &str) -> Result<String, &'static str> {
    let invalid = "Укажите корректный домен, например example.com";

    let mut domain = value.trim().to_ascii_lowercase();
    if let Some((_, rest)) = domain.split_once("://") {
        domain = rest.to_owned();
    }
    let domain = domain
        .split('/')
        .next()
        .unwrap_or_default()
        .trim_start_matches("www.")
        .trim_end_matches('.');

    if domain.is_empty() || domain.len() > 253 {
        return Err(invalid);
    }

    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 {
        return Err(invalid);
    }

    for label in &labels {
        let valid = (1..=63).contains(&label.len())
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-');
        if !valid {
            return Err(invalid);
        }
    }

    let tld = labels[labels.len() - 1];
    if tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(invalid);
    }

    Ok(domain.to_owned())
}

pub fn promo_code(value: &str) -> Result<String, &'static str> {
    let code = value.trim().to_ascii_uppercase();
    let valid = (3..=24).contains(&code.len()) && code.chars().all(|c| c.is_ascii_alphanumeric());
    if !valid {
        return Err("Промокод: от 3 до 24 символов, буквы и цифры");
    }
    Ok(code)
}

pub fn payment_method(value: &str) -> Result<&'static str, &'static str> {
    match value {
        "sbp" => Ok("sbp"),
        "card" => Ok("card"),
        "crypto" => Ok("crypto"),
        _ => Err("Выберите способ оплаты"),
    }
}

pub fn category(value: &str) -> Result<String, &'static str> {
    let category = value.trim();
    let length = category.chars().count();
    if !(2..=40).contains(&length) || category.chars().any(char::is_control) {
        return Err("Категория: от 2 до 40 символов");
    }
    Ok(category.to_owned())
}

pub fn comment(value: &str) -> Result<Option<String>, &'static str> {
    let comment = value.trim();
    if comment.is_empty() {
        return Ok(None);
    }
    if comment.chars().count() > 80 || comment.chars().any(char::is_control) {
        return Err("Комментарий: до 80 символов");
    }
    Ok(Some(comment.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_is_trimmed_and_length_checked() {
        assert_eq!(name("  Анна  ").unwrap(), "Анна");
        assert!(name("А").is_err());
        assert!(name(&"x".repeat(65)).is_err());
        assert!(name("Ан\nна").is_err());
    }

    #[test]
    fn email_is_normalized_and_validated() {
        assert_eq!(email("  User@Example.COM ").unwrap(), "user@example.com");
        assert!(email("user@example").is_err());
        assert!(email("user@@example.com").is_err());
        assert!(email("@example.com").is_err());
        assert!(email("user example@test.ru").is_err());
        assert!(email("user@.ru").is_err());
        assert!(email("user@example.c").is_err());
    }

    #[test]
    fn telegram_accepts_username_and_link() {
        assert_eq!(telegram("").unwrap(), None);
        assert_eq!(
            telegram("@luch_support").unwrap().as_deref(),
            Some("@luch_support")
        );
        assert_eq!(
            telegram("https://t.me/luch_support").unwrap().as_deref(),
            Some("@luch_support")
        );
        assert!(telegram("abc").is_err());
        assert!(telegram("имя").is_err());
    }

    #[test]
    fn domain_is_normalized_and_validated() {
        assert_eq!(
            domain("https://WWW.Example.com/path").unwrap(),
            "example.com"
        );
        assert_eq!(domain("  ya.ru. ").unwrap(), "ya.ru");
        assert!(domain("localhost").is_err());
        assert!(domain("-bad.ru").is_err());
        assert!(domain("bad-.ru").is_err());
        assert!(domain("bad..ru").is_err());
        assert!(domain("bad.r1").is_err());
        assert!(domain("плохой.рф").is_err());
    }

    #[test]
    fn promo_code_is_uppercased() {
        assert_eq!(promo_code(" luch20 ").unwrap(), "LUCH20");
        assert!(promo_code("ab").is_err());
        assert!(promo_code("скидка").is_err());
    }

    #[test]
    fn payment_method_is_whitelisted() {
        assert_eq!(payment_method("sbp").unwrap(), "sbp");
        assert!(payment_method("cash").is_err());
    }
}
