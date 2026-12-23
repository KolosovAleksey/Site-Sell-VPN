use axum::{
    Form,
    extract::{Path, State, rejection::FormRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use chrono::Utc;
use serde::Deserialize;

use crate::{
    error::AppError,
    models::OrderStatus,
    response::Html,
    routes::pages::{load_order, meta, normalize_key},
    services::{
        qr,
        whitelist::{self, Format},
    },
    state::AppState,
    templates::{CabinetLoginPage, CabinetPage, FormatView},
};

#[derive(Debug, Deserialize)]
pub struct LoginForm {
    pub key: String,
}

fn login_page(state: &AppState, key: String, error: Option<String>) -> CabinetLoginPage {
    CabinetLoginPage {
        page: meta(
            state,
            "Личный кабинет — ЛУЧ",
            "Вход в личный кабинет по ключу заказа.",
            "/cabinet",
            "cabinet",
        ),
        demo: state.config.demo_mode,
        key,
        error,
    }
}

pub async fn login_form(State(state): State<AppState>) -> Html<CabinetLoginPage> {
    Html(login_page(&state, String::new(), None))
}

pub async fn login(
    State(state): State<AppState>,
    form: Result<Form<LoginForm>, FormRejection>,
) -> Result<Response, AppError> {
    let Form(form) = form.map_err(|_| AppError::BadRequest("Некорректный запрос".to_owned()))?;
    let key = normalize_key(&form.key);

    match state.db.order_by_key(key).await? {
        Some(order) => Ok(Redirect::to(&format!("/cabinet/{}", order.key)).into_response()),
        None => {
            let page = login_page(
                &state,
                form.key,
                Some("Заказ с таким ключом не найден".to_owned()),
            );
            Ok((StatusCode::UNAUTHORIZED, Html(page)).into_response())
        }
    }
}

fn public_origin(state: &AppState, headers: &HeaderMap) -> String {
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .filter(|value| {
            !value.is_empty()
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || ".:-[]".contains(c))
        });

    let Some(host) = host else {
        return state.config.site_url.clone();
    };

    let https = state.config.cookie_secure
        || headers
            .get("x-forwarded-proto")
            .and_then(|value| value.to_str().ok())
            == Some("https");

    format!("{}://{host}", if https { "https" } else { "http" })
}

pub async fn show(
    State(state): State<AppState>,
    Path(key): Path<String>,
    headers: HeaderMap,
) -> Result<Html<CabinetPage>, AppError> {
    let order = load_order(&state, &key).await?;
    let sub_url = format!("{}/sub/{}", public_origin(&state, &headers), order.token);

    Ok(Html(CabinetPage {
        page: meta(
            &state,
            "Личный кабинет — ЛУЧ",
            "Управление подпиской, ключ подключения и выгрузка белого списка.",
            &format!("/cabinet/{}", order.key),
            "cabinet",
        ),
        demo: state.config.demo_mode,
        qr_svg: qr::svg(&sub_url),
        sub_url,
        has_whitelist: order.tariff_category.includes_whitelist(),
        formats: Format::ALL.into_iter().map(FormatView::from).collect(),
        days_left: order.days_left(),
        progress: order.period_progress(),
        expired: order.is_expired(),
        order,
    }))
}

pub async fn download(
    State(state): State<AppState>,
    Path((key, format)): Path<(String, String)>,
) -> Result<Response, AppError> {
    let order = load_order(&state, &key).await?;
    let format = Format::parse(&format).ok_or(AppError::NotFound)?;

    if !order.tariff_category.includes_whitelist() {
        return Err(AppError::NotFound);
    }
    if order.status != OrderStatus::Active || order.is_expired() {
        return Err(AppError::BadRequest(
            "Подписка не активна: выгрузка белого списка недоступна".to_owned(),
        ));
    }

    let entries = state.db.list_whitelist().await?;
    let body = whitelist::render(format, &entries, Utc::now());

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(format.content_type()),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{}\"", format.filename()))
            .map_err(|_| AppError::Internal("Некорректное имя файла".to_owned()))?,
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    Ok((headers, body).into_response())
}

pub async fn subscription(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> Result<Response, AppError> {
    let order = state
        .db
        .order_by_token(token)
        .await?
        .ok_or(AppError::NotFound)?;

    let active = order.status == OrderStatus::Active && !order.is_expired();
    let body = if active {
        let expires = order
            .expires_at
            .map(|expires| expires.format("%d.%m.%Y").to_string())
            .unwrap_or_else(|| "не указано".to_owned());
        format!(
            "# ЛУЧ — демо-подписка (учебный проект)\n# Тариф: {}\n# Действует до: {}\n# Реальные VPN-ключи в демо-режиме не выдаются.\n\nvless://demo@msk-01.luch.example:443?encryption=none&security=reality&type=tcp#LUCH-MSK\nvless://demo@spb-01.luch.example:443?encryption=none&security=reality&type=tcp#LUCH-SPB\n",
            order.tariff_name, expires
        )
    } else {
        "# Подписка не активна\n".to_owned()
    };

    let status = if active {
        StatusCode::OK
    } else {
        StatusCode::FORBIDDEN
    };

    Ok((
        status,
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response())
}
