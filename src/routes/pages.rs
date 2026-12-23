use axum::{
    Form,
    extract::{Path, Query, State, rejection::FormRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::{
    error::AppError,
    models::{Category, NewOrder, Order, Tariff},
    response::Html,
    services::{pricing, probe, validation},
    state::AppState,
    templates::{
        CategoryTab, CheckoutErrors, CheckoutFormView, CheckoutPage, IndexPage, LegalPage,
        LegalSection, OrderPage, PageMeta, PaymentMethodView, TariffsPage,
    },
};

const DESCRIPTION: &str = "VPN на «белых» адресах и актуальные белые списки для роутеров. ЛУЧ — связь, которая остаётся, когда мобильный интернет глушат.";

pub fn meta(
    state: &AppState,
    title: &str,
    description: &str,
    path: &str,
    nav: &'static str,
) -> PageMeta {
    PageMeta::new(&state.config.site_url, title, description, path, nav)
}

fn relative_time(value: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let minutes = (now - value).num_minutes();
    match minutes {
        m if m < 1 => "только что".to_owned(),
        m if m < 60 => format!("{m} мин назад"),
        m if m < 60 * 24 => format!("{} ч назад", m / 60),
        m => format!("{} дн. назад", m / (60 * 24)),
    }
}

pub async fn index(State(state): State<AppState>) -> Result<Html<IndexPage>, AppError> {
    let tariffs = state.db.list_tariffs(None).await?;
    let whitelist = state.db.whitelist_meta().await?;

    Ok(Html(IndexPage {
        page: meta(
            &state,
            "ЛУЧ — VPN и белые списки для России",
            DESCRIPTION,
            "/",
            "home",
        ),
        demo: state.config.demo_mode,
        tariffs,
        probe_targets: probe::TARGETS,
        whitelist_count: whitelist.count,
        whitelist_updated: whitelist
            .updated_at
            .map(|updated| relative_time(updated, Utc::now()))
            .unwrap_or_else(|| "нет данных".to_owned()),
    }))
}

#[derive(Debug, Default, Deserialize)]
pub struct TariffQuery {
    pub cat: Option<String>,
}

pub async fn tariffs(
    State(state): State<AppState>,
    Query(query): Query<TariffQuery>,
) -> Result<Html<TariffsPage>, AppError> {
    let selected = query.cat.as_deref().and_then(Category::parse);
    let tariffs = state.db.list_tariffs(selected).await?;

    let mut tabs = vec![CategoryTab {
        slug: String::new(),
        label: "Все",
        active: selected.is_none(),
    }];
    tabs.extend(Category::ALL.into_iter().map(|category| CategoryTab {
        slug: category.as_str().to_owned(),
        label: category.label(),
        active: selected == Some(category),
    }));

    Ok(Html(TariffsPage {
        page: meta(
            &state,
            "Тарифы — ЛУЧ",
            "Тарифы VPN, белых списков и комбо-подписки. Оплата СБП или картой, возврат 7 дней.",
            "/tariffs",
            "tariffs",
        ),
        demo: state.config.demo_mode,
        tariffs,
        tabs,
    }))
}

#[derive(Debug, Deserialize)]
pub struct CheckoutForm {
    pub name: String,
    pub email: String,
    #[serde(default)]
    pub telegram: String,
    pub payment_method: String,
    #[serde(default)]
    pub promo_code: String,
    #[serde(default)]
    pub agree: Option<String>,
}

fn payment_methods() -> Vec<PaymentMethodView> {
    vec![
        PaymentMethodView {
            id: "sbp",
            title: "СБП",
            hint: "По QR-коду в приложении банка",
        },
        PaymentMethodView {
            id: "card",
            title: "Карта",
            hint: "Мир, Visa и Mastercard российских банков",
        },
        PaymentMethodView {
            id: "crypto",
            title: "Криптовалюта",
            hint: "USDT в сетях TRC-20 и TON",
        },
    ]
}

async fn load_tariff(state: &AppState, slug: &str) -> Result<Tariff, AppError> {
    state
        .db
        .tariff_by_slug(slug.to_owned())
        .await?
        .ok_or(AppError::NotFound)
}

fn checkout_page(
    state: &AppState,
    tariff: Tariff,
    form: CheckoutFormView,
    errors: CheckoutErrors,
) -> CheckoutPage {
    CheckoutPage {
        page: meta(
            state,
            &format!("Оформление — {} — ЛУЧ", tariff.name),
            &tariff.description,
            &format!("/checkout/{}", tariff.slug),
            "tariffs",
        ),
        demo: state.config.demo_mode,
        tariff,
        form,
        errors,
        payment_methods: payment_methods(),
    }
}

pub async fn checkout_form(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Html<CheckoutPage>, AppError> {
    let tariff = load_tariff(&state, &slug).await?;
    Ok(Html(checkout_page(
        &state,
        tariff,
        CheckoutFormView::default(),
        CheckoutErrors::default(),
    )))
}

pub async fn checkout_submit(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    form: Result<Form<CheckoutForm>, FormRejection>,
) -> Result<Response, AppError> {
    let tariff = load_tariff(&state, &slug).await?;
    let Form(form) = form.map_err(|_| {
        AppError::BadRequest("Не удалось прочитать форму. Проверьте заполнение полей.".to_owned())
    })?;

    let mut errors = CheckoutErrors::default();

    let name = validation::name(&form.name);
    if let Err(message) = &name {
        errors.name = Some((*message).to_owned());
    }

    let email = validation::email(&form.email);
    if let Err(message) = &email {
        errors.email = Some((*message).to_owned());
    }

    let telegram = validation::telegram(&form.telegram);
    if let Err(message) = &telegram {
        errors.telegram = Some((*message).to_owned());
    }

    let payment_method = validation::payment_method(&form.payment_method);
    if let Err(message) = &payment_method {
        errors.payment = Some((*message).to_owned());
    }

    let mut promo = None;
    if !form.promo_code.trim().is_empty() {
        match validation::promo_code(&form.promo_code) {
            Ok(code) => match state.db.promo_by_code(code).await? {
                Some(found) => promo = Some(found),
                None => errors.promo = Some("Промокод не найден".to_owned()),
            },
            Err(message) => errors.promo = Some(message.to_owned()),
        }
    }

    if form.agree.is_none() {
        errors.agree = Some("Примите условия соглашения".to_owned());
    }

    let view = CheckoutFormView {
        name: form.name.clone(),
        email: form.email.clone(),
        telegram: form.telegram.clone(),
        payment_method: form.payment_method.clone(),
        promo_code: form.promo_code.clone(),
        agree: form.agree.is_some(),
    };

    if !errors.is_empty() {
        let page = checkout_page(&state, tariff, view, errors);
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, Html(page)).into_response());
    }

    let discount = promo
        .as_ref()
        .map(|promo| pricing::discount_for(tariff.price_rub, promo))
        .unwrap_or(0);
    let order = state
        .db
        .create_order(NewOrder {
            tariff_id: tariff.id,
            customer_name: name.unwrap_or_default(),
            email: email.unwrap_or_default(),
            telegram: telegram.unwrap_or_default(),
            payment_method: payment_method.unwrap_or("sbp").to_owned(),
            promo_id: promo.map(|promo| promo.id),
            subtotal_rub: tariff.price_rub,
            discount_rub: discount,
        })
        .await?;

    Ok(Redirect::to(&format!("/order/{}", order.key)).into_response())
}

pub fn normalize_key(key: &str) -> String {
    key.trim().to_ascii_uppercase()
}

pub async fn load_order(state: &AppState, key: &str) -> Result<Order, AppError> {
    state
        .db
        .order_by_key(normalize_key(key))
        .await?
        .ok_or(AppError::NotFound)
}

pub async fn order(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> Result<Html<OrderPage>, AppError> {
    let order = load_order(&state, &key).await?;
    let expired = order.is_expired();

    Ok(Html(OrderPage {
        page: meta(
            &state,
            &format!("Заказ {} — ЛУЧ", order.key),
            "Статус заказа и ключ доступа к личному кабинету.",
            &format!("/order/{}", order.key),
            "",
        ),
        demo: state.config.demo_mode,
        order,
        expired,
    }))
}

pub async fn order_pay(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> Result<Response, AppError> {
    if !state.config.demo_mode {
        return Err(AppError::NotFound);
    }

    let order = state
        .db
        .pay_order(normalize_key(&key))
        .await?
        .ok_or(AppError::NotFound)?;

    Ok(Redirect::to(&format!("/cabinet/{}", order.key)).into_response())
}

fn privacy_sections() -> Vec<LegalSection> {
    vec![
        LegalSection {
            title: "1. Общие положения",
            paragraphs: vec![
                "Политика описывает, какие данные запрашивает сервис ЛУЧ и как они используются. Документ подготовлен для учебного проекта и не является юридическим документом.".to_owned(),
            ],
        },
        LegalSection {
            title: "2. Какие данные мы получаем",
            paragraphs: vec![
                "Имя, адрес электронной почты, ник в Telegram (если он указан), выбранный тариф и способ оплаты. Эти данные нужны для оформления заказа и доступа к личному кабинету.".to_owned(),
            ],
        },
        LegalSection {
            title: "3. Как мы используем данные",
            paragraphs: vec![
                "Для выдачи доступа, уведомлений о статусе заказа и связи по вопросам поддержки. Мы не передаём данные третьим лицам, кроме случаев, предусмотренных законом.".to_owned(),
            ],
        },
        LegalSection {
            title: "4. Хранение и защита",
            paragraphs: vec![
                "Данные хранятся в базе SQLite на сервере проекта. Панель администратора защищена паролем, а ключи заказов — случайными строками.".to_owned(),
            ],
        },
        LegalSection {
            title: "5. Cookie",
            paragraphs: vec![
                "Сайт использует cookie только для входа администратора. Аналитических и рекламных cookie нет.".to_owned(),
            ],
        },
        LegalSection {
            title: "6. Связь",
            paragraphs: vec![
                "Вопросы по обработке данных можно задать в службу поддержки: support@luch.example.".to_owned(),
            ],
        },
    ]
}

fn terms_sections() -> Vec<LegalSection> {
    vec![
        LegalSection {
            title: "1. Общие положения",
            paragraphs: vec![
                "Соглашение регулирует порядок использования сайта и услуг ЛУЧ. Оформляя заказ, пользователь принимает условия соглашения.".to_owned(),
            ],
        },
        LegalSection {
            title: "2. Услуги",
            paragraphs: vec![
                "ЛУЧ предоставляет доступ к VPN-серверам и обновляемым белым спискам доменов. Перечень и стоимость услуг указаны на странице тарифов.".to_owned(),
            ],
        },
        LegalSection {
            title: "3. Оплата и возврат",
            paragraphs: vec![
                "Оплата производится выбранным способом. Пользователь может запросить возврат в течение 7 дней с момента оплаты, если услуга не подошла.".to_owned(),
            ],
        },
        LegalSection {
            title: "4. Обязанности пользователя",
            paragraphs: vec![
                "Пользователь обязуется использовать сервис только в законных целях и не предпринимать действий, нарушающих законодательство.".to_owned(),
            ],
        },
        LegalSection {
            title: "5. Ограничение ответственности",
            paragraphs: vec![
                "Сервис не гарантирует бесперебойную работу и не несёт ответственности за последствия использования. В демо-режиме оплата не взимается и доступ не выдаётся.".to_owned(),
            ],
        },
        LegalSection {
            title: "6. Реквизиты",
            paragraphs: vec![
                "Реквизиты исполнителя указываются при запуске проекта. В учебной версии — заглушка.".to_owned(),
            ],
        },
    ]
}

fn legal_page(
    state: &AppState,
    title: &str,
    path: &str,
    heading: &str,
    sections: Vec<LegalSection>,
) -> LegalPage {
    LegalPage {
        page: meta(
            state,
            &format!("{title} — ЛУЧ"),
            &format!("{title} сервиса ЛУЧ."),
            path,
            "",
        ),
        demo: state.config.demo_mode,
        heading: heading.to_owned(),
        updated: "16 декабря 2026".to_owned(),
        sections,
    }
}

pub async fn privacy(State(state): State<AppState>) -> Html<LegalPage> {
    Html(legal_page(
        &state,
        "Политика конфиденциальности",
        "/legal/privacy",
        "Политика конфиденциальности",
        privacy_sections(),
    ))
}

pub async fn terms(State(state): State<AppState>) -> Html<LegalPage> {
    Html(legal_page(
        &state,
        "Пользовательское соглашение",
        "/legal/terms",
        "Пользовательское соглашение",
        terms_sections(),
    ))
}

pub async fn robots(State(state): State<AppState>) -> impl IntoResponse {
    let body = format!(
        "User-agent: *\nAllow: /\nDisallow: /admin\nDisallow: /cabinet/\nDisallow: /order/\nDisallow: /api/\nSitemap: {}/sitemap.xml\n",
        state.config.site_url
    );
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], body)
}

pub async fn sitemap(State(state): State<AppState>) -> impl IntoResponse {
    let base = &state.config.site_url;
    let body = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
  <url><loc>{base}/</loc><changefreq>weekly</changefreq><priority>1.0</priority></url>
  <url><loc>{base}/tariffs</loc><changefreq>weekly</changefreq><priority>0.9</priority></url>
  <url><loc>{base}/legal/terms</loc><changefreq>monthly</changefreq><priority>0.3</priority></url>
  <url><loc>{base}/legal/privacy</loc><changefreq>monthly</changefreq><priority>0.3</priority></url>
</urlset>"#
    );
    (
        [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        body,
    )
}

pub async fn not_found() -> AppError {
    AppError::NotFound
}
