use askama::Template;
use axum::{
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};

pub struct Html<T>(pub T);

impl<T: Template> IntoResponse for Html<T> {
    fn into_response(self) -> Response {
        match self.0.render() {
            Ok(body) => {
                ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response()
            }
            Err(error) => {
                tracing::error!(%error, "не удалось отрисовать шаблон");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Не удалось отрисовать страницу",
                )
                    .into_response()
            }
        }
    }
}
