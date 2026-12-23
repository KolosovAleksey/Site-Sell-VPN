use askama::Template;
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

use crate::templates::{ErrorPage, PageMeta};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Страница не найдена")]
    NotFound,
    #[error("Требуется авторизация")]
    Unauthorized,
    #[error("{0}")]
    BadRequest(String),
    #[error("Ошибка базы данных: {0}")]
    Database(#[from] tokio_rusqlite::Error),
    #[error("Ошибка шаблона: {0}")]
    Template(#[from] askama::Error),
    #[error("{0}")]
    Internal(String),
}

impl AppError {
    pub fn status(&self) -> StatusCode {
        match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::Database(_) | Self::Template(_) | Self::Internal(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }
    }

    pub fn public_message(&self) -> String {
        match self {
            Self::NotFound => "Такой страницы нет. Возможно, ссылка устарела.".to_owned(),
            Self::Unauthorized => "Нужно войти в панель администратора.".to_owned(),
            Self::BadRequest(message) => message.clone(),
            Self::Database(_) | Self::Template(_) | Self::Internal(_) => {
                "Что-то пошло не так на сервере. Попробуйте обновить страницу.".to_owned()
            }
        }
    }
}

fn title(status: StatusCode) -> &'static str {
    match status {
        StatusCode::BAD_REQUEST => "Некорректный запрос",
        StatusCode::UNAUTHORIZED => "Требуется авторизация",
        StatusCode::FORBIDDEN => "Доступ запрещён",
        StatusCode::NOT_FOUND => "Страница не найдена",
        StatusCode::UNPROCESSABLE_ENTITY => "Проверьте данные",
        StatusCode::TOO_MANY_REQUESTS => "Слишком много запросов",
        _ if status.is_server_error() => "Ошибка сервера",
        _ => "Ошибка",
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let status = self.status();
        if status.is_server_error() {
            tracing::error!(error = %self, "ошибка обработки запроса");
        }

        let page = ErrorPage {
            page: PageMeta::new("", &format!("{} — ЛУЧ", title(status)), "", "", ""),
            demo: false,
            status: status.as_u16(),
            title: title(status).to_owned(),
            message: self.public_message(),
        };

        match page.render() {
            Ok(body) => (
                status,
                [(axum::http::header::CONTENT_TYPE, "text/html; charset=utf-8")],
                body,
            )
                .into_response(),
            Err(_) => (status, self.public_message()).into_response(),
        }
    }
}
