use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use luch::{app, config::Config, db::Db, state::AppState};
use tower::ServiceExt;

const ADMIN_PASSWORD: &str = "test-password";
const SESSION_SECRET: &str = "test-secret-value-long-enough";

async fn test_app() -> Router {
    test_app_with(false).await
}

async fn test_app_with(allow_framing: bool) -> Router {
    let config = Config {
        host: "127.0.0.1".to_owned(),
        port: 0,
        database_path: ":memory:".into(),
        static_dir: "static".into(),
        admin_password: ADMIN_PASSWORD.to_owned(),
        session_secret: SESSION_SECRET.to_owned(),
        cookie_secure: false,
        site_url: "http://test.local".to_owned(),
        trust_proxy: false,
        demo_mode: true,
        allow_framing,
    };
    let db = Db::open_in_memory().await.expect("база данных");
    app::router(AppState::new(config, db))
}

async fn send(app: &Router, request: Request<Body>) -> (StatusCode, HeaderMap, String) {
    let response = app.clone().oneshot(request).await.expect("ответ сервера");
    let status = response.status();
    let headers = response.headers().clone();
    let body = response
        .into_body()
        .collect()
        .await
        .expect("тело ответа")
        .to_bytes();
    (status, headers, String::from_utf8_lossy(&body).into_owned())
}

async fn get(app: &Router, path: &str) -> (StatusCode, HeaderMap, String) {
    let request = Request::builder()
        .uri(path)
        .body(Body::empty())
        .expect("запрос");
    send(app, request).await
}

async fn post_form(app: &Router, path: &str, body: &str) -> (StatusCode, HeaderMap, String) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(body.to_owned()))
        .expect("запрос");
    send(app, request).await
}

async fn post_json(app: &Router, path: &str, body: &str) -> (StatusCode, HeaderMap, String) {
    let request = Request::builder()
        .method("POST")
        .uri(path)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_owned()))
        .expect("запрос");
    send(app, request).await
}

fn location(headers: &HeaderMap) -> String {
    headers
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned()
}

fn cookie_pair(headers: &HeaderMap) -> String {
    headers
        .get(header::SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .unwrap_or_default()
        .to_owned()
}

fn with_cookie(request: Request<Body>, cookie: &str) -> Request<Body> {
    let (mut parts, body) = request.into_parts();
    parts
        .headers
        .insert(header::COOKIE, cookie.parse().expect("cookie"));
    Request::from_parts(parts, body)
}

fn extract_between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let rest = &text[from..];
    if end.is_empty() {
        return Some(rest);
    }
    let to = rest.find(end)?;
    Some(&rest[..to])
}

async fn create_order(app: &Router, tariff: &str, promo: &str) -> String {
    let body = format!(
        "name=Anna&email=anna%40example.ru&telegram=%40anna_test&payment_method=sbp&promo_code={promo}&agree=on"
    );
    let (status, headers, _) = post_form(app, &format!("/checkout/{tariff}"), &body).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    extract_between(&location(&headers), "/order/", "")
        .expect("ключ заказа")
        .to_owned()
}

async fn admin_cookie(app: &Router) -> String {
    let (status, headers, _) =
        post_form(app, "/admin/login", &format!("password={ADMIN_PASSWORD}")).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    cookie_pair(&headers)
}

#[tokio::test]
async fn home_page_shows_hero_and_tariffs() {
    let app = test_app().await;
    let (status, headers, body) = get(&app, "/").await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Интернет,"));
    assert!(body.contains("не&nbsp;выключают"));
    assert!(body.contains("Оптимум"));
    assert!(body.contains("1\u{a0}690\u{a0}₽"));
    assert!(body.contains("data-probe-url=\"/api/v1/probe\""));
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(headers[header::X_FRAME_OPTIONS], "DENY");
    assert!(
        headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .expect("CSP")
            .contains("https://www.youtube.com")
    );
}

#[tokio::test]
async fn tariffs_are_filtered_by_category() {
    let app = test_app().await;

    let (_, _, all) = get(&app, "/tariffs").await;
    assert!(all.contains("Оптимум"));
    assert!(all.contains("Белый список · месяц"));

    let (_, _, whitelist) = get(&app, "/tariffs?cat=whitelist").await;
    assert!(whitelist.contains("Белый список · месяц"));
    assert!(!whitelist.contains("Оптимум"));

    let (status, _, unknown) = get(&app, "/tariffs?cat=unknown").await;
    assert_eq!(status, StatusCode::OK);
    assert!(unknown.contains("Оптимум"));
}

#[tokio::test]
async fn unknown_pages_return_404() {
    let app = test_app().await;

    let (status, _, body) = get(&app, "/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.contains("404"));
    assert!(body.contains("Страница не найдена"));

    let (status, _, _) = get(&app, "/checkout/nope").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _, _) = get(&app, "/order/LUCH-XXXX-XXXX").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn checkout_rejects_invalid_form() {
    let app = test_app().await;
    let (status, _, body) = post_form(
        &app,
        "/checkout/vpn-optimum",
        "name=A&email=bad&telegram=ab&payment_method=cash&promo_code=NOPE",
    )
    .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body.contains("Укажите имя"));
    assert!(body.contains("Проверьте адрес электронной почты"));
    assert!(body.contains("Ник в Telegram"));
    assert!(body.contains("Выберите способ оплаты"));
    assert!(body.contains("Промокод не найден"));
    assert!(body.contains("Примите условия соглашения"));
}

#[tokio::test]
async fn purchase_flow_activates_subscription_and_unlocks_downloads() {
    let app = test_app().await;

    let key = create_order(&app, "combo-year", "EDUCATION").await;
    assert!(key.starts_with("LUCH-"));

    let (status, _, order_page) = get(&app, &format!("/order/{key}")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(order_page.contains("Заказ создан"));
    assert!(order_page.contains("1\u{a0}745\u{a0}₽"));

    let (status, _, before) = get(&app, &format!("/cabinet/{key}")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(before.contains("Заказ ещё не оплачен"));

    let (status, headers, _) = post_form(&app, &format!("/order/{key}/pay"), "").await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(location(&headers), format!("/cabinet/{key}"));

    let (_, _, cabinet) = get(&app, &format!("/cabinet/{key}")).await;
    assert!(cabinet.contains("status--active"));
    assert!(cabinet.contains("luch-whitelist.rsc"));

    let (status, headers, script) = get(&app, &format!("/cabinet/{key}/download/mikrotik")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        headers[header::CONTENT_DISPOSITION]
            .to_str()
            .expect("заголовок")
            .contains("luch-whitelist.rsc")
    );
    assert!(script.contains("address=\"gosuslugi.ru\""));

    let token = extract_between(&cabinet, "/sub/", "<").expect("токен подписки");
    let (status, _, subscription) = get(&app, &format!("/sub/{token}")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(subscription.contains("vless://demo@"));

    let (status, _, _) = post_form(&app, &format!("/order/{key}/pay"), "").await;
    assert_eq!(status, StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn whitelist_download_requires_matching_tariff_and_payment() {
    let app = test_app().await;

    let vpn_key = create_order(&app, "vpn-start", "").await;
    let (status, _, _) = get(&app, &format!("/cabinet/{vpn_key}/download/txt")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let pending_key = create_order(&app, "white-month", "").await;
    let (status, _, _) = get(&app, &format!("/cabinet/{pending_key}/download/txt")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    post_form(&app, &format!("/order/{pending_key}/pay"), "").await;
    let (status, _, body) = get(&app, &format!("/cabinet/{pending_key}/download/txt")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("ya.ru"));

    let (status, _, _) = get(&app, &format!("/cabinet/{pending_key}/download/exe")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn cabinet_login_accepts_only_existing_keys() {
    let app = test_app().await;
    let key = create_order(&app, "vpn-start", "").await;

    let (status, headers, _) = post_form(&app, "/cabinet", &format!("key={key}")).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(location(&headers), format!("/cabinet/{key}"));

    let (status, _, body) = post_form(&app, "/cabinet", "key=LUCH-XXXX-XXXX").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.contains("Заказ с таким ключом не найден"));
}

#[tokio::test]
async fn api_checks_promos_and_creates_orders() {
    let app = test_app().await;

    let (status, _, body) = get(&app, "/api/v1/promo?code=luch20&price=590").await;
    assert_eq!(status, StatusCode::OK);
    let promo: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(promo["valid"], true);
    assert_eq!(promo["discount_rub"], 118);
    assert_eq!(promo["total_rub"], 472);

    let (_, _, body) = get(&app, "/api/v1/promo?code=NOPE&price=590").await;
    let promo: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(promo["valid"], false);

    let (status, _, body) = post_json(
        &app,
        "/api/v1/orders",
        r#"{"tariff":"vpn-year","name":"Ivan","email":"ivan@example.ru","payment_method":"card","promo_code":"START100"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let order: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(order["total_rub"], 1590);
    assert_eq!(order["status"], "pending");

    let key = order["key"].as_str().expect("ключ");
    let (status, _, _) = get(&app, &format!("/order/{key}")).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, body) = post_json(
        &app,
        "/api/v1/orders",
        r#"{"tariff":"vpn-year","name":"I","email":"bad","payment_method":"card"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains("error"));
}

#[tokio::test]
async fn admin_panel_is_protected_and_manages_orders() {
    let app = test_app().await;
    let key = create_order(&app, "vpn-optimum", "").await;

    let (status, headers, _) = get(&app, "/admin").await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(location(&headers), "/admin/login");

    let (status, _, _) = post_form(&app, "/admin/login", "password=wrong").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let cookie = admin_cookie(&app).await;

    let request = with_cookie(
        Request::builder()
            .uri("/admin/orders")
            .body(Body::empty())
            .expect("запрос"),
        &cookie,
    );
    let (status, _, orders) = send(&app, request).await;
    assert_eq!(status, StatusCode::OK);
    assert!(orders.contains(&key));

    let id = extract_between(&orders, "/admin/orders/", "/status").expect("id заказа");
    let request = with_cookie(
        Request::builder()
            .method("POST")
            .uri(format!("/admin/orders/{id}/status"))
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("status=active"))
            .expect("запрос"),
        &cookie,
    );
    let (status, _, _) = send(&app, request).await;
    assert_eq!(status, StatusCode::SEE_OTHER);

    let (_, _, cabinet) = get(&app, &format!("/cabinet/{key}")).await;
    assert!(cabinet.contains("status--active"));

    let request = with_cookie(
        Request::builder()
            .method("POST")
            .uri(format!("/admin/orders/{id}/status"))
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("status=deleted"))
            .expect("запрос"),
        &cookie,
    );
    let (status, _, _) = send(&app, request).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn admin_manages_whitelist_entries() {
    let app = test_app().await;
    let cookie = admin_cookie(&app).await;

    let request = with_cookie(
        Request::builder()
            .method("POST")
            .uri("/admin/whitelist")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(
                "domain=https%3A%2F%2FWWW.Example.com%2Fpath&category=Test&comment=",
            ))
            .expect("запрос"),
        &cookie,
    );
    let (status, _, body) = send(&app, request).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Домен example.com сохранён"));

    let request = with_cookie(
        Request::builder()
            .method("POST")
            .uri("/admin/whitelist")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from("domain=not-a-domain&category=Test&comment="))
            .expect("запрос"),
        &cookie,
    );
    let (status, _, body) = send(&app, request).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body.contains("Укажите корректный домен"));

    let id = extract_between(&body, "/admin/whitelist/", "/delete").expect("id домена");
    let request = with_cookie(
        Request::builder()
            .method("POST")
            .uri(format!("/admin/whitelist/{id}/delete"))
            .body(Body::empty())
            .expect("запрос"),
        &cookie,
    );
    let (status, headers, _) = send(&app, request).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(location(&headers), "/admin/whitelist");

    let (_, _, page) = get(&app, "/admin/whitelist").await;
    assert!(!page.contains("example.com"));
}

#[tokio::test]
async fn cabinet_link_follows_host_header() {
    let app = test_app().await;
    let key = create_order(&app, "vpn-start", "").await;

    let request = Request::builder()
        .uri(format!("/cabinet/{key}"))
        .header(header::HOST, "luch.example.org")
        .body(Body::empty())
        .expect("запрос");
    let (status, _, body) = send(&app, request).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("http://luch.example.org/sub/"));
}

#[tokio::test]
async fn framing_is_blocked_by_default_and_can_be_allowed() {
    let (_, headers, _) = get(&test_app().await, "/").await;
    assert_eq!(headers[header::X_FRAME_OPTIONS], "DENY");
    assert!(
        headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .expect("CSP")
            .contains("frame-ancestors 'none'")
    );

    let (_, headers, _) = get(&test_app_with(true).await, "/").await;
    assert!(!headers.contains_key(header::X_FRAME_OPTIONS));
    assert!(
        headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .expect("CSP")
            .contains("frame-ancestors *")
    );
}

#[tokio::test]
async fn service_endpoints_answer() {
    let app = test_app().await;

    let (status, _, body) = get(&app, "/healthz").await;
    assert_eq!(status, StatusCode::OK);
    let health: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(health["status"], "ok");
    assert_eq!(health["database"], "ok");

    let (status, _, body) = get(&app, "/api/v1/tariffs").await;
    assert_eq!(status, StatusCode::OK);
    let tariffs: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(tariffs["tariffs"].as_array().expect("массив").len(), 6);

    let (status, _, robots) = get(&app, "/robots.txt").await;
    assert_eq!(status, StatusCode::OK);
    assert!(robots.contains("Disallow: /admin"));

    let (status, _, sitemap) = get(&app, "/sitemap.xml").await;
    assert_eq!(status, StatusCode::OK);
    assert!(sitemap.contains("<loc>http://test.local/tariffs</loc>"));

    let (status, _, terms) = get(&app, "/legal/terms").await;
    assert_eq!(status, StatusCode::OK);
    assert!(terms.contains("Пользовательское соглашение"));
}
