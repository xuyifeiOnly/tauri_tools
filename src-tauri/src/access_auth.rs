//! HTTP authentication. No sleeping request queues; rejected retries receive Retry-After.
use crate::access::AccessStore;
use argon2::{password_hash::PasswordHash, Argon2, PasswordVerifier};
use axum::{
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};
use std::{
    collections::HashMap,
    net::IpAddr,
    sync::{Arc, LazyLock, Mutex},
};
use tokio::sync::Semaphore;

pub(crate) static WORKERS: LazyLock<Arc<Semaphore>> = LazyLock::new(|| Arc::new(Semaphore::new(2)));
const MAX_SLOTS: usize = 1024;
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum AuthScope {
    Admin,
    Share(String),
}
// Intentionally no Debug: share scope contains a bearer token.
pub struct Authorized {
    scope: AuthScope,
    pub revision: u64,
}
impl Authorized {
    pub fn is_current(&self, access: &AccessStore, now: u64) -> bool {
        match &self.scope {
            AuthScope::Admin => access.admin_revision_is_current(self.revision),
            AuthScope::Share(token) => access.share_revision_is_current(token, self.revision, now),
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum AuthFailure {
    Unconfigured,
    Unauthorized,
    NotFound,
    Busy,
    Throttled(u64),
}
impl AuthFailure {
    pub fn response(&self, _scope: &AuthScope) -> Response {
        let (status, text) = match self {
            Self::Unconfigured => (
                StatusCode::SERVICE_UNAVAILABLE,
                "尚未配置访问认证，请在随享桌面端设置管理员用户名和密码",
            ),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "需要访问用户名和密码"),
            Self::NotFound => (StatusCode::NOT_FOUND, "资源不存在"),
            Self::Busy => (StatusCode::SERVICE_UNAVAILABLE, "认证繁忙，请稍后重试"),
            Self::Throttled(_) => (StatusCode::TOO_MANY_REQUESTS, "认证尝试过于频繁"),
        };
        let mut r = (status, text).into_response();
        r.headers_mut()
            .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
        r.headers_mut()
            .insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
        r.headers_mut()
            .insert(header::REFERRER_POLICY, "no-referrer".parse().unwrap());
        if let Self::Throttled(seconds) = self {
            r.headers_mut()
                .insert(header::RETRY_AFTER, seconds.to_string().parse().unwrap());
        } else if matches!(self, Self::Busy) {
            r.headers_mut()
                .insert(header::RETRY_AFTER, "1".parse().unwrap());
        }
        r
    }
}
#[derive(Default)]
struct Slot {
    failures: u32,
    until: u64,
    touched: u64,
}
impl Slot {
    fn fail(&mut self, now: u64) {
        self.failures = self.failures.saturating_add(1);
        self.until = now.saturating_add((1u64 << self.failures.min(6).saturating_sub(1)).min(30));
        self.touched = now;
    }
}
#[derive(Default)]
pub(crate) struct AuthLimiter {
    // Keys use internal share IDs, never client-supplied unknown tokens or usernames.
    slots: Mutex<HashMap<(String, IpAddr), Slot>>,
    overflow: Mutex<Slot>,
    #[cfg(test)]
    pub hook: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}
impl AuthLimiter {
    fn check(&self, key: &(String, IpAddr), now: u64) -> Result<(), AuthFailure> {
        let mut slots = self.slots.lock().unwrap();
        slots.retain(|_, s| now < s.touched.saturating_add(300));
        let until = slots.get(key).map(|s| s.until).unwrap_or_else(|| {
            if slots.len() == MAX_SLOTS {
                self.overflow.lock().unwrap().until
            } else {
                0
            }
        });
        if now < until {
            Err(AuthFailure::Throttled(until - now))
        } else {
            Ok(())
        }
    }
    fn fail(&self, key: (String, IpAddr), now: u64) {
        let mut slots = self.slots.lock().unwrap();
        if slots.contains_key(&key) || slots.len() < MAX_SLOTS {
            slots.entry(key).or_default().fail(now);
        } else {
            self.overflow.lock().unwrap().fail(now);
        }
    }
    fn success(&self, key: &(String, IpAddr)) {
        self.slots.lock().unwrap().remove(key);
    }
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub async fn authorize(
    access: &AccessStore,
    scope: AuthScope,
    authorization: Option<&str>,
    peer: IpAddr,
    now: u64,
) -> Result<Authorized, AuthFailure> {
    authorize_password(
        access,
        scope,
        authorization.map(|v| crate::credentials::parse_basic(v).unwrap_or_default()),
        peer,
        now,
    )
    .await
}

/// Form credentials share the bounded worker and limiter, not a forged HTTP header.
pub async fn authorize_password(
    access: &AccessStore,
    scope: AuthScope,
    credentials: Option<(String, String)>,
    peer: IpAddr,
    now: u64,
) -> Result<Authorized, AuthFailure> {
    let started = std::time::Instant::now();
    let snapshot = access.snapshot();
    let (username, hash, revision, key) = match &scope {
        AuthScope::Admin => {
            let a = snapshot.admin.ok_or(AuthFailure::Unconfigured)?;
            (
                a.username,
                Some(a.password_hash),
                a.revision,
                "admin".into(),
            )
        }
        AuthScope::Share(token) => {
            let s = snapshot
                .shares
                .into_iter()
                .find(|s| {
                    &s.view.token == token
                        && !s.view.revoked
                        && s.view.expires_at.is_none_or(|t| now < t)
                })
                .ok_or(AuthFailure::NotFound)?;
            (
                crate::credentials::SHARE_USERNAME.into(),
                s.password_hash,
                s.revision,
                s.view.id,
            )
        }
    };
    let grant = Authorized { scope, revision };
    let Some(hash) = hash else {
        return if grant.is_current(access, now) {
            Ok(grant)
        } else {
            Err(AuthFailure::NotFound)
        };
    };
    let key = (key, peer);
    access.auth.check(&key, now)?;
    let Some((user, password)) = credentials else {
        return Err(AuthFailure::Unauthorized);
    };
    let permit = WORKERS
        .clone()
        .try_acquire_owned()
        .map_err(|_| AuthFailure::Busy)?;
    let limiter = access.auth.clone();
    let failure_key = key.clone();
    #[cfg(test)]
    let hook = access.auth.hook.lock().unwrap().clone();
    let valid = tokio::task::spawn_blocking(move || {
        // Kept by the worker even if the requesting future is cancelled. Never queue
        // unbounded blocking work or release a permit while Argon2 still runs.
        let _permit = permit;
        #[cfg(test)]
        if let Some(hook) = hook {
            hook();
        }
        let valid = PasswordHash::new(&hash).is_ok_and(|h| {
            Argon2::default()
                .verify_password(password.as_bytes(), &h)
                .is_ok()
        }) && user == username;
        // Cancellation of the HTTP future must not bypass failed-attempt accounting.
        if !valid {
            limiter.fail(failure_key, now.saturating_add(started.elapsed().as_secs()));
        }
        valid
    })
    .await
    .map_err(|_| AuthFailure::Busy)?;
    if !grant.is_current(access, now.saturating_add(started.elapsed().as_secs())) {
        return Err(match grant.scope {
            AuthScope::Admin => AuthFailure::Unauthorized,
            _ => AuthFailure::NotFound,
        });
    }
    if valid {
        access.auth.success(&key);
        Ok(grant)
    } else {
        Err(AuthFailure::Unauthorized)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limiter_cap_overflow_and_exponential_backoff() {
        let limiter = AuthLimiter::default();
        let key = ("admin".into(), "127.0.0.1".parse().unwrap());
        let mut t = 0;
        for delay in [1, 2, 4, 8, 16, 30, 30] {
            limiter.fail(key.clone(), t);
            assert_eq!(limiter.check(&key, t), Err(AuthFailure::Throttled(delay)));
            t += delay;
            assert!(limiter.check(&key, t).is_ok());
        }
        for i in 0..1024 {
            limiter.fail(("admin".into(), IpAddr::V4(std::net::Ipv4Addr::from(i))), t);
        }
        assert_eq!(limiter.slots.lock().unwrap().len(), 1024);
        let unknown = ("admin".into(), "192.168.0.1".parse().unwrap());
        assert_eq!(limiter.check(&unknown, t), Err(AuthFailure::Throttled(1)));
        assert!(limiter.check(&unknown, t + 400).is_ok());
        assert!(limiter.slots.lock().unwrap().is_empty());
    }
}
