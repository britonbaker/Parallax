//! Axum 0.8 + Dioxus 0.7 SSR server hosted inside `parallax daemon` (ADR 0019).

use std::future::Future;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Query, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use dioxus::prelude::*;
use parallax_core::date::Date;
use parallax_core::gui::{self, AccessMode, EdgeKind, TargetKind};
use parallax_core::headscale::Tailnet;
use parallax_core::logging::{self, Record};
use parallax_core::model::{FirewallBackend, TransportKind};
use parallax_core::names::Resolved;
use parallax_core::secret::Secret;
use parallax_core::{Config, Model};
use parallax_store::gui_auth::{
    hash_password, verify_password, GuiAuthStore, ADMIN_USER, SESSION_TTL_SECS,
};
use serde::Deserialize;
use tokio::net::TcpListener;

use crate::types::{
    ActivityRow, AuthStatus, DashboardSnapshot, ErrorReply, GatewayOverview, GrantRow,
    HeadscaleNodeRow, ListenerRow, LogsResponse, NetworkRow, PasswordRequest, PeerRow, ReachRow,
    ServiceRow, TopoEdge, TopoGrant, TopoPeer, TopoTarget, TopologyDto,
};
use crate::ui::SsrApp;

const SESSION_COOKIE: &str = "parallax_session";
const MAX_LOG_LIMIT: usize = 500;

const ASSET_CSS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.css"));
const ASSET_JS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/parallax_gui_web.js"));
const ASSET_WASM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/parallax_gui_web_bg.wasm"));
const ASSET_BOOT_JS: &str =
    "import init from '/assets/parallax_gui_web.js';\ninit('/assets/parallax_gui_web_bg.wasm');\n";

/// True when the binary was compiled with the full Tailwind CSS + WASM bundle.
pub const HAS_BUNDLED_ASSETS: bool = cfg!(parallax_gui_bundle);

/// Daemon snapshot handed to the GUI on read (zero-copy Arcs from memory).
#[derive(Debug, Clone)]
pub struct SnapshotView {
    pub config: Arc<Config>,
    pub revision: u64,
    pub apply_error: Option<String>,
    pub public_ip: Option<Ipv4Addr>,
    pub names: Resolved,
    pub tailnet: Option<Arc<Tailnet>>,
    pub today: Date,
}

/// Boxed future returned by [`GuiBackend::logs`].
pub type LogsFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<(i64, Record)>, String>> + Send + 'a>>;

/// Bridge between the Axum GUI server and the host daemon (or an in-memory test fake).
pub trait GuiBackend: Send + Sync + std::fmt::Debug {
    fn snapshot(&self) -> Option<SnapshotView>;
    fn logs(&self, peer: Option<String>, limit: usize) -> LogsFuture<'_>;
}

/// Shared state for every Axum route handler.
#[derive(Clone)]
pub struct GuiState {
    pub auth: GuiAuthStore,
    pub backend: Arc<dyn GuiBackend>,
    pub listen_label: String,
}

impl std::fmt::Debug for GuiState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GuiState")
            .field("listen_label", &self.listen_label)
            .finish_non_exhaustive()
    }
}

/// Build the Axum router for the GUI (also used directly in unit tests).
pub fn router(state: GuiState) -> Router {
    Router::new()
        .route("/", get(index_page))
        .route("/overview", get(index_page))
        .route("/topology", get(index_page))
        .route("/peers", get(index_page))
        .route("/grants", get(index_page))
        .route("/networks", get(index_page))
        .route("/logs", get(index_page))
        .route("/healthz", get(healthz))
        .route("/assets/app.css", get(asset_css))
        .route("/assets/boot.js", get(asset_boot_js))
        .route("/assets/parallax_gui_web.js", get(asset_js))
        .route("/assets/parallax_gui_web_bg.wasm", get(asset_wasm))
        .route("/api/auth/status", get(api_auth_status))
        .route("/api/auth/setup", post(api_auth_setup))
        .route("/api/auth/login", post(api_auth_login))
        .route("/api/auth/logout", post(api_auth_logout))
        .route("/api/snapshot", get(api_snapshot))
        .route("/api/logs", get(api_logs))
        .with_state(state)
}

/// Serve the GUI on `listener` until `shutdown` resolves.
pub async fn serve(
    listener: TcpListener,
    state: GuiState,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    axum::serve(listener, router(state))
        .with_graceful_shutdown(shutdown)
        .await
}

/// Bind a TCP listener for `addr` (`server.gui.listen:port`).
pub async fn bind(addr: SocketAddrV4) -> std::io::Result<TcpListener> {
    TcpListener::bind(addr).await
}

fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn security_headers(headers: &mut HeaderMap, cache_control: &'static str) {
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        HeaderName::from_static("x-frame-options"),
        HeaderValue::from_static("DENY"),
    );
    headers.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'",
        ),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static(cache_control));
}

fn with_security(mut resp: Response, cache_control: &'static str) -> Response {
    security_headers(resp.headers_mut(), cache_control);
    resp
}

fn json_error(status: StatusCode, message: impl Into<String>) -> Response {
    with_security(
        (
            status,
            Json(ErrorReply {
                error: message.into(),
            }),
        )
            .into_response(),
        "no-store",
    )
}

fn extract_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    for raw in headers.get_all(COOKIE) {
        let Ok(s) = raw.to_str() else { continue };
        for part in s.split(';') {
            let trimmed = part.trim();
            if let Some((k, v)) = trimmed.split_once('=') {
                if k.trim() == name {
                    return Some(v.trim());
                }
            }
        }
    }
    None
}

fn is_https_request(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .next()
                .is_some_and(|p| p.trim().eq_ignore_ascii_case("https"))
        })
}

fn session_cookie_header(token: &str, max_age: i64, secure: bool) -> Option<HeaderValue> {
    let secure_attr = if secure { "; Secure" } else { "" };
    let val = format!(
        "{SESSION_COOKIE}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}{secure_attr}"
    );
    HeaderValue::from_str(&val).ok()
}

async fn resolve_auth(state: &GuiState, headers: &HeaderMap) -> Result<AuthStatus, String> {
    let has_admin = state
        .auth
        .has_admin()
        .await
        .map_err(|e| format!("checking admin account: {e}"))?;
    let username = if has_admin {
        match extract_cookie(headers, SESSION_COOKIE) {
            Some(tok) => state
                .auth
                .validate_session(tok, now_unix_secs())
                .await
                .map_err(|e| format!("checking session: {e}"))?,
            None => None,
        }
    } else {
        None
    };
    Ok(AuthStatus {
        needs_setup: !has_admin,
        authenticated: username.is_some(),
        username,
        listen_label: state.listen_label.clone(),
    })
}

async fn healthz() -> Response {
    with_security((StatusCode::OK, "ok").into_response(), "no-store")
}

async fn asset_css() -> Response {
    let mut resp = (
        StatusCode::OK,
        [(CONTENT_TYPE, "text/css; charset=utf-8")],
        ASSET_CSS,
    )
        .into_response();
    security_headers(resp.headers_mut(), "public, max-age=300");
    resp
}

async fn asset_boot_js() -> Response {
    let mut resp = (
        StatusCode::OK,
        [(CONTENT_TYPE, "text/javascript; charset=utf-8")],
        ASSET_BOOT_JS,
    )
        .into_response();
    security_headers(resp.headers_mut(), "public, max-age=300");
    resp
}

async fn asset_js() -> Response {
    let mut resp = (
        StatusCode::OK,
        [(CONTENT_TYPE, "text/javascript; charset=utf-8")],
        ASSET_JS,
    )
        .into_response();
    security_headers(resp.headers_mut(), "public, max-age=300");
    resp
}

async fn asset_wasm() -> Response {
    let mut resp = (
        StatusCode::OK,
        [(CONTENT_TYPE, "application/wasm")],
        ASSET_WASM,
    )
        .into_response();
    security_headers(resp.headers_mut(), "public, max-age=300");
    resp
}

async fn index_page(State(state): State<GuiState>, headers: HeaderMap) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(st) => st,
        Err(e) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    let snapshot = if auth.authenticated {
        state
            .backend
            .snapshot()
            .and_then(|v| build_snapshot(&v).ok())
    } else {
        None
    };
    let rendered = dioxus_ssr::render_element(rsx! {
        SsrApp { auth, snapshot }
    });
    let boot_tag = if !ASSET_WASM.is_empty() && !ASSET_JS.is_empty() {
        r#"<script type="module" src="/assets/boot.js"></script>"#
    } else {
        ""
    };
    let html = format!(
        "<!DOCTYPE html>\
         <html lang=\"en\">\
         <head>\
           <meta charset=\"utf-8\">\
           <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
           <title>Parallax</title>\
           <link rel=\"stylesheet\" href=\"/assets/app.css\">\
         </head>\
         <body>\
           <div id=\"main\">{rendered}</div>\
           {boot_tag}\
         </body>\
         </html>"
    );
    with_security(Html(html).into_response(), "no-store")
}

async fn api_auth_status(State(state): State<GuiState>, headers: HeaderMap) -> Response {
    match resolve_auth(&state, &headers).await {
        Ok(st) => with_security(Json(st).into_response(), "no-store"),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

async fn api_auth_setup(
    State(state): State<GuiState>,
    headers: HeaderMap,
    Json(body): Json<PasswordRequest>,
) -> Response {
    let pw = Secret::new(body.password);
    let hash_res = tokio::task::spawn_blocking(move || hash_password(&pw)).await;
    let password_hash = match hash_res {
        Ok(Ok(h)) => h,
        Ok(Err(e)) => return json_error(StatusCode::BAD_REQUEST, e.to_string()),
        Err(e) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("hashing task failed: {e}"),
            )
        }
    };
    let now = now_unix_secs();
    let created = match state.auth.setup_admin_if_empty(&password_hash, now).await {
        Ok(c) => c,
        Err(e) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    if !created {
        return json_error(
            StatusCode::CONFLICT,
            "An admin password is already configured; sign in instead.",
        );
    }
    let uid = match state.auth.user_credentials(ADMIN_USER).await {
        Ok(Some((uid, _))) => uid,
        Ok(None) => {
            return json_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "admin account missing after setup",
            )
        }
        Err(e) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let token = match state.auth.create_session(uid, now, SESSION_TTL_SECS).await {
        Ok(t) => t,
        Err(e) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let status = AuthStatus {
        needs_setup: false,
        authenticated: true,
        username: Some(ADMIN_USER.to_string()),
        listen_label: state.listen_label.clone(),
    };
    let mut resp = Json(status).into_response();
    if let Some(cookie) =
        session_cookie_header(token.expose(), SESSION_TTL_SECS, is_https_request(&headers))
    {
        resp.headers_mut().insert(SET_COOKIE, cookie);
    }
    with_security(resp, "no-store")
}

async fn api_auth_login(
    State(state): State<GuiState>,
    headers: HeaderMap,
    Json(body): Json<PasswordRequest>,
) -> Response {
    let creds = match state.auth.user_credentials(ADMIN_USER).await {
        Ok(c) => c,
        Err(e) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let Some((uid, stored_hash)) = creds else {
        return json_error(
            StatusCode::CONFLICT,
            "No admin password set yet; complete first-run setup.",
        );
    };
    let pw = Secret::new(body.password);
    let ok = tokio::task::spawn_blocking(move || verify_password(&pw, &stored_hash))
        .await
        .unwrap_or(false);
    if !ok {
        return json_error(StatusCode::UNAUTHORIZED, "Invalid admin password.");
    }
    let token = match state
        .auth
        .create_session(uid, now_unix_secs(), SESSION_TTL_SECS)
        .await
    {
        Ok(t) => t,
        Err(e) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let status = AuthStatus {
        needs_setup: false,
        authenticated: true,
        username: Some(ADMIN_USER.to_string()),
        listen_label: state.listen_label.clone(),
    };
    let mut resp = Json(status).into_response();
    if let Some(cookie) =
        session_cookie_header(token.expose(), SESSION_TTL_SECS, is_https_request(&headers))
    {
        resp.headers_mut().insert(SET_COOKIE, cookie);
    }
    with_security(resp, "no-store")
}

async fn api_auth_logout(State(state): State<GuiState>, headers: HeaderMap) -> Response {
    if let Some(tok) = extract_cookie(&headers, SESSION_COOKIE) {
        let _ = state.auth.delete_session(tok).await;
    }
    let mut resp = StatusCode::NO_CONTENT.into_response();
    if let Some(cookie) = session_cookie_header("", 0, is_https_request(&headers)) {
        resp.headers_mut().insert(SET_COOKIE, cookie);
    }
    with_security(resp, "no-store")
}

async fn api_snapshot(State(state): State<GuiState>, headers: HeaderMap) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(st) => st,
        Err(e) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    if !auth.authenticated {
        return json_error(StatusCode::UNAUTHORIZED, "Sign in required.");
    }
    let Some(view) = state.backend.snapshot() else {
        return json_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Gateway configuration is still loading.",
        );
    };
    match build_snapshot(&view) {
        Ok(snap) => with_security(Json(snap).into_response(), "no-store"),
        Err(e) => json_error(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[derive(Debug, Deserialize)]
struct LogsParams {
    peer: Option<String>,
    limit: Option<usize>,
}

async fn api_logs(
    State(state): State<GuiState>,
    headers: HeaderMap,
    Query(params): Query<LogsParams>,
) -> Response {
    let auth = match resolve_auth(&state, &headers).await {
        Ok(st) => st,
        Err(e) => return json_error(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    if !auth.authenticated {
        return json_error(StatusCode::UNAUTHORIZED, "Sign in required.");
    }
    let limit = params.limit.unwrap_or(100).clamp(1, MAX_LOG_LIMIT);
    let peer = params.peer.filter(|p| !p.trim().is_empty());
    match state.backend.logs(peer, limit).await {
        Ok(rows) => {
            let records = rows
                .into_iter()
                .rev()
                .map(|(id, rec)| format_activity_row(id, rec))
                .collect();
            with_security(
                Json(LogsResponse {
                    records,
                    note: None,
                })
                .into_response(),
                "no-store",
            )
        }
        Err(msg) => with_security(
            Json(LogsResponse {
                records: Vec::new(),
                note: Some(msg),
            })
            .into_response(),
            "no-store",
        ),
    }
}

fn format_activity_row(id: i64, rec: Record) -> ActivityRow {
    let transport = if rec.device_id.is_some() {
        "tailscale"
    } else {
        "wireguard"
    }
    .to_string();
    let kind = rec.kind.as_str().to_string();
    let dst = match rec.port {
        Some(p) => format!("{}:{p}", rec.destination),
        None => rec.destination.to_string(),
    };
    let target = rec.hostname.clone().unwrap_or(dst);
    let mut detail = match (&rec.query_type, &rec.method) {
        (Some(qt), _) => qt.clone(),
        (None, Some(m)) => m.clone(),
        (None, None) => rec.protocol.clone(),
    };
    if let Some(real) = rec.real_destination {
        detail.push_str(&format!(" → {real}"));
    }
    if let (Some(bi), Some(bo)) = (rec.bytes_in, rec.bytes_out) {
        detail.push_str(&format!(" · in {bi}B / out {bo}B"));
    }
    let verdict = match rec.kind {
        logging::RecordKind::Opened => "opened".to_string(),
        logging::RecordKind::Closed => "closed".to_string(),
        logging::RecordKind::Blocked => "denied".to_string(),
        logging::RecordKind::BlockedGateway => "denied (gateway)".to_string(),
        logging::RecordKind::Request => rec
            .status
            .map(|c| format!("HTTP {c}"))
            .unwrap_or_else(|| "forwarded".to_string()),
        logging::RecordKind::Refused => rec
            .outcome
            .map(|r| format!("refused ({r})"))
            .unwrap_or_else(|| "refused".to_string()),
        logging::RecordKind::Query => rec.outcome.unwrap_or_else(|| "answered".to_string()),
    };
    ActivityRow {
        id,
        at: rec.time as i64,
        peer: rec.peer,
        transport,
        device: rec.device,
        kind,
        target,
        detail,
        verdict,
    }
}

/// Convert the daemon's validated configuration and learned runtime state into
/// the read-only JSON snapshot for the GUI.
pub fn build_snapshot(view: &SnapshotView) -> Result<DashboardSnapshot, String> {
    let model = Model::resolve(&view.config, view.today)
        .map_err(|e| format!("configuration validation failed: {e}"))?
        .with_public_ip(view.public_ip)
        .with_names(view.names.clone())
        .with_tailnet(view.tailnet.as_deref().cloned());

    let cfg = model.config();
    let srv = &cfg.server;

    let wg_peer_count = cfg
        .peers
        .iter()
        .filter(|p| p.transport == TransportKind::WireGuard)
        .count();
    let ts_peer_count = cfg
        .peers
        .iter()
        .filter(|p| p.transport == TransportKind::Tailscale)
        .count();

    let firewall_backend = match srv.firewall.backend {
        FirewallBackend::Nftables => "nftables",
        FirewallBackend::IptablesNft => "iptables-nft",
    }
    .to_string();

    let listeners = vec![
        ListenerRow {
            name: srv.wireguard.interface.clone(),
            address: format!(
                "{}:{}",
                srv.wireguard.gateway_address(),
                srv.wireguard.listen_port
            ),
            status: "active".into(),
            badge: "WireGuard".into(),
        },
        ListenerRow {
            name: srv.headscale.interface.clone(),
            address: srv.headscale.subnet_router_node.clone(),
            status: if view.tailnet.is_some() {
                "connected".into()
            } else {
                "waiting".into()
            },
            badge: "Tailscale".into(),
        },
        ListenerRow {
            name: "dns".into(),
            address: format!("{}:{}", model.shim_address(), srv.dns.port),
            status: "active".into(),
            badge: "built-in".into(),
        },
        ListenerRow {
            name: "proxy".into(),
            address: format!("{}:{}", model.proxy_address(), srv.proxy.port),
            status: "active".into(),
            badge: "HTTPS".into(),
        },
        ListenerRow {
            name: "gui".into(),
            address: format!("{}:{}", srv.gui.listen, srv.gui.port),
            status: if srv.gui.enabled {
                "active".into()
            } else {
                "off".into()
            },
            badge: if srv.gui.listen.is_loopback() {
                "localhost".into()
            } else {
                "explicit gui".into()
            },
        },
    ];

    let backup_summary = if srv.backup.automatic {
        format!(
            "every {} · keep {} · {}",
            srv.backup.interval,
            srv.backup.keep,
            if srv.backup.encrypt {
                "age encrypted"
            } else {
                "unencrypted"
            }
        )
    } else {
        "automatic off".into()
    };

    let overview = GatewayOverview {
        revision: view.revision,
        apply_error: view.apply_error.clone(),
        firewall_backend,
        public_ip: view.public_ip.map(|ip| ip.to_string()),
        headscale_url: srv.headscale.server_url.clone(),
        headscale_connected: view.tailnet.is_some(),
        peer_count: cfg.peers.len(),
        wg_peer_count,
        ts_peer_count,
        grant_count: cfg.grants.len(),
        tier_count: model.tiers().len(),
        network_count: cfg.networks.len(),
        service_count: cfg.services.len(),
        log_level: format!("{:?}", srv.logs.level).to_ascii_lowercase(),
        log_dns: srv.logs.dns,
        backup_summary,
        listeners,
    };

    let networks = cfg
        .networks
        .iter()
        .map(|n| NetworkRow {
            name: n.name.clone(),
            interface: n.interface.clone(),
            subnet: n.subnet.to_string(),
            mapped_to: n.mapped_to.map(|m| m.to_string()),
            gateway_address: n.gateway_address.map(|g| g.to_string()),
            domains: n.domains.clone(),
            upstream_dns: n.upstream_dns.iter().map(ToString::to_string).collect(),
            masquerade: n.masquerade,
        })
        .collect();

    let services = cfg
        .services
        .iter()
        .map(|s| ServiceRow {
            name: s.name.clone(),
            host: s.host.to_string(),
            resolved: model
                .addresses(&s.host)
                .into_iter()
                .map(|a| a.to_string())
                .collect(),
            ports: s.ports.iter().map(ToString::to_string).collect(),
            proxied: s.is_proxied(),
            hostnames: s.hostnames.clone(),
        })
        .collect();

    let grants = cfg
        .grants
        .iter()
        .map(|g| {
            let peers = cfg
                .peers
                .iter()
                .filter(|p| g.everyone || p.grants.contains(&g.name))
                .map(|p| p.name.clone())
                .collect();
            GrantRow {
                name: g.name.clone(),
                everyone: g.everyone,
                direct: g.name.starts_with("direct:"),
                has_gui: g.rules.contains(&parallax_core::Rule::Gui),
                log: g.log.map(|l| format!("{l:?}").to_ascii_lowercase()),
                log_dns: g.log_dns,
                rules: g.rules.iter().map(ToString::to_string).collect(),
                peers,
            }
        })
        .collect();

    let peers = gui::peer_access_list(&model)
        .into_iter()
        .map(|pa| PeerRow {
            name: pa.peer,
            transport: match pa.transport {
                TransportKind::WireGuard => "wireguard".into(),
                TransportKind::Tailscale => "tailscale".into(),
            },
            active: pa.active,
            enabled: pa.enabled,
            expires: pa.expires,
            identity: pa.identity,
            addresses: pa.addresses,
            tier_label: pa.tier_label,
            grants: pa.grants,
            everyone_grants: pa.everyone_grants,
            log_level: format!("{:?}", pa.log_level).to_ascii_lowercase(),
            log_dns: pa.log_dns,
            can_reach_gui: pa.can_reach_gui,
            public_dns: pa.public_dns,
            internet: pa.internet,
            dns_zones: pa.dns_zones,
            dns_hostnames: pa.dns_hostnames,
            reaches: pa
                .reaches
                .into_iter()
                .map(|r| ReachRow {
                    label: r.label,
                    target: r.target,
                    real: r.real,
                    ports: r.ports,
                    mode: match r.mode {
                        AccessMode::Direct => "direct".into(),
                        AccessMode::Proxied => "proxied".into(),
                        AccessMode::HomePublic => "public".into(),
                        AccessMode::Internet => "internet".into(),
                    },
                })
                .collect(),
        })
        .collect();

    let headscale_nodes = view
        .tailnet
        .as_ref()
        .map(|tn| {
            tn.iter()
                .map(|(&id, m)| {
                    let mapped_peer = cfg
                        .peers
                        .iter()
                        .find(|p| {
                            p.transport == TransportKind::Tailscale
                                && p.tailscale.as_ref().is_some_and(|t| t.user == m.user)
                        })
                        .map(|p| p.name.clone());
                    HeadscaleNodeRow {
                        id,
                        name: m.name.clone(),
                        user: m.user.clone(),
                        address: m.address.to_string(),
                        routes: m.routes.iter().map(ToString::to_string).collect(),
                        mapped_peer,
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let graph = gui::topology(&model);
    let topology = TopologyDto {
        peers: graph
            .peers
            .into_iter()
            .map(|p| TopoPeer {
                id: p.id,
                name: p.name,
                transport: match p.transport {
                    TransportKind::WireGuard => "wireguard".into(),
                    TransportKind::Tailscale => "tailscale".into(),
                },
                active: p.active,
                subtitle: p.subtitle,
            })
            .collect(),
        grants: graph
            .grants
            .into_iter()
            .map(|g| TopoGrant {
                id: g.id,
                name: g.name,
                everyone: g.everyone,
                direct: g.direct,
                has_gui: g.has_gui,
                attached_count: g.attached_count,
                subtitle: g.subtitle,
            })
            .collect(),
        targets: graph
            .targets
            .into_iter()
            .map(|t| TopoTarget {
                id: t.id,
                name: t.name,
                kind: match t.kind {
                    TargetKind::Network => "network".into(),
                    TargetKind::Service => "service".into(),
                    TargetKind::Host => "host".into(),
                    TargetKind::Internet => "internet".into(),
                    TargetKind::PublicDns => "dns".into(),
                    TargetKind::Gui => "gui".into(),
                },
                subtitle: t.subtitle,
            })
            .collect(),
        edges: graph
            .edges
            .into_iter()
            .map(|e| TopoEdge {
                from: e.from,
                to: e.to,
                kind: match e.kind {
                    EdgeKind::WireGuard => "wireguard".into(),
                    EdgeKind::Tailscale => "tailscale".into(),
                    EdgeKind::Direct => "direct".into(),
                    EdgeKind::Everyone => "everyone".into(),
                    EdgeKind::Gui => "gui".into(),
                },
            })
            .collect(),
    };

    Ok(DashboardSnapshot {
        overview,
        networks,
        services,
        grants,
        peers,
        headscale_nodes,
        topology,
        warnings: model.warnings().to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use parallax_core::testing::{canonical_config, today};
    use parallax_store::{Store, TempDir};
    use tower_service::Service;

    #[derive(Debug)]
    struct FakeBackend(SnapshotView);

    impl GuiBackend for FakeBackend {
        fn snapshot(&self) -> Option<SnapshotView> {
            Some(self.0.clone())
        }
        fn logs(&self, _peer: Option<String>, _limit: usize) -> LogsFuture<'_> {
            Box::pin(async { Ok(Vec::new()) })
        }
    }

    async fn call(app: &mut Router, req: Request<Body>) -> (StatusCode, HeaderMap, String) {
        let resp = app.call(req).await.unwrap();
        let status = resp.status();
        let headers = resp.headers().clone();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            headers,
            String::from_utf8_lossy(&bytes).into_owned(),
        )
    }

    #[tokio::test]
    async fn full_auth_ssr_and_snapshot_lifecycle() {
        let dir = TempDir::new_in(&std::env::temp_dir(), "parallax-gui-srv").unwrap();
        let db_path = dir.path().join("parallax.db");
        let mut store = Store::create(&db_path).await.unwrap();
        let cfg = canonical_config();
        store.save(&cfg).await.unwrap();

        let state = GuiState {
            auth: store.gui_auth(),
            backend: Arc::new(FakeBackend(SnapshotView {
                config: Arc::new(cfg),
                revision: 7,
                apply_error: None,
                public_ip: None,
                names: Resolved::new(),
                tailnet: None,
                today: today(),
            })),
            listen_label: "127.0.0.1:20568".into(),
        };
        let mut app = router(state);

        // Unauthenticated SSR shows first-run setup.
        let (st, hdrs, html) = call(
            &mut app,
            Request::builder().uri("/").body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(hdrs.get("x-frame-options").unwrap(), "DENY");
        assert!(html.contains("Set Up Parallax Admin"), "{html}");

        // Snapshot is rejected while unauthenticated.
        let (st, _, _) = call(
            &mut app,
            Request::builder()
                .uri("/api/snapshot")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);

        // Setup creates admin and sets HttpOnly session cookie.
        let (st, hdrs, body) = call(
            &mut app,
            Request::builder()
                .method("POST")
                .uri("/api/auth/setup")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"password":"super-secret-password"}"#))
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "{body}");
        let set_cookie = hdrs.get(SET_COOKIE).unwrap().to_str().unwrap().to_string();
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("SameSite=Lax"));
        let cookie_pair = set_cookie.split(';').next().unwrap().to_string();

        // Second setup attempt is refused with 409.
        let (st, _, _) = call(
            &mut app,
            Request::builder()
                .method("POST")
                .uri("/api/auth/setup")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"password":"another-password"}"#))
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::CONFLICT);

        // Snapshot works with session cookie and includes canonical peers & topology.
        let (st, _, body) = call(
            &mut app,
            Request::builder()
                .uri("/api/snapshot")
                .header(COOKIE, &cookie_pair)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK, "{body}");
        let snap: DashboardSnapshot = serde_json::from_str(&body).unwrap();
        assert_eq!(snap.overview.revision, 7);
        assert_eq!(snap.peers.len(), 3);
        assert_eq!(snap.topology.grants.len(), 2);

        // Authenticated SSR renders the Topology workspace directly.
        let (st, _, html) = call(
            &mut app,
            Request::builder()
                .uri("/")
                .header(COOKIE, &cookie_pair)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert!(html.contains("sister-phone"), "{html}");
        assert!(html.contains("What can this peer reach?"), "{html}");

        // Logout invalidates the session.
        let (st, _, _) = call(
            &mut app,
            Request::builder()
                .method("POST")
                .uri("/api/auth/logout")
                .header(COOKIE, &cookie_pair)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::NO_CONTENT);

        let (st, _, _) = call(
            &mut app,
            Request::builder()
                .uri("/api/snapshot")
                .header(COOKIE, &cookie_pair)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);

        // Wrong password returns 401, right password returns 200.
        let (st, _, _) = call(
            &mut app,
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(r#"{"password":"wrong-password"}"#))
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);

        let (st, hdrs, _) = call(
            &mut app,
            Request::builder()
                .method("POST")
                .uri("/api/auth/login")
                .header(CONTENT_TYPE, "application/json")
                .header("x-forwarded-proto", "https")
                .body(Body::from(r#"{"password":"super-secret-password"}"#))
                .unwrap(),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert!(hdrs
            .get(SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("Secure"));
    }
}
