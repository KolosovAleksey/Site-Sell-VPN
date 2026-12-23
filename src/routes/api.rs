use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};

use crate::{
    error::AppError,
    models::{NewOrder, PromoKind, Tariff},
    services::{pricing, probe::ProbeResult, validation},
    state::AppState,
};

pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        Self(error)
    }
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.0.status();
        if status.is_server_error() {
            tracing::error!(error = %self.0, "ошибка API");
        }
        (
            status,
            Json(ErrorBody {
                error: self.0.public_message(),
            }),
        )
            .into_response()
    }
}

#[derive(Serialize)]
pub struct TariffsResponse {
    pub tariffs: Vec<Tariff>,
}

pub async fn tariffs(State(state): State<AppState>) -> Result<Json<TariffsResponse>, ApiError> {
    Ok(Json(TariffsResponse {
        tariffs: state.db.list_tariffs(None).await?,
    }))
}

#[derive(Debug, Deserialize)]
pub struct PromoQuery {
    pub code: String,
    #[serde(default)]
    pub price: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct PromoResponse {
    pub valid: bool,
    pub code: String,
    pub discount_rub: i64,
    pub total_rub: i64,
    pub message: String,
}

pub async fn promo(
    State(state): State<AppState>,
    Query(query): Query<PromoQuery>,
) -> Result<Json<PromoResponse>, ApiError> {
    let price = query.price.unwrap_or(0).max(0);
    let invalid = |code: String, message: &str| PromoResponse {
        valid: false,
        code,
        discount_rub: 0,
        total_rub: price,
        message: message.to_owned(),
    };

    let code = match validation::promo_code(&query.code) {
        Ok(code) => code,
        Err(message) => {
            return Ok(Json(invalid(
                query.code.trim().to_ascii_uppercase(),
                message,
            )));
        }
    };

    let Some(promo) = state.db.promo_by_code(code.clone()).await? else {
        return Ok(Json(invalid(code, "Промокод не найден")));
    };

    let discount = pricing::discount_for(price, &promo);
    let message = match promo.kind {
        PromoKind::Percent => format!("Скидка {}% по промокоду {}", promo.value, promo.code),
        PromoKind::Fixed => format!("Скидка {} ₽ по промокоду {}", promo.value, promo.code),
    };

    Ok(Json(PromoResponse {
        valid: true,
        code: promo.code,
        discount_rub: discount,
        total_rub: pricing::total(price, discount),
        message,
    }))
}

#[derive(Serialize)]
pub struct ProbeResponse {
    pub checked_at: String,
    pub cached: bool,
    pub results: Vec<ProbeResult>,
}

pub async fn probe(State(state): State<AppState>) -> Json<ProbeResponse> {
    let report = state.probe.run(false).await;
    Json(ProbeResponse {
        checked_at: report.checked_at.to_rfc3339(),
        cached: report.cached,
        results: report.results.as_ref().clone(),
    })
}

#[derive(Debug, Deserialize)]
pub struct CreateOrderRequest {
    pub tariff: String,
    pub name: String,
    pub email: String,
    #[serde(default)]
    pub telegram: String,
    pub payment_method: String,
    #[serde(default)]
    pub promo_code: String,
}

#[derive(Debug, Serialize)]
pub struct CreateOrderResponse {
    pub key: String,
    pub status: &'static str,
    pub subtotal_rub: i64,
    pub discount_rub: i64,
    pub total_rub: i64,
    pub pay_url: String,
}

pub async fn create_order(
    State(state): State<AppState>,
    Json(request): Json<CreateOrderRequest>,
) -> Result<(StatusCode, Json<CreateOrderResponse>), ApiError> {
    let tariff = state
        .db
        .tariff_by_slug(request.tariff)
        .await?
        .ok_or(AppError::NotFound)?;

    let bad = |message: &str| AppError::BadRequest(message.to_owned());
    let name = validation::name(&request.name).map_err(bad)?;
    let email = validation::email(&request.email).map_err(bad)?;
    let telegram = validation::telegram(&request.telegram).map_err(bad)?;
    let payment_method = validation::payment_method(&request.payment_method).map_err(bad)?;

    let mut promo = None;
    if !request.promo_code.trim().is_empty() {
        let code = validation::promo_code(&request.promo_code).map_err(bad)?;
        promo = Some(
            state
                .db
                .promo_by_code(code)
                .await?
                .ok_or_else(|| bad("Промокод не найден"))?,
        );
    }

    let discount = promo
        .as_ref()
        .map(|promo| pricing::discount_for(tariff.price_rub, promo))
        .unwrap_or(0);
    let order = state
        .db
        .create_order(NewOrder {
            tariff_id: tariff.id,
            customer_name: name,
            email,
            telegram,
            payment_method: payment_method.to_owned(),
            promo_id: promo.map(|promo| promo.id),
            subtotal_rub: tariff.price_rub,
            discount_rub: discount,
        })
        .await?;

    Ok((
        StatusCode::CREATED,
        Json(CreateOrderResponse {
            pay_url: format!("/order/{}", order.key),
            key: order.key,
            status: order.status.as_str(),
            subtotal_rub: order.subtotal_rub,
            discount_rub: order.discount_rub,
            total_rub: order.total_rub,
        }),
    ))
}

#[derive(Serialize)]
pub struct HealthResponse {
    pub status: &'static str,
    pub version: &'static str,
    pub database: &'static str,
}

pub async fn health(State(state): State<AppState>) -> Result<Json<HealthResponse>, ApiError> {
    state.db.ping().await?;
    Ok(Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        database: "ok",
    }))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/tariffs", get(tariffs))
        .route("/promo", get(promo))
        .route("/probe", get(probe))
        .route("/orders", post(create_order))
}
