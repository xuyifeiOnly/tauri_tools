//! Header-opted-in root protocol, not a new public path. Hosted trusted HTML
//! can exercise an administrator's authority: CSRF is NOT same-origin isolation.
use crate::{
    access::{AccessStore, NewShare, UpdateShare},
    config::Config,
    share_management::ShareManagement,
    web_auth::{self, WebAuth},
};
use axum::{
    extract::{ConnectInfo, Request},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, SocketAddr};

/// Use the real TCP peer only; forwarded headers cannot grant management access.
pub(crate) fn management_peer(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_loopback() || v.is_private(),
        IpAddr::V6(v) => v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00,
    }
}

fn lan_mapping(c: &Config, id: &str) -> bool {
    c.mappings
        .iter()
        .any(|m| m.id == id && m.enabled && m.allow_lan)
}

fn lan_command(c: &Config, access: &AccessStore, command: &Command) -> bool {
    match command {
        Command::Create { mapping_id, .. } => lan_mapping(c, mapping_id),
        Command::Update { id } | Command::Revoke { id } | Command::Delete { id } => access
            .snapshot()
            .shares
            .iter()
            .any(|s| s.view.id == *id && lan_mapping(c, &s.view.binding.mapping_id)),
    }
}

pub(crate) const QUERY: &str = "__suixiang=management-v1";
const HEADER: &str = "x-suixiang-management";
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Command {
    Create {
        #[serde(rename = "mappingId")]
        mapping_id: String,
        relative: String,
    },
    Update {
        id: String,
    },
    Revoke {
        id: String,
    },
    Delete {
        id: String,
    },
}
pub(crate) struct Pending {
    command: Command,
    session: String,
    cookie: String,
    revision: u64,
    expires: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Submission {
    challenge: String,
    command: Command,
    // Different operations accept only their exact typed input, below.
    input: Option<Input>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Input {
    New(NewShare),
    Update(UpdateShare),
}
fn nonce() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}
pub(crate) fn endpoint(c: &Config) -> String {
    format!(
        "{}/?{QUERY}",
        c.base_path
            .split('/')
            .map(crate::share_management::encoded_prefix_segment)
            .collect::<Vec<_>>()
            .join("/")
    )
}
/// Ordinary clickable navigation: no special header, no reserved file path or
/// server query interception. Task3's authenticated root renderer reads the hash
/// to select its shares view, then fetches endpoint() with the API header.
pub(crate) fn workspace_url(c: &Config) -> String {
    format!("{}#suixiang-shares", endpoint(c).split('?').next().unwrap())
}
pub(crate) fn matches(c: &Config, r: &Request) -> bool {
    let path = r.uri().path();
    (path == "/" || path == endpoint(c).split('?').next().unwrap())
        && r.uri().query() == Some(QUERY)
        && r.headers().get_all(HEADER).iter().count() == 1
        && r.headers().get(HEADER).is_some_and(|v| v == "1")
}
fn reply(status: StatusCode, value: serde_json::Value) -> Response {
    let mut r = (status, Json(value)).into_response();
    for (key, value) in [
        (header::CACHE_CONTROL, "no-store"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; frame-ancestors 'none'",
        ),
    ] {
        r.headers_mut().insert(key, value.parse().unwrap());
    }
    r
}
fn error(status: StatusCode) -> Response {
    reply(status, serde_json::json!({"error": status.as_u16()}))
}
pub(crate) async fn dispatch(
    c: &Config,
    access: &AccessStore,
    auth: &WebAuth,
    service: &ShareManagement,
    r: &mut Request,
) -> Response {
    let response = handle(c, access, auth, service, r).await;
    // Errors from shared reader also retain the protocol's non-cacheable headers.
    let mut response = response;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    response
        .headers_mut()
        .insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    response
        .headers_mut()
        .insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    response
}
async fn handle(
    c: &Config,
    access: &AccessStore,
    auth: &WebAuth,
    service: &ShareManagement,
    r: &mut Request,
) -> Response {
    let Some(peer) = r
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|p| p.0.ip())
    else {
        return error(StatusCode::FORBIDDEN);
    };
    if !management_peer(peer) {
        return error(StatusCode::FORBIDDEN);
    }
    let lan = !peer.is_loopback();
    if r.method() != "GET" && r.method() != "POST" {
        return error(StatusCode::METHOD_NOT_ALLOWED);
    }
    let (grant, session) = match auth.management_session(r.headers()) {
        Ok(g) => g,
        Err(s) => return error(s),
    };
    if service.list().is_err() {
        return error(StatusCode::SERVICE_UNAVAILABLE);
    }
    if !web_auth::same_site(r.headers()) {
        return error(StatusCode::FORBIDDEN);
    }
    let cookie_name = auth.management_cookie();
    let cookie = match web_auth::unique_cookie(r.headers(), &cookie_name) {
        Ok(c) => c,
        Err(_) => return error(StatusCode::BAD_REQUEST),
    };
    let now = crate::access_auth::now();
    if r.method() == "GET" {
        let headers = r.headers().get_all("x-suixiang-command");
        if headers.iter().count() > 1 {
            return error(StatusCode::BAD_REQUEST);
        }
        if let Some(value) = headers.iter().next() {
            if value.as_bytes().len() > 8192 {
                return error(StatusCode::BAD_REQUEST);
            }
            let Ok(command) = serde_json::from_slice::<Command>(value.as_bytes()) else {
                return error(StatusCode::BAD_REQUEST);
            };
            if lan && !lan_command(c, access, &command) {
                return error(StatusCode::FORBIDDEN);
            }
            let token = nonce();
            let cookie = nonce();
            let mut pending = auth.management.lock().unwrap();
            pending.retain(|_, p| now < p.expires);
            if pending.len() >= 4096 {
                return error(StatusCode::SERVICE_UNAVAILABLE);
            }
            if !grant.is_current(access, now) {
                return error(StatusCode::UNAUTHORIZED);
            }
            pending.insert(
                token.clone(),
                Pending {
                    command,
                    session,
                    cookie: cookie.clone(),
                    revision: grant.revision,
                    expires: now.saturating_add(600),
                },
            );
            let mut response = reply(
                StatusCode::OK,
                serde_json::json!({"challenge":token,"expiresAt":now.saturating_add(600)}),
            );
            response.headers_mut().insert(
                header::SET_COOKIE,
                format!("{cookie_name}={cookie}; Path=/; HttpOnly; SameSite=Strict; Max-Age=600")
                    .parse()
                    .unwrap(),
            );
            return response;
        }
        // LAN administrators manage shared directories, not public access telemetry.
        if lan
            && r.headers()
                .get("x-suixiang-view")
                .is_some_and(|v| v == "visits" || v == "geo")
        {
            return error(StatusCode::FORBIDDEN);
        }
        // 访问日志是只读视图，和分享列表共用同一套会话与管理协议。
        if r.headers()
            .get("x-suixiang-view")
            .is_some_and(|v| v == "visits")
        {
            let log = r
                .extensions()
                .get::<std::sync::Arc<crate::visits::VisitLog>>()
                .cloned();
            let kind = r
                .headers()
                .get("x-suixiang-kind")
                .and_then(|v| v.to_str().ok())
                .filter(|v| matches!(*v, "folder" | "share" | "app" | "auth" | "probe"));
            let (visits, total, dropped) = match log {
                Some(log) => log.recent(2000, kind),
                None => (vec![], 0, 0),
            };
            return reply(
                StatusCode::OK,
                serde_json::json!({
                    "visits": visits,
                    "total": total,
                    "dropped": dropped,
                    "retentionDays": crate::visits::RETENTION_SECS / 86_400,
                }),
            );
        }
        // IP 归属地：同样是只读视图，共用管理员会话。只把公网 IP 送去查询，
        // 本机 / 局域网由 geo 模块直接跳过，不统计、不外发。
        if r.headers()
            .get("x-suixiang-view")
            .is_some_and(|v| v == "geo")
        {
            let Some(raw) = r
                .headers()
                .get("x-suixiang-ips")
                .and_then(|v| v.to_str().ok())
            else {
                return error(StatusCode::BAD_REQUEST);
            };
            if raw.len() > 4096 {
                return error(StatusCode::BAD_REQUEST);
            }
            let lookup = r
                .extensions()
                .get::<std::sync::Arc<crate::geo::GeoLookup>>()
                .cloned();
            let result = match lookup {
                Some(geo) => geo.resolve(raw).await,
                None => crate::geo::GeoResult {
                    entries: Default::default(),
                    failed: Vec::new(),
                },
            };
            return reply(
                StatusCode::OK,
                serde_json::json!({
                    "geo": result.entries,
                    "failed": result.failed,
                    "sources": ["ip.sb", "iplocation.net"],
                }),
            );
        }
        let mut list = match service.list() {
            Ok(list) => list,
            Err(_) => return error(StatusCode::SERVICE_UNAVAILABLE),
        };
        if lan {
            list.retain(|s| lan_mapping(c, &s.mapping_id));
        }
        if !grant.is_current(access, crate::access_auth::now()) {
            return error(StatusCode::UNAUTHORIZED);
        }
        return reply(StatusCode::OK, serde_json::json!({"shares":list}));
    }
    let Some(cookie) = cookie.filter(|c| !c.is_empty()) else {
        return error(StatusCode::FORBIDDEN);
    };
    if !r.headers().contains_key(header::ORIGIN) {
        return error(StatusCode::FORBIDDEN);
    }
    if r.headers().get_all(header::CONTENT_TYPE).iter().count() != 1
        || !r
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| {
                v.split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .eq_ignore_ascii_case("application/json")
            })
    {
        return error(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let body = match auth.read_body(r).await {
        Ok(b) => b,
        Err(r) => return error(r.status()),
    };
    let Ok(submission) = serde_json::from_slice::<Submission>(&body) else {
        return error(StatusCode::BAD_REQUEST);
    };
    if lan && !lan_command(c, access, &submission.command) {
        return error(StatusCode::FORBIDDEN);
    }
    {
        let mut pending = auth.management.lock().unwrap();
        let Some(p) = pending.get(&submission.challenge) else {
            return error(StatusCode::FORBIDDEN);
        };
        if p.command != submission.command
            || p.cookie != cookie
            || p.session != session
            || p.revision != grant.revision
            || crate::access_auth::now() >= p.expires
        {
            return error(StatusCode::FORBIDDEN);
        }
        pending.remove(&submission.challenge);
    }
    if !grant.is_current(access, crate::access_auth::now()) {
        return error(StatusCode::UNAUTHORIZED);
    }
    let service = service.with_grant(grant.clone());
    let input = submission.input;
    let result = match submission.command {
        Command::Create {
            mapping_id,
            relative,
        } => match input {
            Some(Input::New(input))
                if input.mapping_id == mapping_id && input.relative == relative =>
            {
                service
                    .create(input)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|_| "failed".into()))
            }
            _ => return error(StatusCode::BAD_REQUEST),
        },
        Command::Update { id } => match input {
            Some(Input::Update(input)) => service
                .update(&id, input)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|_| "failed".into())),
            _ => return error(StatusCode::BAD_REQUEST),
        },
        Command::Revoke { id } if input.is_none() => {
            service.revoke(&id).await.map(|_| serde_json::Value::Null)
        }
        Command::Delete { id } if input.is_none() => {
            service.delete(&id).await.map(|_| serde_json::Value::Null)
        }
        _ => return error(StatusCode::BAD_REQUEST),
    };
    if !grant.is_current(access, crate::access_auth::now()) {
        return error(StatusCode::UNAUTHORIZED);
    }
    match result {
        Ok(value) => reply(StatusCode::OK, serde_json::json!({"result":value})),
        Err(_) => error(StatusCode::CONFLICT),
    }
}
