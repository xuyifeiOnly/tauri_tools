//! Presentation only: no credentials, resource names, or authorization decisions.
use axum::{
    http::{header, StatusCode},
    response::Response,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use rand_core::{OsRng, RngCore};

const CSS: &str = include_str!("auth_page.css");
const JS: &str = include_str!("auth_page.js");
pub(crate) enum Mode {
    Admin,
    Share,
    Unavailable,
}

/// `action` is the server-validated resource path, not a client redirect.
/// Only a CSRF challenge is rendered; the API deliberately cannot accept a password.
pub(crate) fn render(
    mode: Mode,
    action: &str,
    challenge: &str,
    error: &str,
    user: &str,
    status: StatusCode,
) -> Response {
    let mut random = [0; 32];
    OsRng.fill_bytes(&mut random);
    let nonce = STANDARD.encode(random);
    let (title, description, submit) = match mode {
        Mode::Admin => (
            "登录共享空间",
            "使用管理员账号，访问这台电脑的共享内容。",
            "登录",
        ),
        Mode::Share => ("这份分享需要密码", "请输入分享者提供的密码。", "访问分享"),
        Mode::Unavailable => ("暂时无法访问", "", ""),
    };
    let escape = crate::files::escape;
    let error = if error.is_empty() {
        String::new()
    } else {
        format!(
            "<p id=\"auth-error\" class=\"error\" role=\"alert\">{}</p>",
            escape(error)
        )
    };
    let form = if matches!(mode, Mode::Unavailable) {
        error
    } else {
        let described = if error.is_empty() {
            ""
        } else {
            " aria-describedby=\"auth-error\""
        };
        let username = if matches!(mode, Mode::Admin) {
            format!("<div class=\"field\"><label for=\"username\">用户名</label><input id=\"username\" name=\"username\" autocomplete=\"username\" autocapitalize=\"none\" spellcheck=\"false\" value=\"{}\" required{described}></div>", escape(user))
        } else {
            String::new()
        };
        format!(
            r#"<form method="post" action="{}">
<input type="hidden" name="operation" value="suixiang-login"><input type="hidden" name="challenge" value="{}">
{username}<div class="field"><label for="password">密码</label><div class="password-field"><input id="password" type="password" name="password" autocomplete="current-password" required{described}><button id="toggle-password" type="button" aria-controls="password" aria-label="显示密码" aria-pressed="false" hidden>显示</button></div></div>
{error}<button class="submit" type="submit">{submit}</button><p id="submit-status" class="submit-status" role="status" aria-live="polite"></p></form>"#,
            escape(action),
            escape(challenge)
        )
    };
    let scope_note = if matches!(mode, Mode::Share) {
        "仅可访问本链接授权内容。"
    } else {
        "随享 · 私人共享空间"
    };
    let html = format!(
        r#"<!doctype html><html lang="zh-CN"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="color-scheme" content="light dark"><title>{title} · 随享</title><style nonce="{nonce}">{CSS}</style></head><body><main><section class="card" aria-labelledby="page-title"><div class="brand"><svg aria-hidden="true" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M4 10a3 3 0 0 1 3-3h7l3 4h8a3 3 0 0 1 3 3v10a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3Z" stroke="currentColor" stroke-width="2"/><path d="M15 19h10m-4-4 4 4-4 4" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg><span>随享</span></div><h1 id="page-title">{title}</h1><p class="description">{description}</p>{form}<p class="scope-note">{scope_note}</p></section><aside class="transport" aria-label="连接安全提示">HTTP 不加密，推荐使用 HTTPS。<br>请确认地址可信，再输入密码。</aside></main><script nonce="{nonce}">{JS}</script></body></html>"#
    );
    let mut response = crate::files::html(html, false);
    *response.status_mut() = status;
    response.headers_mut().insert(header::CONTENT_SECURITY_POLICY, format!("default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; base-uri 'none'; frame-ancestors 'none'; form-action 'self'").parse().unwrap());
    // Fetch §3.2 sets Origin to null for non-CORS non-GET/HEAD requests under
    // no-referrer (including native form navigation). same-origin preserves
    // the real Origin here without leaking Referer to another origin.
    let referrer_policy = if matches!(mode, Mode::Unavailable) {
        "no-referrer"
    } else {
        "same-origin"
    };
    response
        .headers_mut()
        .insert(header::REFERRER_POLICY, referrer_policy.parse().unwrap());
    response
}

/// Closed errors never render a password field or issue another challenge.
pub(crate) fn unavailable(status: StatusCode, message: &str) -> Response {
    render(Mode::Unavailable, "", "", message, "", status)
}

/// Presentation only; retain status and retry/cookie headers from the auth layer.
pub(crate) fn present_error(response: Response, share: bool) -> Response {
    let status = response.status();
    if !status.is_client_error() && !status.is_server_error() {
        return response;
    }
    if response
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v == "text/html; charset=utf-8")
    {
        return response;
    }
    let message = match status {
        StatusCode::NOT_FOUND if share => "分享不存在或已失效",
        StatusCode::NOT_FOUND => "资源不存在或已失效",
        StatusCode::FORBIDDEN => "登录请求已失效或来源不受信任，请重新打开原链接。",
        StatusCode::TOO_MANY_REQUESTS => "认证尝试过于频繁，请稍后重新打开原链接。",
        StatusCode::SERVICE_UNAVAILABLE if !share => {
            "访问暂不可用。若尚未配置认证，请在随享桌面端设置管理员用户名和密码；否则请稍后重试。"
        }
        StatusCode::SERVICE_UNAVAILABLE => "请求繁忙，请稍后重新打开原链接。",
        StatusCode::REQUEST_TIMEOUT => "请求读取超时，请重新打开原链接。",
        StatusCode::PAYLOAD_TOO_LARGE => "提交内容过大，请重新打开原链接。",
        StatusCode::UNSUPPORTED_MEDIA_TYPE => "提交格式不支持，请使用原链接中的登录表单。",
        _ => "无法完成本次请求，请重新打开原链接。",
    };
    let mut page = unavailable(status, message);
    for key in [header::RETRY_AFTER, header::SET_COOKIE] {
        for value in response.headers().get_all(&key) {
            page.headers_mut().append(key.clone(), value.clone());
        }
    }
    page
}

#[cfg(test)]
#[path = "auth_page_tests.rs"]
mod tests;
