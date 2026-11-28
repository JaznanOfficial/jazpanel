use std::sync::Arc;

use anyhow::{Context, Result};
use axum::{
    Router,
    extract::State,
    http::HeaderValue,
    middleware,
    response::Html,
    routing::get,
};
use rmcp::transport::{
    StreamableHttpServerConfig,
    streamable_http_server::{
        session::local::LocalSessionManager, tower::StreamableHttpService,
    },
};
use tower_http::cors::{Any, CorsLayer};
use tower_http::trace::TraceLayer;
use tracing::info;

use crate::AppState;
use crate::mcp::HostMcp;
use crate::oauth::{oauth_routes, validate_token_middleware};
use crate::setup_page;

pub async fn run(state: Arc<AppState>) -> Result<()> {
    let bind = state.config.bind.clone();
    let public = state.config.public_url.clone();

    let state_for_factory = state.clone();
    let mcp_service = StreamableHttpService::new(
        move || Ok(HostMcp::new(state_for_factory.clone())),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default(),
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

async fn index(State(state): State<Arc<AppState>>) -> Html<String> {
    Html(setup_page::render(&state.config))
}

async fn healthz() -> &'static str {
    "ok"
}

async fn origin_guard(
    request: axum::http::Request<axum::body::Body>,
    next: middleware::Next,
) -> axum::response::Response {
    // DNS-rebinding soft check: if Origin is present and clearly not local/https public, reject.
    // Clients without Origin (Claude CLI, curl) still work.
    if let Some(origin) = request.headers().get(axum::http::header::ORIGIN)
        && let Ok(origin) = origin.to_str()
        && !origin_allowed(origin)
    {
        return axum::http::Response::builder()
            .status(axum::http::StatusCode::FORBIDDEN)
            .body(axum::body::Body::from("forbidden origin"))
            .unwrap();
    }
    next.run(request).await
}

fn origin_allowed(origin: &str) -> bool {
    if origin == "null" {
        return true;
    }
    // Allow any https origin (MCP clients) and localhost for admin debugging.
    origin.starts_with("https://")
        || origin.starts_with("http://127.0.0.1")
        || origin.starts_with("http://localhost")
        || origin.starts_with("http://[::1]")
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    info!("shutdown signal received");
}

#[allow(dead_code)]
fn header_str(v: &HeaderValue) -> Option<&str> {
    v.to_str().ok()
}
