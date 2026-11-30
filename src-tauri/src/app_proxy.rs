//! Loopback reverse proxy for configured ports (`{base_path}/_app/{route}/`).
//! The upstream port comes from Config only — never from the request — so a crafted
//! path cannot reach an unconfigured port. Gateway credentials and gateway cookies
//! are never forwarded: the local service must not see the administrator authority.
use crate::config::PortMapping;
use axum::{
    body::Body,
    extract::Request,
    http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use std::{sync::LazyLock, time::Duration};

const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(5))
        .pool_idle_timeout(Duration::from_secs(30))
        // A configured app may legitimately redirect; pass 3xx through instead of
        // following it into another origin.
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap_or_default()
});

/// Split `/_app/<route><rest>` without decoding: the rest is forwarded byte-for-byte.
pub(crate) fn split(local: &str) -> Option<(&str, &str)> {
    let tail = local.strip_prefix("/_app/")?;
    let end = tail.find('/').unwrap_or(tail.len());
    let route = &tail[..end];
    if route.is_empty() {
        return None;
    }
    Some((route, &tail[end..]))
}

/// A share ticket is a bearer secret carried in the URL exactly once, exchanged for a
/// cookie scoped to this app's own path: sub-resources (JS/CSS) are then admitted
/// without keeping the secret in every request, history entry, or referrer.
pub(crate) enum ShareTicket {
    /// Not a ticket request: fall back to administrator authentication.
    Fallback,
    /// Cookie presented and still valid.
    Admitted,
    /// Valid `?k=`: plant the cookie and redirect to the same URL without it.
    Issued(Response),
    /// `?k=` supplied but wrong or expired.
    Rejected(Response),
}

const TICKET_TTL: u64 = 7 * 24 * 60 * 60;

fn ticket_name(app: &PortMapping) -> String {
    format!("suixiang_app_{}", app.id)
}

/// Length-independent compare: a ticket must not be guessable byte by byte.
fn same_secret(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b) {
        diff |= x ^ y;
    }
    diff == 0
}

fn presented_cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| {
            let (key, value) = pair.trim().split_once('=')?;
            (key == name).then_some(value)
        })
        .next()
}

fn supplied_key(r: &Request) -> Option<String> {
    r.uri().query()?.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == "k").then(|| {
            percent_encoding::percent_decode_str(value)
                .decode_utf8_lossy()
                .into_owned()
        })
    })
}

/// The same URL minus the ticket, so it never stays in history or a bookmark.
fn redirect_target(r: &Request) -> String {
    let kept: Vec<&str> = r
        .uri()
        .query()
        .map(|q| {
            q.split('&')
                .filter(|pair| pair.split_once('=').map(|(key, _)| key) != Some("k"))
                .collect()
        })
        .unwrap_or_default();
    if kept.is_empty() {
        r.uri().path().to_string()
    } else {
        format!("{}?{}", r.uri().path(), kept.join("&"))
    }
}

fn ticket_cookie(app: &PortMapping, public_prefix: &str, r: &Request, now: u64) -> String {
    let max_age = app
        .expires_at
        .map_or(TICKET_TTL, |end| end.saturating_sub(now))
        .max(1);
    let mut value = format!(
        "{}={}; Path={public_prefix}; Max-Age={max_age}; HttpOnly; SameSite=Lax",
        ticket_name(app),
        app.access_key
    );
    // The tunnel terminates TLS upstream; trust the forwarding header for that flag.
    let https = r
        .headers()
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("https"));
    if https {
        value.push_str("; Secure");
    }
    value
}

/// Drop `k` from the request URI so the ticket is never forwarded to the local app.
fn without_ticket(r: &mut Request) {
    let Some(query) = r.uri().query() else {
        return;
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| pair.split_once('=').map(|(key, _)| key) != Some("k"))
        .collect();
    let path = r.uri().path().to_string();
    let rebuilt = if kept.is_empty() {
        path
    } else {
        format!("{path}?{}", kept.join("&"))
    };
    if let Ok(uri) = rebuilt.parse() {
        *r.uri_mut() = uri;
    }
}

pub(crate) fn share_ticket(
    app: &PortMapping,
    r: &mut Request,
    public_prefix: &str,
    now: u64,
) -> ShareTicket {
    if app.access_key.is_empty() {
        return ShareTicket::Fallback;
    }
    let live = app.expires_at.is_none_or(|end| now < end);
    if live
        && presented_cookie(r.headers(), &ticket_name(app))
            .is_some_and(|value| same_secret(value.trim().as_bytes(), app.access_key.as_bytes()))
    {
        without_ticket(r);
        return ShareTicket::Admitted;
    }
    let Some(supplied) = supplied_key(r) else {
        return ShareTicket::Fallback;
    };
    if !live || !same_secret(supplied.as_bytes(), app.access_key.as_bytes()) {
        return ShareTicket::Rejected(text(StatusCode::FORBIDDEN, "分享链接无效或已过期"));
    }
    let mut response = (StatusCode::FOUND, "").into_response();
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    if let Ok(target) = HeaderValue::from_str(&redirect_target(r)) {
        headers.insert(header::LOCATION, target);
    }
    if let Ok(cookie) = HeaderValue::from_str(&ticket_cookie(app, public_prefix, r, now)) {
        headers.append(header::SET_COOKIE, cookie);
    }
    ShareTicket::Issued(response)
}

pub(crate) async fn forward(
    app: &PortMapping,
    public_prefix: &str,
    rest: &str,
    r: Request,
) -> Response {
    if r.headers()
        .get(header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
    {
        return text(
            StatusCode::NOT_IMPLEMENTED,
            "该端口映射暂不支持 WebSocket（如 Vite HMR），请改用 SSE 或轮询",
        );
    }
    // Already split by the dispatcher, still percent-encoded: forward byte-for-byte.
    let rest = if rest.is_empty() { "/" } else { rest };
    let url = match r.uri().query() {
        Some(q) => format!("http://127.0.0.1:{}{rest}?{q}", app.local_port),
        None => format!("http://127.0.0.1:{}{rest}", app.local_port),
    };
    let method = match reqwest::Method::from_bytes(r.method().as_str().as_bytes()) {
        Ok(m) => m,
        Err(_) => return text(StatusCode::METHOD_NOT_ALLOWED, "不支持该请求方法"),
    };
    let has_body = r.headers().contains_key(header::CONTENT_LENGTH)
        || r.headers().contains_key(header::TRANSFER_ENCODING);
    let outgoing = request_headers(r.headers(), app.local_port, public_prefix);
    let mut builder = CLIENT.request(method, &url).headers(outgoing);
    if has_body {
        builder = builder.body(reqwest::Body::wrap_stream(r.into_body().into_data_stream()));
    }
    let upstream = match builder.send().await {
        Ok(v) => v,
        Err(_) => {
            return text(
                StatusCode::BAD_GATEWAY,
                "无法连接本地服务，请确认该端口已启动",
            )
        }
    };
    let status =
        StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    // Headers are cloned before the body stream takes ownership of the response.
    let headers = upstream.headers().clone();
    let mut out = Response::new(Body::from_stream(upstream.bytes_stream()));
    *out.status_mut() = status;
    response_headers(&headers, out.headers_mut(), public_prefix);
    out
}

fn text(status: StatusCode, message: &'static str) -> Response {
    let mut r = (status, message).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    r.headers_mut()
        .insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
    r.headers_mut()
        .insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
    r
}

fn is_gateway_cookie(name: &str) -> bool {
    name.starts_with("suixiang_") || name.starts_with("share_")
}

/// Keep the app's own cookies, drop the gateway's, and never forward Basic authority.
fn filter_cookie(value: &str) -> Option<String> {
    let kept: Vec<&str> = value
        .split(';')
        .filter_map(|pair| {
            let pair = pair.trim();
            if pair.is_empty() {
                return None;
            }
            let name = pair.split('=').next().unwrap_or("");
            (!is_gateway_cookie(name)).then_some(pair)
        })
        .collect();
    (!kept.is_empty()).then(|| kept.join("; "))
}

fn request_headers(from: &HeaderMap, port: u16, public_prefix: &str) -> HeaderMap {
    let mut out = HeaderMap::new();
    for (name, value) in from.iter() {
        let key = name.as_str();
        if HOP_BY_HOP.contains(&key)
            || key == "host"
            || key == "authorization"
            || key == "content-length"
        {
            continue;
        }
        if key == "cookie" {
            if let Some(kept) = value.to_str().ok().and_then(filter_cookie) {
                if let Ok(v) = HeaderValue::from_str(&kept) {
                    out.append(header::COOKIE, v);
                }
            }
            continue;
        }
        if let Ok(name) = HeaderName::from_bytes(key.as_bytes()) {
            out.append(name, value.clone());
        }
    }
    // Most dev servers validate Host; the loopback authority is what they expect.
    if let Ok(v) = HeaderValue::from_str(&format!("127.0.0.1:{port}")) {
        out.insert(header::HOST, v);
    }
    if let Some(original) = from.get(header::HOST) {
        out.append("x-forwarded-host", original.clone());
    }
    if !out.contains_key("x-forwarded-proto") {
        out.insert("x-forwarded-proto", HeaderValue::from_static("http"));
    }
    if let Ok(v) = HeaderValue::from_str(public_prefix) {
        out.insert("x-forwarded-prefix", v);
    }
    out
}

fn response_headers(from: &HeaderMap, to: &mut HeaderMap, public_prefix: &str) {
    for (name, value) in from.iter() {
        let key = name.as_str();
        if HOP_BY_HOP.contains(&key) {
            continue;
        }
        let out = match key {
            "location" => value
                .to_str()
                .ok()
                .map(|v| rewrite_location(v, public_prefix))
                .and_then(|v| HeaderValue::from_str(&v).ok())
                .unwrap_or_else(|| value.clone()),
            "set-cookie" => value
                .to_str()
                .ok()
                .map(|v| rewrite_cookie(v, public_prefix))
                .and_then(|v| HeaderValue::from_str(&v).ok())
                .unwrap_or_else(|| value.clone()),
            _ => value.clone(),
        };
        if let Ok(name) = HeaderName::from_bytes(key.as_bytes()) {
            to.append(name, out);
        }
    }
}

/// Only same-origin absolute paths are prefixed; protocol-relative and external
/// targets must stay untouched or the result escapes the public prefix.
pub(crate) fn rewrite_location(value: &str, public_prefix: &str) -> String {
    if !value.starts_with('/') || value.starts_with("//") || value.starts_with(public_prefix) {
        return value.into();
    }
    if value == "/" {
        return format!("{public_prefix}/");
    }
    format!("{public_prefix}{value}")
}

/// The app believes it owns `/`; without this rewrite its cookie would be sent to
/// every other app and to the gateway management routes.
pub(crate) fn rewrite_cookie(value: &str, public_prefix: &str) -> String {
    let mut parts = value.split(';');
    let head = parts.next().unwrap_or("").trim();
    let mut out = String::from(head);
    let mut saw_path = false;
    for attr in parts {
        let trimmed = attr.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed
            .get(..5)
            .is_some_and(|p| p.eq_ignore_ascii_case("path="))
        {
            saw_path = true;
            let path = trimmed[5..].trim();
            let path = if path.starts_with('/') { path } else { "/" };
            out.push_str("; Path=");
            out.push_str(public_prefix);
            if path != "/" {
                out.push_str(path);
            } else {
                out.push('/');
            }
            continue;
        }
        out.push_str("; ");
        out.push_str(trimmed);
    }
    if !saw_path {
        out.push_str("; Path=");
        out.push_str(public_prefix);
        out.push('/');
    }
    out
}

#[cfg(test)]
#[path = "app_proxy_tests.rs"]
mod tests;
