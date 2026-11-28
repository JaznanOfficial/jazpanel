use std::sync::Arc;

use axum::{
    Form, Json, Router,
    body::Body,
    extract::{Query, State},
    http::{Request, StatusCode, header},
    middleware::Next,
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use crate::AppState;

use super::store::basic_auth_decode;

pub fn oauth_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/.well-known/oauth-authorization-server",
            get(authorization_server_metadata).options(authorization_server_metadata),
        )
        .route(
            "/.well-known/oauth-protected-resource",
            get(protected_resource_root).options(protected_resource_root),
        )
        .route(
            "/.well-known/oauth-protected-resource/mcp",
            get(protected_resource_mcp).options(protected_resource_mcp),
        )
        .route("/oauth/authorize", get(authorize_get).post(authorize_post))
        .route("/oauth/token", post(token).options(token))
        .route("/oauth/register", post(register).options(register))
}

async fn authorization_server_metadata(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let base = &state.config.public_url;
    Json(serde_json::json!({
        "issuer": base,
        "authorization_endpoint": format!("{base}/oauth/authorize"),
        "token_endpoint": format!("{base}/oauth/token"),
        "registration_endpoint": format!("{base}/oauth/register"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none", "client_secret_post", "client_secret_basic"],
        "scopes_supported": ["mcp"],
        "service_documentation": base,
    }))
}

async fn protected_resource_root(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    protected_resource_body(&state)
}

async fn protected_resource_mcp(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    protected_resource_body(&state)
}

fn protected_resource_body(state: &AppState) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "resource": state.config.mcp_url(),
        "authorization_servers": [state.config.public_url.clone()],
        "scopes_supported": ["mcp"],
        "bearer_methods_supported": ["header"],
    }))
}

#[derive(Debug, Deserialize)]
struct AuthorizeQuery {
    response_type: Option<String>,
    client_id: String,
    redirect_uri: String,
    scope: Option<String>,
    state: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
}

async fn authorize_get(
    State(state): State<Arc<AppState>>,
    Query(q): Query<AuthorizeQuery>,
) -> Response {
    if q.response_type.as_deref().unwrap_or("code") != "code" {
        return oauth_error(StatusCode::BAD_REQUEST, "unsupported_response_type", "only code is supported");
    }
    match state
        .oauth
        .validate_client_redirect(&q.client_id, &q.redirect_uri)
    {
        Ok(true) => {}
        Ok(false) => {
            return oauth_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "invalid client_id or redirect_uri",
            );
        }
        Err(e) => {
            return oauth_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error", &e.to_string());
        }
    }

    let html = login_page_html(
        &q.client_id,
        &q.redirect_uri,
        q.scope.as_deref().unwrap_or("mcp"),
        q.state.as_deref().unwrap_or(""),
        q.code_challenge.as_deref().unwrap_or(""),
        q.code_challenge_method.as_deref().unwrap_or("S256"),
        None,
    );
    Html(html).into_response()
}

#[derive(Debug, Deserialize)]
struct AuthorizeForm {
    client_id: String,
    redirect_uri: String,
    scope: String,
    state: String,
    code_challenge: String,
    code_challenge_method: String,
    username: String,
    password: String,
    approved: Option<String>,
}

async fn authorize_post(
    State(state): State<Arc<AppState>>,
    Form(form): Form<AuthorizeForm>,
) -> Response {
    if form.approved.as_deref() == Some("false") {
        let mut url = format!(
            "{}?error=access_denied&error_description=user_denied",
            form.redirect_uri
        );
        if !form.state.is_empty() {
            url.push_str(&format!("&state={}", urlencoding_minimal(&form.state)));
        }
        return Redirect::to(&url).into_response();
    }

    let ok = match state.oauth.verify_password(&form.username, &form.password) {
        Ok(v) => v,
        Err(e) => {
            return oauth_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error", &e.to_string());
        }
    };
    if !ok {
        let html = login_page_html(
            &form.client_id,
            &form.redirect_uri,
            &form.scope,
            &form.state,
            &form.code_challenge,
            &form.code_challenge_method,
            Some("Invalid username or password"),
        );
        return Html(html).into_response();
    }

    let challenge = if form.code_challenge.is_empty() {
        None
    } else {
        Some(form.code_challenge.as_str())
    };
    let method = if form.code_challenge_method.is_empty() {
        None
    } else {
        Some(form.code_challenge_method.as_str())
    };

    let code = match state.oauth.create_auth_code(
        &form.client_id,
        &form.redirect_uri,
        Some(&form.scope),
        challenge,
        method,
        &form.username,
    ) {
        Ok(c) => c,
        Err(e) => {
            return oauth_error(StatusCode::INTERNAL_SERVER_ERROR, "server_error", &e.to_string());
        }
    };

    let mut url = format!("{}?code={}", form.redirect_uri, urlencoding_minimal(&code));
    if !form.state.is_empty() {
        url.push_str(&format!("&state={}", urlencoding_minimal(&form.state)));
    }
    info!("oauth authorize approved for client {}", form.client_id);
    Redirect::to(&url).into_response()
}

#[derive(Debug, Deserialize)]
struct RegisterRequest {
    client_name: Option<String>,
    redirect_uris: Vec<String>,
    #[serde(default)]
    grant_types: Option<Vec<String>>,
    #[serde(default)]
    response_types: Option<Vec<String>>,
    #[serde(default)]
    token_endpoint_auth_method: Option<String>,
}

#[derive(Debug, Serialize)]
struct RegisterResponse {
    client_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    client_secret: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    client_name: Option<String>,
    redirect_uris: Vec<String>,
    grant_types: Vec<String>,
    response_types: Vec<String>,
    token_endpoint_auth_method: String,
}

async fn register(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RegisterRequest>,
) -> Response {
    let _ = req.grant_types;
    let _ = req.response_types;
    let auth_method = req
        .token_endpoint_auth_method
        .unwrap_or_else(|| "none".into());

    match state
        .oauth
        .register_client(req.client_name.clone(), req.redirect_uris.clone())
    {
        Ok(client) => {
            let body = RegisterResponse {
                client_id: client.client_id,
                client_secret: if auth_method == "none" {
                    None
                } else {
                    client.client_secret
                },
                client_name: client.client_name,
                redirect_uris: client.redirect_uris,
                grant_types: vec![
                    "authorization_code".into(),
                    "refresh_token".into(),
                ],
                response_types: vec!["code".into()],
                token_endpoint_auth_method: auth_method,
            };
            (StatusCode::CREATED, Json(body)).into_response()
        }
        Err(e) => oauth_error(StatusCode::BAD_REQUEST, "invalid_client_metadata", &e.to_string()),
    }
}

#[derive(Debug, Deserialize)]
struct TokenForm {
    grant_type: String,
    #[serde(default)]
    code: String,
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    client_secret: String,
    #[serde(default)]
    redirect_uri: String,
    #[serde(default)]
    code_verifier: Option<String>,
    #[serde(default)]
    refresh_token: String,
}

async fn token(State(state): State<Arc<AppState>>, request: Request<Body>) -> Response {
    let headers = request.headers().clone();
    let basic = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(basic_auth_decode);

    let bytes = match axum::body::to_bytes(request.into_body(), 64 * 1024).await {
        Ok(b) => b,
        Err(e) => {
            return oauth_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                &format!("body: {e}"),
            );
        }
    };

    let form: TokenForm = match serde_urlencoded::from_bytes(&bytes) {
        Ok(f) => f,
        Err(e) => {
            return oauth_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                &format!("form: {e}"),
            );
        }
    };

    let client_id = if !form.client_id.is_empty() {
        form.client_id.clone()
    } else if let Some((id, _)) = &basic {
        id.clone()
    } else {
        String::new()
    };

    let _ = form.client_secret;

    match form.grant_type.as_str() {
        "authorization_code" => {
            if client_id.is_empty() {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_client", "missing client_id");
            }
            match state.oauth.exchange_code(
                &form.code,
                &client_id,
                &form.redirect_uri,
                form.code_verifier.as_deref(),
            ) {
                Ok((access, refresh, expires_in)) => Json(serde_json::json!({
                    "access_token": access,
                    "token_type": "Bearer",
                    "expires_in": expires_in,
                    "refresh_token": refresh,
                    "scope": "mcp",
                }))
                .into_response(),
                Err(e) => {
                    warn!("token exchange failed: {e}");
                    oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", &e.to_string())
                }
            }
        }
        "refresh_token" => {
            match state
                .oauth
                .refresh(&form.refresh_token, (!client_id.is_empty()).then_some(client_id.as_str()))
            {
                Ok((access, refresh, expires_in)) => Json(serde_json::json!({
                    "access_token": access,
                    "token_type": "Bearer",
                    "expires_in": expires_in,
                    "refresh_token": refresh,
                    "scope": "mcp",
                }))
                .into_response(),
                Err(e) => {
                    warn!("refresh failed: {e}");
                    oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", &e.to_string())
                }
            }
        }
        other => oauth_error(
            StatusCode::BAD_REQUEST,
            "unsupported_grant_type",
            &format!("unsupported grant_type: {other}"),
        ),
    }
}

pub async fn validate_token_middleware(
    State(state): State<Arc<AppState>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .map(str::to_string);

    let Some(token) = token else {
        return unauthorized(&state);
    };

    match state.oauth.validate_access_token(&token) {
        Ok(Some(_)) => next.run(request).await,
        Ok(None) => unauthorized(&state),
        Err(e) => {
            warn!("token validation error: {e}");
            unauthorized(&state)
        }
    }
}

fn unauthorized(state: &AppState) -> Response {
    let challenge = format!(
        r#"Bearer FAKESECRET_g3h4i5j6k7l8m9n0o1p2="{}""#,
        state.config.resource_metadata_url()
    );
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, challenge)],
        Json(serde_json::json!({
            "error": "invalid_token",
            "error_description": "Bearer access token required"
        })),
    )
        .into_response()
}

fn oauth_error(status: StatusCode, error: &str, description: &str) -> Response {
    (
        status,
        Json(serde_json::json!({
            "error": error,
            "error_description": description,
        })),
    )
        .into_response()
}

fn urlencoding_minimal(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn login_page_html(
    client_id: &str,
    redirect_uri: &str,
    scope: &str,
    state: &str,
    code_challenge: &str,
    code_challenge_method: &str,
    error: Option<&str>,
) -> String {
    let err = error
        .map(|e| format!(r#"<p class="err">{e}</p>"#))
        .unwrap_or_default();
    format!(
        r##"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>HostMCP — Sign in</title>
<style>
  :root {{ color-scheme: light dark; --bg:#0f1419; --fg:#e7ecf1; --muted:#8b9aab; --accent:#3d9a6a; --card:#1a222c; --err:#e25c5c; }}
  * {{ box-sizing: border-box; }}
  body {{ margin:0; min-height:100vh; font-family: ui-sans-serif, system-ui, sans-serif; background: radial-gradient(1200px 600px at 10% -10%, #1e3a2f 0%, transparent 55%), var(--bg); color: var(--fg); display:grid; place-items:center; padding:24px; }}
  .card {{ width:100%; max-width:420px; background:var(--card); border:1px solid #2a3542; border-radius:14px; padding:28px; }}
  h1 {{ margin:0 0 6px; font-size:1.35rem; letter-spacing:-0.02em; }}
  p {{ margin:0 0 16px; color:var(--muted); font-size:0.95rem; line-height:1.45; }}
  label {{ display:block; font-size:0.8rem; color:var(--muted); margin:12px 0 6px; }}
  input {{ width:100%; padding:10px 12px; border-radius:8px; border:1px solid #334155; background:#0f1419; color:var(--fg); }}
  .actions {{ display:flex; gap:10px; margin-top:20px; }}
  button {{ flex:1; padding:11px 14px; border:0; border-radius:8px; font-weight:600; cursor:pointer; }}
  .ok {{ background:var(--accent); color:#04140c; }}
  .no {{ background:transparent; color:var(--muted); border:1px solid #334155; }}
  .err {{ color:var(--err); margin-bottom:8px; }}
  code {{ font-size:0.8rem; color:#9fbfa8; word-break:break-all; }}
</style>
</head>
<body>
  <form class="card" method="post" action="/oauth/authorize">
    <h1>HostMCP</h1>
    <p>Authorize <code>{client_id}</code> to use MCP tools on this server.<br/>Redirect: <code>{redirect_uri}</code></p>
    {err}
    <input type="hidden" name="client_id" value="{client_id}"/>
    <input type="hidden" name="redirect_uri" value="{redirect_uri}"/>
    <input type="hidden" name="scope" value="{scope}"/>
    <input type="hidden" name="state" value="{state}"/>
    <input type="hidden" name="code_challenge" value="{code_challenge}"/>
    <input type="hidden" name="code_challenge_method" value="{code_challenge_method}"/>
    <label for="username">Username</label>
    <input id="username" name="username" autocomplete="username" required/>
    <label for="password">Password</label>
    <input id="password" name="password" type="password" autocomplete="current-password" required/>
    <div class="actions">
      <button class="no" type="submit" name="approved" value="false">Deny</button>
      <button class="ok" type="submit" name="approved" value="true">Allow</button>
    </div>
  </form>
</body>
</html>
"##
    )
}
