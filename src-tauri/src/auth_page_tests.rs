use super::*;
use axum::body::to_bytes;

async fn body(response: Response) -> String {
    String::from_utf8(
        to_bytes(response.into_body(), 30000)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}

#[tokio::test]
async fn modes_native_form_and_secret_free_closed_state() {
    let admin = body(render(
        Mode::Admin,
        "/docs/",
        "csrf",
        "",
        "alice",
        StatusCode::OK,
    ))
    .await;
    assert!(admin.contains("登录共享空间"));
    assert!(admin.contains("name=\"username\""));
    assert!(admin.contains("autocomplete=\"username\""));
    assert!(admin.contains("value=\"alice\""));
    let share = body(render(
        Mode::Share,
        "/_share/bearer/",
        "csrf",
        "",
        "ignored-secret",
        StatusCode::OK,
    ))
    .await;
    assert!(share.contains("这份分享需要密码"));
    assert!(share.contains("访问分享"));
    assert!(!share.contains("id=\"username\""));
    assert!(!share.contains("name=\"username\""));
    assert!(!share.contains("ignored-secret"));
    assert!(share.contains("仅可访问本链接授权内容"));
    for html in [&admin, &share] {
        assert!(html.contains("method=\"post\""));
        assert!(html.contains("name=\"operation\" value=\"suixiang-login\""));
        assert!(html.contains("name=\"challenge\" value=\"csrf\""));
        assert!(html.contains("type=\"submit\""));
        assert!(html.contains("autocomplete=\"current-password\""));
        assert!(!html.contains("name=\"password\" value="));
        assert!(!html.contains("onsubmit="));
        assert!(html.contains("HTTP 不加密"));
        assert!(html.contains("推荐使用 HTTPS"));
    }
    let closed = body(render(
        Mode::Unavailable,
        "bearer",
        "secret",
        "分享不存在或已失效",
        "alice",
        StatusCode::NOT_FOUND,
    ))
    .await;
    assert!(!closed.contains("<form"));
    assert!(!closed.contains("bearer"));
    assert!(!closed.contains("secret"));
    assert!(!closed.contains("alice"));
    assert!(closed.contains("role=\"alert\""));
}

#[tokio::test]
async fn dynamic_fields_escape_and_csp_nonce_matches_embedded_assets() {
    let payload = "\"><script>alert('x') &</script>";
    let response = render(
        Mode::Admin,
        payload,
        payload,
        payload,
        payload,
        StatusCode::UNAUTHORIZED,
    );
    assert_eq!(response.status(), 401);
    let csp = response.headers()[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .unwrap()
        .to_owned();
    for directive in [
        "default-src 'none'",
        "frame-ancestors 'none'",
        "base-uri 'none'",
        "form-action 'self'",
    ] {
        assert!(csp.contains(directive));
    }
    assert!(!csp.contains("unsafe-inline"));
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(response.headers()[header::REFERRER_POLICY], "same-origin");
    assert_eq!(
        response.headers()[header::X_CONTENT_TYPE_OPTIONS],
        "nosniff"
    );
    let nonce = csp
        .split("'nonce-")
        .nth(1)
        .unwrap()
        .split('\'')
        .next()
        .unwrap();
    let html = body(response).await;
    assert!(html.contains(&format!("<script nonce=\"{nonce}\">")));
    assert!(html.contains(&format!("<style nonce=\"{nonce}\">")));
    assert!(!html.contains(payload));
    assert!(html.contains("&quot;&gt;&lt;script&gt;"));
    assert!(!html.contains("src=\"http"));
    assert!(!html.contains("href=\"http"));
    assert!(!CSS.contains("@import"));
    assert!(!CSS.contains("url("));
    assert!(CSS.contains("prefers-color-scheme: dark"));
    assert!(CSS.contains("prefers-reduced-motion"));
    assert!(JS.contains("pageshow"));
    assert!(JS.contains("aria-pressed"));
    assert!(!JS.contains("preventDefault"));
    assert!(!JS.contains(".disabled = true"));
}

#[tokio::test]
async fn closed_errors_preserve_status_retry_and_never_reflect_original_body() {
    use axum::response::IntoResponse;
    for status in [
        StatusCode::BAD_REQUEST,
        StatusCode::FORBIDDEN,
        StatusCode::NOT_FOUND,
        StatusCode::REQUEST_TIMEOUT,
        StatusCode::PAYLOAD_TOO_LARGE,
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        StatusCode::TOO_MANY_REQUESTS,
        StatusCode::SERVICE_UNAVAILABLE,
    ] {
        let mut original = (status, "private-name /Users/private token password").into_response();
        original
            .headers_mut()
            .insert(header::RETRY_AFTER, "12".parse().unwrap());
        let response = present_error(original, true);
        assert_eq!(response.status(), status);
        assert_eq!(response.headers()[header::RETRY_AFTER], "12");
        assert_eq!(response.headers()[header::REFERRER_POLICY], "no-referrer");
        let html = body(response).await;
        assert!(!html.contains("private-name"));
        assert!(!html.contains("/Users/private"));
        assert!(!html.contains("<form"));
        assert!(!html.contains("name=\"password\""));
        assert!(html.contains("role=\"alert\""));
        if status == StatusCode::NOT_FOUND {
            assert!(html.contains("分享不存在或已失效"));
        }
    }
    let original = render(
        Mode::Share,
        "/fixture/",
        "csrf",
        "密码不正确",
        "",
        StatusCode::UNAUTHORIZED,
    );
    let html = body(present_error(original, true)).await;
    assert!(html.contains("密码不正确"));
    assert!(html.contains("name=\"challenge\" value=\"csrf\""));
    let html = body(present_error(
        (StatusCode::SERVICE_UNAVAILABLE, "").into_response(),
        false,
    ))
    .await;
    assert!(html.contains("随享桌面端设置管理员用户名和密码"));
    assert!(!html.contains("<form"));
}

#[test]
fn native_form_policy_covers_both_modes_and_all_retry_statuses() {
    for status in [
        StatusCode::OK,
        StatusCode::BAD_REQUEST,
        StatusCode::UNAUTHORIZED,
        StatusCode::FORBIDDEN,
        StatusCode::TOO_MANY_REQUESTS,
        StatusCode::SERVICE_UNAVAILABLE,
    ] {
        for mode in [Mode::Admin, Mode::Share] {
            let response = present_error(render(mode, "/fixture/", "csrf", "", "", status), true);
            assert_eq!(response.status(), status);
            assert_eq!(response.headers()[header::REFERRER_POLICY], "same-origin");
        }
    }
    let response = unavailable(StatusCode::NOT_FOUND, "分享不存在或已失效");
    assert_eq!(response.headers()[header::REFERRER_POLICY], "no-referrer");
}
