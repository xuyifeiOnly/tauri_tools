//! In-memory primitives, connected through the per-listener WebAuth context.
//! Scope checks do NOT isolate arbitrary same-origin HTML scripts. Callers must
//! separately enforce request origin/metadata, LAN, mapping and response-time checks.
use crate::{access::AccessStore, access_auth::AuthScope};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand_core::{OsRng, RngCore};
use std::{collections::HashMap, fmt, sync::Mutex};

#[path = "web_return_paths.rs"]
mod return_paths;
pub use return_paths::ReturnPaths;

const MAX_ENTRIES: usize = 4096;
const SESSION_TTL: u64 = 8 * 60 * 60;
const CHALLENGE_TTL: u64 = 10 * 60;

#[derive(Debug, PartialEq, Eq)]
pub enum SessionError {
    Invalid,
    Full,
    Unavailable,
}

pub struct SessionCookie {
    pub name: String,
    pub value: String,
    pub expires_at: u64,
}
impl SessionCookie {
    /// HTTP compatible; do not infer Secure from untrusted forwarding headers.
    pub fn header(&self, now: u64) -> String {
        format!(
            "{}={}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}",
            self.name,
            self.value,
            self.expires_at.saturating_sub(now)
        )
    }
}
pub struct Challenge {
    pub token: String,
    pub cookie: String,
    pub expires_at: u64,
}
#[derive(Clone)]
pub struct AuthorizedSession {
    scope: AuthScope,
    pub revision: u64,
    issued_at: u64,
    expires_at: u64,
}
impl AuthorizedSession {
    pub(crate) fn permits_admin(&self, revision: Option<u64>, now: u64) -> bool {
        self.scope == AuthScope::Admin
            && revision == Some(self.revision)
            && now >= self.issued_at
            && now < self.expires_at
    }
    pub fn is_current(&self, access: &AccessStore, now: u64) -> bool {
        if now < self.issued_at || now >= self.expires_at {
            return false;
        }
        match &self.scope {
            AuthScope::Admin => access.admin_revision_is_current(self.revision),
            AuthScope::Share(token) => access.share_revision_is_current(token, self.revision, now),
        }
    }
}
struct Session {
    grant: AuthorizedSession,
    issued_at: u64,
    expires_at: u64,
}
struct Pending {
    scope: AuthScope,
    cookie: String,
    return_path: String,
    issued_at: u64,
    expires_at: u64,
}
#[derive(Default)]
struct State {
    sessions: HashMap<String, Session>,
    challenges: HashMap<String, Pending>,
}
impl State {
    fn clean(&mut self, now: u64) {
        self.sessions.retain(|_, s| now < s.expires_at);
        self.challenges.retain(|_, c| now < c.expires_at);
    }
}
#[derive(Default)]
pub struct WebSessions(Mutex<State>);

// No tokens, scopes, return paths, passwords or internal session fields in Debug.
macro_rules! redacted_debug {
    ($($ty:ty),*) => { $(impl fmt::Debug for $ty {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(concat!(stringify!($ty), " [REDACTED]"))
        }
    })* };
}
redacted_debug!(SessionCookie, Challenge, AuthorizedSession, WebSessions);

fn random() -> Result<String, SessionError> {
    let mut bytes = [0u8; 32];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| SessionError::Unavailable)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

impl WebSessions {
    pub fn new() -> Self {
        Self::default()
    }

    /// Caller has verified the password. Rechecks the exact live revision and
    /// caps expiry using policy too, so None cannot bypass the share's expiry.
    pub fn issue_session(
        &self,
        scope: AuthScope,
        revision: u64,
        expires_at: Option<u64>,
        access: &AccessStore,
        now: u64,
    ) -> Result<SessionCookie, SessionError> {
        let mut state = self.0.lock().map_err(|_| SessionError::Unavailable)?;
        state.clean(now);
        let snapshot = access.snapshot();
        let (name, policy_expiry) = match &scope {
            AuthScope::Admin => {
                if !snapshot.admin.is_some_and(|a| a.revision == revision) {
                    return Err(SessionError::Invalid);
                }
                ("suixiang_admin".into(), None)
            }
            AuthScope::Share(token) => {
                let s = snapshot
                    .shares
                    .into_iter()
                    .find(|s| {
                        s.view.token == *token
                            && s.revision == revision
                            && !s.view.revoked
                            && s.view.expires_at.is_none_or(|t| now < t)
                    })
                    .ok_or(SessionError::Invalid)?;
                // Stable non-bearer internal id, never the URL token. Validate even
                // though AccessStore currently generates a UUID for this field.
                if s.view.id.is_empty()
                    || !s
                        .view
                        .id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return Err(SessionError::Invalid);
                }
                (format!("suixiang_share_{}", s.view.id), s.view.expires_at)
            }
        };
        let expires_at = [
            Some(now.saturating_add(SESSION_TTL)),
            expires_at,
            policy_expiry,
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap();
        if expires_at <= now {
            return Err(SessionError::Invalid);
        }
        if state.sessions.len() >= MAX_ENTRIES {
            return Err(SessionError::Full);
        }
        let value = loop {
            let token = random()?;
            if !state.sessions.contains_key(&token) {
                break token;
            }
        };
        state.sessions.insert(
            value.clone(),
            Session {
                grant: AuthorizedSession {
                    scope,
                    revision,
                    issued_at: now,
                    expires_at,
                },
                issued_at: now,
                expires_at,
            },
        );
        Ok(SessionCookie {
            name,
            value,
            expires_at,
        })
    }

    /// Expects a parsed cookie VALUE, not a Cookie header. HTTP integration must
    /// reject ambiguous duplicate cookie names rather than choose an attacker value.
    pub fn validate_session(
        &self,
        cookie: &str,
        scope: &AuthScope,
        access: &AccessStore,
        now: u64,
    ) -> Option<AuthorizedSession> {
        let mut state = self.0.lock().ok()?;
        state.clean(now);
        let s = state.sessions.get(cookie)?;
        if s.grant.scope != *scope {
            return None;
        }
        if now < s.issued_at || !s.grant.is_current(access, now) {
            state.sessions.remove(cookie);
            return None;
        }
        Some(AuthorizedSession {
            scope: scope.clone(),
            revision: s.grant.revision,
            issued_at: s.issued_at,
            expires_at: s.expires_at,
        })
    }

    pub fn issue_challenge(
        &self,
        scope: AuthScope,
        return_path: &str,
        paths: &ReturnPaths,
        now: u64,
    ) -> Result<Challenge, SessionError> {
        if !paths.validate(&scope, return_path) {
            return Err(SessionError::Invalid);
        }
        let mut state = self.0.lock().map_err(|_| SessionError::Unavailable)?;
        state.clean(now);
        if state.challenges.len() >= MAX_ENTRIES {
            return Err(SessionError::Full);
        }
        let token = loop {
            let token = random()?;
            if !state.challenges.contains_key(&token) {
                break token;
            }
        };
        let cookie = random()?;
        let expires_at = now.saturating_add(CHALLENGE_TTL);
        state.challenges.insert(
            token.clone(),
            Pending {
                scope,
                cookie: cookie.clone(),
                return_path: return_path.into(),
                issued_at: now,
                expires_at,
            },
        );
        Ok(Challenge {
            token,
            cookie,
            expires_at,
        })
    }

    /// Wrong scope/cookie leaves the legitimate challenge intact. Once the exact
    /// binding matches, consume BEFORE password work, including failed attempts.
    pub fn consume_challenge(
        &self,
        token: &str,
        cookie: &str,
        scope: &AuthScope,
        now: u64,
    ) -> Result<String, SessionError> {
        let mut state = self.0.lock().map_err(|_| SessionError::Unavailable)?;
        state.clean(now);
        let c = state.challenges.get(token).ok_or(SessionError::Invalid)?;
        if c.scope != *scope || c.cookie != cookie || now < c.issued_at {
            return Err(SessionError::Invalid);
        }
        Ok(state.challenges.remove(token).unwrap().return_path)
    }
}
