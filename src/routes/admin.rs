use axum::{
    Form, Router,
    extract::{FromRequestParts, Path, Query, State, rejection::FormRejection},
    http::{HeaderValue, StatusCode, header, request::Parts},
    response::{IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::Deserialize;

use crate::{
    error::AppError,
    extract::ClientIp,
    models::OrderStatus,
    response::Html,
    routes::pages::meta,
    services::{auth, validation},
    state::AppState,
    templates::{
        AdminDashboardPage, AdminLoginPage, AdminOrdersPage, AdminWhitelistPage, CategoryTab,
        PageMeta,
    },
};

pub struct AdminSession;

impl FromRequestParts<AppState> for AdminSession {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let authorized = auth::extract_cookie(&parts.headers, auth::COOKIE_NAME)
            .is_some_and(|token| auth::verify(&state.config.session_secret, &token));

        if authorized {
            Ok(Self)
        } else {
            Err(Redirect::to("/admin/login").into_response())
        }
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(dashboard))
        .route("/login", get(login_form).post(login))
        .route("/logout", post(logout))
        .route("/orders", get(orders))
        .route("/orders/{id}/status", post(set_status))
        .route("/whitelist", get(whitelist).post(add_entry))
        .route("/whitelist/{id}/delete", post(delete_entry))
}

fn admin_meta(state: &AppState, title: &str, path: &str, nav: &'static str) -> PageMeta {
    meta(
        state,
        &format!("{title} — админ ЛУЧ"),
        "Панель администратора ЛУЧ.",
        path,
        nav,
    )
}

fn login_response(state: &AppState, error: Option<&str>, status: StatusCode) -> Response {
    let page = AdminLoginPage {
        page: admin_meta(state, "Вход", "/admin/login", "login"),
        demo: state.config.demo_mode,
        error: error.map(str::to_owned),
    };
    (status, Html(page)).into_response()
}

pub async fn login_form(State(state): State<AppState>) -> Html<AdminLoginPage> {
    Html(AdminLoginPage {
        page: admin_meta(&state, "Вход", "/admin/login", "login"),
        demo: state.config.demo_mode,
        error: None,
    })
}

#[derive(Debug, Deserialize)]
pub struct LoginForm {
    pub password: String,
}

pub async fn login(
    State(state): State<AppState>,
    client: ClientIp,
    form: Result<Form<LoginForm>, FormRejection>,
) -> Result<Response, AppError> {
    let Form(form) = form.map_err(|_| AppError::BadRequest("Некорректный запрос".to_owned()))?;

    if state.login_limiter.is_blocked(&client.0) {
        return Ok(login_response(
            &state,
            Some("Слишком много попыток. Подождите 10 минут."),
            StatusCode::TOO_MANY_REQUESTS,
        ));
    }

    if auth::constant_time_eq(
        form.password.as_bytes(),
        state.config.admin_password.as_bytes(),
    ) {
        state.login_limiter.reset(&client.0);
        let cookie = auth::cookie_header(
            &auth::issue(&state.config.session_secret),
            state.config.cookie_secure,
        );
        let value = HeaderValue::from_str(&cookie)
            .map_err(|_| AppError::Internal("Не удалось сформировать cookie".to_owned()))?;

        let mut response = Redirect::to("/admin").into_response();
        response.headers_mut().append(header::SET_COOKIE, value);
        return Ok(response);
    }

    state.login_limiter.record_failure(&client.0);
    tracing::warn!(ip = %client.0, "неудачная попытка входа в админ-панель");
    Ok(login_response(
        &state,
        Some("Неверный пароль"),
        StatusCode::UNAUTHORIZED,
    ))
}

pub async fn logout(State(state): State<AppState>) -> Response {
    let mut response = Redirect::to("/admin/login").into_response();
    if let Ok(value) = HeaderValue::from_str(&auth::clear_cookie_header(state.config.cookie_secure))
    {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

pub async fn dashboard(
    State(state): State<AppState>,
    _session: AdminSession,
) -> Result<Html<AdminDashboardPage>, AppError> {
    Ok(Html(AdminDashboardPage {
        page: admin_meta(&state, "Сводка", "/admin", "dashboard"),
        demo: state.config.demo_mode,
        stats: state.db.stats().await?,
        recent: state.db.list_orders(None, 10).await?,
        whitelist: state.db.whitelist_meta().await?,
    }))
}

#[derive(Debug, Default, Deserialize)]
pub struct OrderQuery {
    pub status: Option<String>,
}

pub async fn orders(
    State(state): State<AppState>,
    _session: AdminSession,
    Query(query): Query<OrderQuery>,
) -> Result<Html<AdminOrdersPage>, AppError> {
    let selected = query.status.as_deref().and_then(OrderStatus::parse);
    let orders = state.db.list_orders(selected, 200).await?;

    let mut tabs = vec![CategoryTab {
        slug: String::new(),
        label: "Все",
        active: selected.is_none(),
    }];
    tabs.extend(OrderStatus::ALL.into_iter().map(|status| CategoryTab {
        slug: status.as_str().to_owned(),
        label: status.label(),
        active: selected == Some(status),
    }));

    Ok(Html(AdminOrdersPage {
        page: admin_meta(&state, "Заказы", "/admin/orders", "orders"),
        demo: state.config.demo_mode,
        orders,
        tabs,
    }))
}

#[derive(Debug, Deserialize)]
pub struct StatusForm {
    pub status: String,
}

pub async fn set_status(
    State(state): State<AppState>,
    _session: AdminSession,
    Path(id): Path<i64>,
    form: Result<Form<StatusForm>, FormRejection>,
) -> Result<Response, AppError> {
    let Form(form) = form.map_err(|_| AppError::BadRequest("Некорректный запрос".to_owned()))?;
    let status = OrderStatus::parse(&form.status)
        .ok_or_else(|| AppError::BadRequest("Неизвестный статус".to_owned()))?;

    state.db.set_order_status(id, status).await?;
    Ok(Redirect::to("/admin/orders").into_response())
}

async fn whitelist_page(
    state: &AppState,
    error: Option<String>,
    notice: Option<String>,
    domain: String,
    category: String,
    comment: String,
) -> Result<Html<AdminWhitelistPage>, AppError> {
    Ok(Html(AdminWhitelistPage {
        page: admin_meta(state, "Белый список", "/admin/whitelist", "whitelist"),
        demo: state.config.demo_mode,
        entries: state.db.list_whitelist().await?,
        error,
        notice,
        domain,
        category,
        comment,
    }))
}

pub async fn whitelist(
    State(state): State<AppState>,
    _session: AdminSession,
) -> Result<Html<AdminWhitelistPage>, AppError> {
    whitelist_page(
        &state,
        None,
        None,
        String::new(),
        String::new(),
        String::new(),
    )
    .await
}

#[derive(Debug, Default, Deserialize)]
pub struct EntryForm {
    pub domain: String,
    pub category: String,
    pub comment: String,
}

pub async fn add_entry(
    State(state): State<AppState>,
    _session: AdminSession,
    form: Result<Form<EntryForm>, FormRejection>,
) -> Result<Response, AppError> {
    let Form(form) = form.map_err(|_| AppError::BadRequest("Некорректный запрос".to_owned()))?;

    let domain = validation::domain(&form.domain);
    let category = validation::category(&form.category);
    let comment = validation::comment(&form.comment);

    if let (Ok(domain), Ok(category), Ok(comment)) = (&domain, &category, &comment) {
        state
            .db
            .add_whitelist_entry(domain.clone(), category.clone(), comment.clone())
            .await?;
        let notice = format!("Домен {domain} сохранён");
        return Ok(whitelist_page(
            &state,
            None,
            Some(notice),
            String::new(),
            String::new(),
            String::new(),
        )
        .await?
        .into_response());
    }

    let error = domain
        .err()
        .or_else(|| category.err())
        .or_else(|| comment.err())
        .unwrap_or("Проверьте данные")
        .to_owned();

    let page = whitelist_page(
        &state,
        Some(error),
        None,
        form.domain,
        form.category,
        form.comment,
    )
    .await?;

    Ok((StatusCode::UNPROCESSABLE_ENTITY, page).into_response())
}

pub async fn delete_entry(
    State(state): State<AppState>,
    _session: AdminSession,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    state.db.delete_whitelist_entry(id).await?;
    Ok(Redirect::to("/admin/whitelist").into_response())
}
