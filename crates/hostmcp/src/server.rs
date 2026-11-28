use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use axum::{
    Form, Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware,
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use chrono::{Duration, Utc};
use rmcp::transport::{
    StreamableHttpServerConfig,
    streamable_http_server::{
        session::local::LocalSessionManager, tower::StreamableHttpService,
    },
};
use serde::Deserialize;
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing::info;

use crate::AppState;
use crate::mcp::HostMcp;
use crate::oauth::{hash_token, oauth_routes, random_string, validate_token_middleware};
use crate::ui::{console_html, login_html, setup_html};

const COOKIE_NAME: &str = "hostmcp_console";

pub async fn run(state: Arc<AppState>) -> Result<()> {
    let bind = state.config.bind.clone();
    let public = state.config.public_url.clone();

    // rmcp defaults allowed_hosts to loopback only (DNS-rebinding guard for
    // local MCP). HostMCP is a remote server, so Cursor/Claude send Host:
    // YOUR_IP:8787 (or a domain) and get 403 unless we clear that list.
    let mcp_config = StreamableHttpServerConfig::default().disable_allowed_hosts();

    let state_for_factory = state.clone();
    let mcp_service = StreamableHttpService::new(
        move || Ok(HostMcp::new(state_for_factory.clone())),
        Arc::new(LocalSessionManager::default()),
        mcp_config,
    );

    let protected = Router::new()
        .route_service("/mcp", mcp_service)
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            validate_token_middleware,
        ));

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/", get(index))
        .route("/healthz", get(healthz))
        .route("/setup", get(setup_get).post(setup_post))
        .route("/login", get(login_get).post(login_post))
        .route("/logout", post(logout))
        .route("/console", get(console_get))
        .route("/console/password", post(console_password))
        .route("/console/revoke", post(console_revoke))
        .route("/console/public-url", post(console_public_url))
        .merge(oauth_routes().layer(cors))
        .merge(protected)
        .with_state(state)
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn(origin_guard));

    info!("HostMCP listening on http://{bind} (public {public})");
    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .with_context(|| format!("bind {bind}"))?;

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("server error")?;
    Ok(())
}

async fn index(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    match state.oauth.has_user() {
        Ok(false) => Redirect::to("/setup").into_response(),
        Ok(true) => {
            if console_user(&state, &headers).is_some() {
                Redirect::to("/console").into_response()
            } else {
                Redirect::to("/login").into_response()
            }
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Html(format!("db error: {e}")),
        )
            .into_response(),
    }
}

async fn healthz() -> &'static str {
    "ok"
}

async fn setup_get(State(state): State<Arc<AppState>>) -> Response {
    match state.oauth.has_user() {
        Ok(true) => Redirect::to("/login").into_response(),
        Ok(false) => Html(setup_html(None)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Html(format!("db error: {e}")),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct SetupForm {
    username: String,
    password: String,
    password2: String,
}

async fn setup_post(State(state): State<Arc<AppState>>, Form(form): Form<SetupForm>) -> Response {
    if state.oauth.has_user().unwrap_or(true) {
        return (
            StatusCode::CONFLICT,
            Html(setup_html(Some("Admin already exists. Sign in instead."))),
        )
            .into_response();
    }
    let username = form.username.trim();
    if username.is_empty() {
        return Html(setup_html(Some("Username is required."))).into_response();
    }
    if form.password.len() < 8 {
        return Html(setup_html(Some("Password must be at least 8 characters."))).into_response();
    }
    if form.password != form.password2 {
        return Html(setup_html(Some("Passwords do not match."))).into_response();
    }
    if let Err(e) = state.oauth.set_password(username, &form.password) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Html(setup_html(Some(&format!("Could not save account: {e}")))),
        )
            .into_response();
    }
    match issue_console_cookie(&state, username) {
        Ok(cookie) => {
            let mut res = Redirect::to("/console").into_response();
            res.headers_mut().insert(header::SET_COOKIE, cookie);
            res
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Html(setup_html(Some(&format!("Session error: {e}")))),
        )
            .into_response(),
    }
}

async fn login_get(State(state): State<Arc<AppState>>) -> Response {
    if !state.oauth.has_user().unwrap_or(false) {
        return Redirect::to("/setup").into_response();
    }
    Html(login_html(None)).into_response()
}

#[derive(Deserialize)]
struct LoginForm {
    username: String,
    password: String,
}

async fn login_post(State(state): State<Arc<AppState>>, Form(form): Form<LoginForm>) -> Response {
    let ok = state
        .oauth
        .verify_password(form.username.trim(), &form.password)
        .unwrap_or(false);
    if !ok {
        return Html(login_html(Some("Invalid username or password."))).into_response();
    }
    match issue_console_cookie(&state, form.username.trim()) {
        Ok(cookie) => {
            let mut res = Redirect::to("/console").into_response();
            res.headers_mut().insert(header::SET_COOKIE, cookie);
            res
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Html(login_html(Some(&format!("Session error: {e}")))),
        )
            .into_response(),
    }
}

async fn logout(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    if let Some(raw) = cookie_value(&headers, COOKIE_NAME) {
        let _ = state.oauth.db().delete_console_session(&hash_token(&raw));
    }
    let mut res = Redirect::to("/login").into_response();
    res.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_static(
            "hostmcp_console=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0",
        ),
    );
    res
}

async fn console_get(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let Some(user) = console_user(&state, &headers) else {
        return Redirect::to("/login").into_response();
    };
    Html(console_html(&state.config, &user, None)).into_response()
}

#[derive(Deserialize)]
struct PasswordForm {
    password: String,
    password2: String,
}

async fn console_password(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Form(form): Form<PasswordForm>,
) -> Response {
    let Some(user) = console_user(&state, &headers) else {
        return Redirect::to("/login").into_response();
    };
    if form.password.len() < 8 || form.password != form.password2 {
        return Html(console_html(
            &state.config,
            &user,
            Some("Password must match and be at least 8 characters."),
        ))
        .into_response();
    }
    if let Err(e) = state.oauth.set_password(&user, &form.password) {
        return Html(console_html(
            &state.config,
            &user,
            Some(&format!("Update failed: {e}")),
        ))
        .into_response();
    }
    // Re-issue cookie after password change cleared sessions
    match issue_console_cookie(&state, &user) {
        Ok(cookie) => {
            let mut res = Html(console_html(
                &state.config,
                &user,
                Some("Password updated. MCP tokens were revoked."),
            ))
            .into_response();
            res.headers_mut().insert(header::SET_COOKIE, cookie);
            res
        }
        Err(_) => Redirect::to("/login").into_response(),
    }
}

async fn console_revoke(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    let Some(user) = console_user(&state, &headers) else {
        return Redirect::to("/login").into_response();
    };
    let n = state.oauth.db().revoke_all_sessions().unwrap_or(0);
    Html(console_html(
        &state.config,
        &user,
        Some(&format!("Revoked {n} MCP token row(s).")),
    ))
    .into_response()
}

#[derive(Deserialize)]
struct PublicUrlForm {
    public_url: String,
}

async fn console_public_url(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Form(form): Form<PublicUrlForm>,
) -> Response {
    let Some(user) = console_user(&state, &headers) else {
        return Redirect::to("/login").into_response();
    };
    let url = form.public_url.trim().trim_end_matches('/').to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Html(console_html(
            &state.config,
            &user,
            Some("Public URL must start with http:// or https://"),
        ))
        .into_response();
    }
    if let Err(e) = write_public_url_env(&url) {
        return Html(console_html(
            &state.config,
            &user,
            Some(&format!("Could not write env file: {e}")),
        ))
        .into_response();
    }
    // Update in-memory config for this process
    // AppState.config is not interior-mutable; tell user to restart.
    Html(console_html(
        &state.config,
        &user,
        Some("Saved to /etc/hostmcp/env. Run: sudo systemctl restart hostmcp"),
    ))
    .into_response()
}

fn write_public_url_env(public_url: &str) -> Result<()> {
    let path = PathBuf::from("/etc/hostmcp/env");
    let bind = std::env::var("HOSTMCP_BIND").unwrap_or_else(|_| "0.0.0.0:8787".into());
    let data_dir =
        std::env::var("HOSTMCP_DATA_DIR").unwrap_or_else(|_| "/var/lib/hostmcp".into());
    let body = format!(
        "HOSTMCP_DATA_DIR={data_dir}\nHOSTMCP_BIND={bind}\nHOSTMCP_PUBLIC_URL={public_url}\n"
    );
    std::fs::write(&path, body).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

fn console_user(state: &AppState, headers: &HeaderMap) -> Option<String> {
    let raw = cookie_value(headers, COOKIE_NAME)?;
    state
        .oauth
        .db()
        .console_session_user(&hash_token(&raw))
        .ok()
        .flatten()
}

fn issue_console_cookie(state: &AppState, username: &str) -> Result<HeaderValue> {
    let token = format!("cs-{}", random_string(40));
    let expires = (Utc::now() + Duration::days(14)).to_rfc3339();
    state
        .oauth
        .db()
        .create_console_session(&hash_token(&token), username, &expires)?;
    let secure = state.config.public_url.starts_with("https://");
    let cookie = if secure {
        format!("{COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Lax; Secure; Max-Age=1209600")
    } else {
        format!("{COOKIE_NAME}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age=1209600")
    };
    HeaderValue::from_str(&cookie).context("cookie header")
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let cookie = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie.split(';') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=')
            && k == name
        {
            return Some(v.to_string());
        }
    }
    None
}

async fn origin_guard(
    request: axum::http::Request<axum::body::Body>,
    next: middleware::Next,
) -> axum::response::Response {
    if let Some(origin) = request.headers().get(header::ORIGIN)
        && let Ok(origin) = origin.to_str()
        && !origin_allowed(origin)
    {
        return axum::http::Response::builder()
            .status(StatusCode::FORBIDDEN)
            .body(axum::body::Body::from("forbidden origin"))
            .unwrap();
    }
    next.run(request).await
}

fn origin_allowed(origin: &str) -> bool {
    if origin == "null" {
        return true;
    }
    origin.starts_with("https://")
        || origin.starts_with("http://")
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    info!("shutdown signal received");
}
