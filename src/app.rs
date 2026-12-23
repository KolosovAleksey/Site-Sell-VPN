use axum::{
    Router,
    http::{HeaderValue, header},
    routing::{get, post},
};
use tower_http::{
    compression::CompressionLayer,
    limit::RequestBodyLimitLayer,
    services::{ServeDir, ServeFile},
    set_header::SetResponseHeaderLayer,
    trace::TraceLayer,
};

use crate::{
    routes::{admin, api, cabinet, pages},
    services::probe,
    state::AppState,
};

fn content_security_policy(allow_framing: bool) -> String {
    let mut connect = String::from("'self'");
    for target in probe::TARGETS {
        let origin: String = target.url.split('/').take(3).collect::<Vec<_>>().join("/");
        connect.push(' ');
        connect.push_str(&origin);
    }

    let framing = if allow_framing { "*" } else { "'none'" };

    format!(
        "default-src 'self'; base-uri 'self'; form-action 'self'; frame-ancestors {framing}; object-src 'none'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'; font-src 'self'; connect-src {connect}"
    )
}

pub fn router(state: AppState) -> Router {
    let static_dir = state.config.static_dir.clone();
    let favicon = static_dir.join("img/favicon.svg");
    let csp = HeaderValue::from_str(&content_security_policy(state.config.allow_framing))
        .unwrap_or_else(|_| HeaderValue::from_static("default-src 'self'"));

    let mut app = Router::new()
        .route("/", get(pages::index))
        .route("/tariffs", get(pages::tariffs))
        .route(
            "/checkout/{slug}",
            get(pages::checkout_form).post(pages::checkout_submit),
        )
        .route("/order/{key}", get(pages::order))
        .route("/order/{key}/pay", post(pages::order_pay))
        .route("/cabinet", get(cabinet::login_form).post(cabinet::login))
        .route("/cabinet/{key}", get(cabinet::show))
        .route("/cabinet/{key}/download/{format}", get(cabinet::download))
        .route("/sub/{token}", get(cabinet::subscription))
        .route("/legal/privacy", get(pages::privacy))
        .route("/legal/terms", get(pages::terms))
        .route("/robots.txt", get(pages::robots))
        .route("/sitemap.xml", get(pages::sitemap))
        .route("/healthz", get(api::health))
        .nest("/api/v1", api::router())
        .nest("/admin", admin::router())
        .nest_service("/static", ServeDir::new(static_dir))
        .route_service("/favicon.ico", ServeFile::new(favicon))
        .fallback(pages::not_found);

    if !state.config.allow_framing {
        app = app.layer(SetResponseHeaderLayer::if_not_present(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ));
    }

    app.layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .layer(RequestBodyLimitLayer::new(64 * 1024))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::CONTENT_SECURITY_POLICY,
            csp,
        ))
        .with_state(state)
}
