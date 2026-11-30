//! Per-listener session context. Cookie namespaces avoid accidental cross-port
//! overwrites; they are NOT origin isolation against trusted hosted HTML scripts.
use crate::{
    access::AccessStore,
    access_auth::{self, AuthFailure, AuthScope},
    config::Config,
    web_sessions::{AuthorizedSession, ReturnPaths, WebSessions},
};
use axum::{
    body::{to_bytes, Body},
    extract::{ConnectInfo, Request},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use std::{sync::Arc, time::Duration};
use tokio::sync::Semaphore;

pub struct WebAuth {
    pub(crate) management:
        std::sync::Mutex<std::collections::HashMap<String, crate::web_management::Pending>>,
    access: Arc<AccessStore>,
    sessions: WebSessions,
    namespace: String,
    body_readers: Semaphore,
    body_deadline: Duration,
}
#[derive(Clone)]
struct RetryUsername(String);
pub enum Grant {
    Password(access_auth::Authorized),
    Session(AuthorizedSession),
}
impl Grant {
    pub fn revision(&self) -> u64 {
        match self {
            Self::Password(g) => g.revision,
            Self::Session(g) => g.revision,
        }
    }
    pub fn is_current(&self, access: &AccessStore, now: u64) -> bool {
        match self {
            Self::Password(g) => g.is_current(access, now),
            Self::Session(g) => g.is_current(access, now),
        }
    }
}
impl WebAuth {
    #[cfg(test)]
    pub(crate) fn test_management_session(&self) -> String {
        let revision = self.access.snapshot().admin.unwrap().revision;
        let cookie = self
            .sessions
            .issue_session(
                AuthScope::Admin,
                revision,
                None,
                &self.access,
                access_auth::now(),
            )
            .unwrap();
        format!(
            "{}={}",
            self.names(&AuthScope::Admin).unwrap().0,
            cookie.value
        )
    }
    #[cfg(test)]
    pub(crate) fn test_body_budget(&mut self, slots: usize, deadline: Duration) {
        self.body_readers = Semaphore::new(slots);
        self.body_deadline = deadline;
    }
    #[cfg(test)]
    pub(crate) fn test_readers(&self) -> usize {
        self.body_readers.available_permits()
    }
    #[cfg(test)]
    pub(crate) fn test_share_session(&self, token: &str, revision: u64) -> String {
        let scope = AuthScope::Share(token.into());
        let cookie = self
            .sessions
            .issue_session(
                scope.clone(),
                revision,
                None,
                &self.access,
                access_auth::now(),
            )
            .unwrap();
        format!("{}={}", self.names(&scope).unwrap().0, cookie.value)
    }
    pub(crate) fn management_session(
        &self,
        headers: &HeaderMap,
    ) -> Result<(AuthorizedSession, String), StatusCode> {
        let (name, login_csrf) = self
            .names(&AuthScope::Admin)
            .map_err(|_| StatusCode::UNAUTHORIZED)?;
        unique_cookie(headers, &login_csrf).map_err(|_| StatusCode::BAD_REQUEST)?;
        let cookie = unique_cookie(headers, &name)
            .map_err(|_| StatusCode::BAD_REQUEST)?
            .ok_or(StatusCode::UNAUTHORIZED)?;
        if headers.contains_key(header::AUTHORIZATION) {
            return Err(StatusCode::UNAUTHORIZED);
        }
        let grant = self
            .sessions
            .validate_session(&cookie, &AuthScope::Admin, &self.access, access_auth::now())
            .ok_or(StatusCode::UNAUTHORIZED)?;
        Ok((grant, cookie))
    }
    pub(crate) fn management_cookie(&self) -> String {
        format!("suixiang_management_{}", self.namespace)
    }
    pub(crate) async fn read_body(&self, r: &mut Request) -> Result<axum::body::Bytes, Response> {
        let _permit = self
            .body_readers
            .try_acquire()
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE.into_response())?;
        let body = std::mem::replace(r.body_mut(), Body::empty());
        match tokio::time::timeout(self.body_deadline, to_bytes(body, 16 * 1024)).await {
            Err(_) => Err((StatusCode::REQUEST_TIMEOUT, "请求读取超时").into_response()),
            Ok(Err(_)) => Err(StatusCode::PAYLOAD_TOO_LARGE.into_response()),
            Ok(Ok(bytes)) => Ok(bytes),
        }
    }
    pub fn new(access: Arc<AccessStore>) -> Self {
        Self {
            management: Default::default(),
            access,
            sessions: WebSessions::new(),
            namespace: uuid::Uuid::new_v4().simple().to_string(),
            body_readers: Semaphore::new(16),
            body_deadline: Duration::from_secs(10),
        }
    }
    fn names(&self, scope: &AuthScope) -> Result<(String, String), AuthFailure> {
        let suffix = match scope {
            AuthScope::Admin => "admin".into(),
            AuthScope::Share(token) => {
                let s = self
                    .access
                    .snapshot()
                    .shares
                    .into_iter()
                    .find(|s| &s.view.token == token)
                    .ok_or(AuthFailure::NotFound)?;
                if !s
                    .view
                    .id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return Err(AuthFailure::NotFound);
                }
                format!("share_{}", s.view.id)
            }
        };
        Ok((
            format!("suixiang_{}_{}", self.namespace, suffix),
            format!("suixiang_csrf_{}_{}", self.namespace, suffix),
        ))
    }
    pub async fn authorize(
        &self,
        config: &Config,
        r: &mut Request,
        scope: AuthScope,
        clock: &(impl Fn() -> u64 + Sync),
    ) -> Result<Grant, Response> {
        let page_request = !r.headers().contains_key(header::AUTHORIZATION)
            && (navigation(r) || r.method() == "POST");
        self.authorize_inner(config, r, scope.clone(), clock)
            .await
            .map_err(|response| {
                if page_request {
                    crate::auth_page::present_error(response, matches!(scope, AuthScope::Share(_)))
                } else {
                    response
                }
            })
    }
    async fn authorize_inner(
        &self,
        config: &Config,
        r: &mut Request,
        scope: AuthScope,
        clock: &(impl Fn() -> u64 + Sync),
    ) -> Result<Grant, Response> {
        let Some(peer) = r
            .extensions()
            .get::<ConnectInfo<std::net::SocketAddr>>()
            .map(|p| p.0.ip())
        else {
            return Err(AuthFailure::Unauthorized.response(&scope));
        };
        let (session_name, csrf_name) = self.names(&scope).map_err(|e| e.response(&scope))?;
        // Ambiguous cookies are malformed even when a POST would not use the session.
        if unique_cookie(r.headers(), &session_name).is_err()
            || unique_cookie(r.headers(), &csrf_name).is_err()
        {
            return Err(StatusCode::BAD_REQUEST.into_response());
        }
        if r.method() == "POST" {
            return Err(self
                .submit(config, r, &scope, &session_name, &csrf_name, peer, clock)
                .await);
        }
        if r.method() != "GET" && r.method() != "HEAD" {
            return Err(StatusCode::METHOD_NOT_ALLOWED.into_response());
        }
        // Reject ambiguity rather than choosing a session from duplicate cookies.
        let cookie = unique_cookie(r.headers(), &session_name)
            .map_err(|_| StatusCode::BAD_REQUEST.into_response())?;
        if !r.headers().contains_key(header::AUTHORIZATION) {
            if let Some(grant) = cookie.and_then(|c| {
                self.sessions
                    .validate_session(&c, &scope, &self.access, clock())
            }) {
                return Ok(Grant::Session(grant));
            }
        }
        match access_auth::authorize(
            &self.access,
            scope.clone(),
            r.headers()
                .get(header::AUTHORIZATION)
                .map(|v| v.to_str().unwrap_or("")),
            peer,
            clock(),
        )
        .await
        {
            Ok(g) => Ok(Grant::Password(g)),
            Err(AuthFailure::Unauthorized)
                if navigation(r) && !r.headers().contains_key(header::AUTHORIZATION) =>
            {
                Err(self.form(config, r, &scope, &csrf_name, "", StatusCode::OK, clock()))
            }
            Err(e) => Err(e.response(&scope)),
        }
    }
    fn form(
        &self,
        config: &Config,
        r: &Request,
        scope: &AuthScope,
        csrf_name: &str,
        error: &str,
        status: StatusCode,
        now: u64,
    ) -> Response {
        let target = r.uri().path_and_query().map(|v| v.as_str()).unwrap_or("/");
        let challenge = ReturnPaths::from_config(config).and_then(|paths| {
            self.sessions
                .issue_challenge(scope.clone(), target, &paths, now)
        });
        let Ok(challenge) = challenge else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let mut response = page(
            scope,
            r.uri().path(),
            &challenge.token,
            error,
            r.extensions()
                .get::<RetryUsername>()
                .map(|v| v.0.as_str())
                .unwrap_or(""),
        );
        *response.status_mut() = status;
        response.headers_mut().insert(
            header::SET_COOKIE,
            format!(
                "{csrf_name}={}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}",
                challenge.cookie,
                challenge.expires_at.saturating_sub(now)
            )
            .parse()
            .unwrap(),
        );
        response
    }
    async fn submit(
        &self,
        config: &Config,
        r: &mut Request,
        scope: &AuthScope,
        session_name: &str,
        csrf_name: &str,
        peer: std::net::IpAddr,
        clock: &(impl Fn() -> u64 + Sync),
    ) -> Response {
        if !same_site(r.headers()) {
            return StatusCode::FORBIDDEN.into_response();
        }
        // No body polling without the target scope's CSRF cookie. Duplicate
        // cookies have already failed closed at authorize's header-only gate.
        let csrf_cookie = match unique_cookie(r.headers(), csrf_name) {
            Ok(Some(c)) if !c.is_empty() => c,
            _ => return StatusCode::FORBIDDEN.into_response(),
        };
        if r.headers().get_all(header::CONTENT_TYPE).iter().count() != 1
            || !r
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|s| {
                    s.split(';')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .eq_ignore_ascii_case("application/x-www-form-urlencoded")
                })
        {
            return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
        }
        let body = match self.read_body(r).await {
            Ok(body) => body,
            Err(response) => return response,
        };
        /* shared bounded reader */
        let Some(fields) = parse_form(&body) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        if fields.get("operation").map(String::as_str) != Some("suixiang-login") {
            return StatusCode::METHOD_NOT_ALLOWED.into_response();
        }
        let target = fields.get("challenge").and_then(|token| {
            self.sessions
                .consume_challenge(token, &csrf_cookie, scope, clock())
                .ok()
        });
        let Some(target) = target else {
            return self.form(
                config,
                r,
                scope,
                csrf_name,
                "登录请求已失效，请重试",
                StatusCode::FORBIDDEN,
                clock(),
            );
        };
        if target.split('?').next() != Some(r.uri().path()) {
            return StatusCode::FORBIDDEN.into_response();
        }
        // Never decode a next/return query. Only the original server-stored target is used.
        if !ReturnPaths::from_config(config).is_ok_and(|p| p.validate(scope, &target)) {
            return StatusCode::BAD_REQUEST.into_response();
        }
        // Every retry after consumption must bind to the server-stored original
        // target, not the query-less form action or any client-supplied next.
        let Ok(uri) = target.parse() else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        *r.uri_mut() = uri;
        let username = match scope {
            AuthScope::Admin => fields.get("username").cloned().unwrap_or_default(),
            AuthScope::Share(_) => crate::credentials::SHARE_USERNAME.into(),
        };
        let password = fields.get("password").cloned().unwrap_or_default();
        if crate::credentials::basic_header_len(&username, &password)
            > crate::credentials::MAX_BASIC_HEADER_BYTES
            || username.contains(':')
            || username
                .chars()
                .chain(password.chars())
                .any(char::is_control)
        {
            return self.form(
                config,
                r,
                scope,
                csrf_name,
                "认证内容格式无效",
                StatusCode::BAD_REQUEST,
                clock(),
            );
        }
        let result = access_auth::authorize_password(
            &self.access,
            scope.clone(),
            Some((username, password)),
            peer,
            clock(),
        )
        .await;
        let grant = match result {
            Ok(g) => g,
            Err(
                e @ (AuthFailure::Unauthorized | AuthFailure::Busy | AuthFailure::Throttled(_)),
            ) => {
                if let Some(user) = fields.get("username") {
                    r.extensions_mut().insert(RetryUsername(user.clone()));
                }
                let failure = e.response(scope);
                let mut response = self.form(
                    config,
                    r,
                    scope,
                    csrf_name,
                    match e {
                        AuthFailure::Unauthorized if matches!(scope, AuthScope::Share(_)) => {
                            "密码不正确，请重试"
                        }
                        AuthFailure::Unauthorized => "用户名或密码不正确，请重试",
                        AuthFailure::Busy => "认证繁忙，请稍后重试",
                        AuthFailure::Throttled(_) => "认证尝试过于频繁，请等待后重试",
                        _ => unreachable!(),
                    },
                    failure.status(),
                    clock(),
                );
                if let Some(v) = failure.headers().get(header::RETRY_AFTER) {
                    response
                        .headers_mut()
                        .insert(header::RETRY_AFTER, v.clone());
                }
                return response;
            }
            Err(e) => return e.response(scope),
        };
        if !grant.is_current(&self.access, clock()) {
            return AuthFailure::NotFound.response(scope);
        }
        let Ok(mut cookie) =
            self.sessions
                .issue_session(scope.clone(), grant.revision, None, &self.access, clock())
        else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        cookie.name = session_name.into();
        let mut response = (StatusCode::SEE_OTHER, [(header::LOCATION, target)]).into_response();
        response
            .headers_mut()
            .append(header::SET_COOKIE, cookie.header(clock()).parse().unwrap());
        response.headers_mut().append(
            header::SET_COOKIE,
            format!("{csrf_name}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0")
                .parse()
                .unwrap(),
        );
        response
    }
}
pub(crate) fn navigation(r: &Request) -> bool {
    r.method() == "GET"
        && r.headers()
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|a| {
                a.split(',')
                    .any(|v| v.split(';').next().unwrap_or("").trim() == "text/html")
            })
        && !r.headers().contains_key(header::RANGE)
        && r.headers()
            .get("sec-fetch-dest")
            .is_none_or(|v| v == "document" || v == "iframe" || v == "empty")
}
pub(crate) fn unique_cookie(headers: &HeaderMap, name: &str) -> Result<Option<String>, ()> {
    let mut found = None;
    for h in headers.get_all(header::COOKIE) {
        for item in h.to_str().map_err(|_| ())?.split(';') {
            if let Some((key, value)) = item.trim().split_once('=') {
                if key == name {
                    if found.is_some() {
                        return Err(());
                    }
                    found = Some(value.to_owned());
                }
            }
        }
    }
    Ok(found)
}
pub(crate) fn same_site(headers: &HeaderMap) -> bool {
    if headers.get_all("sec-fetch-site").iter().count() > 1
        || headers.get_all(header::ORIGIN).iter().count() > 1
        || headers.get_all(header::HOST).iter().count() > 1
    {
        return false;
    }
    if headers
        .get("sec-fetch-site")
        .is_some_and(|v| v != "same-origin" && v != "none")
    {
        return false;
    }
    if let Some(origin) = headers.get(header::ORIGIN) {
        let Ok(origin) = origin.to_str() else {
            return false;
        };
        let Ok(url) = reqwest::Url::parse(origin) else {
            return false;
        };
        if !matches!(url.scheme(), "http" | "https")
            || url.path() != "/"
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return false;
        }
        let Some(host) = headers.get(header::HOST).and_then(|v| v.to_str().ok()) else {
            return false;
        };
        // Host is compared only, never used in redirects or form actions. Ignore all proxy headers.
        let Ok(expected) = reqwest::Url::parse(&format!("{}://{host}/", url.scheme())) else {
            return false;
        };
        if url.origin() != expected.origin() {
            return false;
        }
    }
    true
}
fn parse_form(bytes: &[u8]) -> Option<std::collections::HashMap<String, String>> {
    let s = std::str::from_utf8(bytes).ok()?;
    let mut result = std::collections::HashMap::new();
    for pair in s.split('&') {
        let (key, value) = pair.split_once('=')?;
        fn decode(s: &str) -> Option<String> {
            let bytes = s.as_bytes();
            for (i, b) in bytes.iter().enumerate() {
                if *b == b'%'
                    && (i + 2 >= bytes.len()
                        || !bytes[i + 1..=i + 2].iter().all(u8::is_ascii_hexdigit))
                {
                    return None;
                }
            }
            percent_encoding::percent_decode_str(&s.replace('+', " "))
                .decode_utf8()
                .ok()
                .map(|v| v.into_owned())
        }
        if result.insert(decode(key)?, decode(value)?).is_some() {
            return None;
        }
    }
    Some(result)
}
/// Stable presentation seam: no secrets or resource names rendered.
fn page(scope: &AuthScope, action: &str, challenge: &str, error: &str, user: &str) -> Response {
    let mode = if matches!(scope, AuthScope::Admin) {
        crate::auth_page::Mode::Admin
    } else {
        crate::auth_page::Mode::Share
    };
    crate::auth_page::render(mode, action, challenge, error, user, StatusCode::OK)
}
#[cfg(test)]
#[path = "web_auth_tests.rs"]
mod tests;
