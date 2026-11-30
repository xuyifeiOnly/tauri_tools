use crate::{access::*, config::*, files};
use axum::{
    body::{to_bytes, Body},
    extract::{ConnectInfo, Request, State},
    http::header,
    response::Response,
};
use std::sync::Arc;

struct Fixture {
    _dir: tempfile::TempDir,
    config: Config,
    access: Arc<AccessStore>,
}
impl Fixture {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("scope")).unwrap();
        std::fs::create_dir(dir.path().join("scope/sub")).unwrap();
        for (name, data) in [
            ("scope/中文 #.txt", "abcdef"),
            ("sibling.txt", "secret"),
            ("scope/index.html", "<script>bad()</script>"),
            (
                "scope/doc.md",
                "![local](中文%20%23.txt) ![remote](https://example.com/image.png)",
            ),
        ] {
            std::fs::write(dir.path().join(name), data).unwrap();
        }
        let access = AccessStore::load(dir.path().join("access.json")).unwrap();
        let mut config = Config::default();
        config.mappings.push(Mapping {
            id: "docs".into(),
            name: "private".into(),
            route: "docs".into(),
            local_path: dir.path().to_string_lossy().into(),
            enabled: true,
            allow_lan: false,
            username: "".into(),
            password_hash: "".into(),
        });
        Self {
            _dir: dir,
            config,
            access,
        }
    }
    async fn share(
        &self,
        relative: &str,
        kind: TargetKind,
        password: Option<&str>,
        expires_at: Option<u64>,
    ) -> ShareView {
        self.access
            .create(
                NewShare {
                    name: "分享".into(),
                    mapping_id: "docs".into(),
                    relative: relative.into(),
                    password: password.map(Into::into),
                    expires_at,
                },
                TargetBinding {
                    mapping_id: "docs".into(),
                    root_path: self.config.mappings[0].local_path.clone(),
                    relative: relative.into(),
                    kind,
                },
                1,
            )
            .await
            .unwrap()
    }
    async fn request(
        &self,
        path: &str,
        method: &str,
        auth: Option<&str>,
        range: Option<&str>,
        lan: bool,
    ) -> Response {
        let mut builder = Request::builder()
            .uri(path)
            .method(method)
            .header("X-Forwarded-For", "127.0.0.1");
        if let Some(auth) = auth {
            builder = builder.header(header::AUTHORIZATION, auth);
        }
        if let Some(range) = range {
            builder = builder.header(header::RANGE, range);
        }
        let mut r = builder.body(Body::empty()).unwrap();
        r.extensions_mut().insert(ConnectInfo(
            if lan {
                "192.168.1.2:1234"
            } else {
                "127.0.0.1:1234"
            }
            .parse::<std::net::SocketAddr>()
            .unwrap(),
        ));
        let r = files::deliver(
            State(Arc::new((
                self.config.clone(),
                "fixture".into(),
                self.access.clone(),
            ))),
            r,
        )
        .await;
        assert_eq!(r.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(r.headers()[header::REFERRER_POLICY], "no-referrer");
        r
    }
}
async fn text(r: Response) -> String {
    String::from_utf8(to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap()
}
fn url(s: &ShareView, tail: &str) -> String {
    format!("/_share/{}/{tail}", s.token)
}

#[tokio::test]
async fn percent_names_decode_once_and_malformed_escapes_are_denied() {
    let f = Fixture::new().await;
    std::fs::rename(
        f._dir.path().join("scope/index.html"),
        f._dir.path().join("scope/home.html"),
    )
    .unwrap();
    let directory = f.share("scope", TargetKind::Directory, None, None).await;
    for name in ["100%.txt", "%20", "%2e%2e"] {
        std::fs::write(f._dir.path().join("scope").join(name), name).unwrap();
        let encoded = crate::listing::encoded(name);
        assert_eq!(
            text(
                f.request(&url(&directory, &encoded), "GET", None, None, false)
                    .await
            )
            .await,
            name
        );
        let page = text(
            f.request(&url(&directory, ""), "GET", None, None, false)
                .await,
        )
        .await;
        assert!(page.contains(&format!("href=\"./{encoded}\"")));
    }
    let single = f
        .share("scope/100%.txt", TargetKind::File, None, None)
        .await;
    let r = f.request(&url(&single, ""), "GET", None, None, false).await;
    assert_eq!(r.status(), 307);
    let location = r.headers()[header::LOCATION].to_str().unwrap();
    assert_eq!(
        text(f.request(location, "GET", None, None, false).await).await,
        "100%.txt"
    );
    for tail in [
        "bad%",
        "bad%2",
        "bad%GG",
        "%2e%2e/sibling.txt",
        "%252e%252e/sibling.txt",
        "%252e%252e%252fsibling.txt",
    ] {
        assert_eq!(
            f.request(&url(&directory, tail), "GET", None, None, false)
                .await
                .status(),
            404
        );
    }
    std::fs::write(
        f._dir.path().join("scope/percent.md"),
        "![percent](100%25.txt)",
    )
    .unwrap();
    let page = text(
        f.request(&url(&directory, "percent.md"), "GET", None, None, false)
            .await,
    )
    .await;
    assert!(page.contains("src=\"100%25.txt\""));
    assert_eq!(
        text(
            f.request(&url(&directory, "100%25.txt"), "GET", None, None, false)
                .await
        )
        .await,
        "100%.txt"
    );
}

#[tokio::test]
async fn share_named_base_prefix_preserves_both_aliases_root_and_health() {
    let mut f = Fixture::new().await;
    f.config.base_path = "/_share".into();
    f.access
        .set_admin("admin".into(), "admin-password".into())
        .await
        .unwrap();
    let s = f
        .share("scope", TargetKind::Directory, Some("share-password"), None)
        .await;
    for prefix in ["", "/_share"] {
        let path = format!("{prefix}{}", url(&s, ""));
        assert_eq!(
            f.request(&path, "GET", None, None, false).await.status(),
            401
        );
        assert_eq!(
            f.request(
                &path,
                "GET",
                Some(&basic("share", "share-password")),
                None,
                false
            )
            .await
            .status(),
            200
        );
    }
    for root in ["/_share", "/_share/"] {
        assert_eq!(
            f.request(root, "GET", None, None, false).await.status(),
            401
        );
        assert_eq!(
            f.request(
                root,
                "GET",
                Some(&basic("admin", "admin-password")),
                None,
                false
            )
            .await
            .status(),
            200
        );
    }
    assert_eq!(
        text(f.request("/_share/_health", "GET", None, None, false).await).await,
        "fixture"
    );
    assert_eq!(
        f.request("/_share/_health", "GET", None, None, true)
            .await
            .status(),
        404
    );
    f.config.mappings[0].route = "_share".into();
    assert_eq!(
        text(
            f.request(
                "/_share/_share/sibling.txt",
                "GET",
                Some(&basic("admin", "admin-password")),
                None,
                false
            )
            .await
        )
        .await,
        "secret"
    );
}

#[tokio::test]
async fn single_file_has_no_siblings() {
    let f = Fixture::new().await;
    let s = f
        .share("scope/中文 #.txt", TargetKind::File, None, None)
        .await;
    let r = f.request(&url(&s, ""), "GET", None, None, false).await;
    assert_eq!(r.status(), 307);
    let location = r.headers()[header::LOCATION].to_str().unwrap();
    assert_eq!(location, url(&s, &crate::listing::encoded("中文 #.txt")));
    let alias = format!("/my_mac{}?download=1", url(&s, ""));
    let alias_response = f.request(&alias, "HEAD", None, None, false).await;
    assert_eq!(alias_response.status(), 307);
    assert_eq!(
        alias_response.headers()[header::LOCATION],
        format!("/my_mac{location}?download=1")
    );
    assert_eq!(text(alias_response).await, "");
    assert_eq!(
        text(f.request(location, "GET", None, None, false).await).await,
        "abcdef"
    );
    for tail in [
        "sibling.txt",
        "../sibling.txt",
        "%2e%2e/sibling.txt",
        "%252e%252e/sibling.txt",
        "%5csecret",
        "中文%20%23.txt/other",
    ] {
        assert_eq!(
            f.request(&url(&s, tail), "GET", None, None, false)
                .await
                .status(),
            404
        );
    }
}

#[tokio::test]
async fn directory_parent_stops_at_share_root() {
    let f = Fixture::new().await;
    std::fs::rename(
        f._dir.path().join("scope/index.html"),
        f._dir.path().join("scope/home.html"),
    )
    .unwrap();
    let s = f.share("scope", TargetKind::Directory, None, None).await;
    for prefix in ["", "/my_mac"] {
        let root = format!("{prefix}{}", url(&s, ""));
        let page = text(f.request(&root, "GET", None, None, false).await).await;
        assert!(page.contains("home.html"));
        assert!(!page.contains("返回上级"));
        assert!(!page.contains(&f.config.mappings[0].local_path));
        let page = text(
            f.request(&format!("{root}sub/"), "GET", None, None, false)
                .await,
        )
        .await;
        assert!(page.contains(&format!("href=\"{root}\"")));
        assert!(!page.contains("href=\"/docs/"));
    }
}

fn basic(user: &str, password: &str) -> String {
    use base64::Engine;
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"))
    )
}

#[tokio::test]
async fn admin_and_share_passwords_are_separate() {
    let f = Fixture::new().await;
    f.access
        .set_admin("admin".into(), "admin-password".into())
        .await
        .unwrap();
    let s = f
        .share("scope", TargetKind::Directory, Some("share-password"), None)
        .await;
    let path = url(&s, "");
    let r = f.request(&path, "GET", None, None, false).await;
    assert_eq!(r.status(), 401);
    assert!(!r.headers().contains_key(header::WWW_AUTHENTICATE));
    assert_eq!(
        f.request(
            &path,
            "GET",
            Some(&basic("share", "share-password")),
            None,
            false
        )
        .await
        .status(),
        200
    );
    assert_eq!(
        f.request(
            &path,
            "GET",
            Some(&basic("admin", "admin-password")),
            None,
            false
        )
        .await
        .status(),
        401
    );
    assert_eq!(
        f.request(
            "/docs/sibling.txt",
            "GET",
            Some(&basic("share", "share-password")),
            None,
            false
        )
        .await
        .status(),
        401
    );
}

#[tokio::test]
async fn live_revoke_password_and_expiry() {
    let f = Fixture::new().await;
    let s = f.share("scope", TargetKind::Directory, None, None).await;
    let path = url(&s, "");
    assert_eq!(
        f.request(&path, "GET", None, None, false).await.status(),
        200
    );
    f.access
        .update(
            &s.id,
            UpdateShare {
                name: "new".into(),
                expires_at: None,
                password_change: PasswordChange::Set("new-password".into()),
            },
            2,
        )
        .await
        .unwrap();
    assert_eq!(
        f.request(&path, "GET", None, None, false).await.status(),
        401
    );
    let auth = basic("share", "new-password");
    assert_eq!(
        f.request(&path, "GET", Some(&auth), None, false)
            .await
            .status(),
        200
    );
    f.access
        .update(
            &s.id,
            UpdateShare {
                name: "new".into(),
                expires_at: Some(3),
                password_change: PasswordChange::Keep,
            },
            2,
        )
        .await
        .unwrap();
    assert_eq!(
        f.request(&path, "GET", Some(&auth), None, false)
            .await
            .status(),
        404
    );
    f.access
        .update(
            &s.id,
            UpdateShare {
                name: "new".into(),
                expires_at: None,
                password_change: PasswordChange::Clear,
            },
            2,
        )
        .await
        .unwrap();
    assert_eq!(
        f.request(&path, "GET", None, None, false).await.status(),
        200
    );
    f.access.revoke(&s.id).await.unwrap();
    assert_eq!(
        f.request(&path, "GET", None, None, false).await.status(),
        404
    );
    f.access.delete(&s.id).await.unwrap();
    assert_eq!(
        f.request(&path, "HEAD", None, None, false).await.status(),
        404
    );
}

#[tokio::test]
async fn mapping_changed_disabled_or_deleted_denies_and_lan_not_promoted() {
    let mut f = Fixture::new().await;
    let s = f.share("scope", TargetKind::Directory, None, None).await;
    let path = url(&s, "");
    assert_eq!(
        f.request(&path, "GET", None, None, true).await.status(),
        404
    );
    f.config.mappings[0].allow_lan = true;
    assert_eq!(
        f.request(&path, "GET", None, None, true).await.status(),
        200
    );
    let original = f.config.mappings[0].clone();
    std::fs::rename(
        f._dir.path().join("scope"),
        f._dir.path().join("saved-scope"),
    )
    .unwrap();
    std::fs::write(f._dir.path().join("scope"), "wrong kind").unwrap();
    assert_eq!(
        f.request(&path, "GET", None, None, false).await.status(),
        404
    );
    std::fs::remove_file(f._dir.path().join("scope")).unwrap();
    assert_eq!(
        f.request(&path, "GET", None, None, false).await.status(),
        404
    );
    std::fs::rename(
        f._dir.path().join("saved-scope"),
        f._dir.path().join("scope"),
    )
    .unwrap();
    f.config.mappings[0].enabled = false;
    assert_eq!(
        f.request(&path, "GET", None, None, false).await.status(),
        404
    );
    f.config.mappings[0] = original.clone();
    f.config.mappings[0].local_path += "/scope";
    assert_eq!(
        f.request(&path, "GET", None, None, false).await.status(),
        404
    );
    f.config.mappings[0] = original;
    f.config.mappings[0].id = "other".into();
    assert_eq!(
        f.request(&path, "GET", None, None, false).await.status(),
        404
    );
    f.config.mappings.clear();
    assert_eq!(
        f.request(&path, "GET", None, None, false).await.status(),
        404
    );
}

#[tokio::test]
async fn trusted_html_is_inline_other_active_content_is_attachment() {
    let f = Fixture::new().await;
    let s = f.share("scope", TargetKind::Directory, None, None).await;
    for extension in ["html", "htm", "svg", "xml", "xhtml", "js", "mjs", "unknown"] {
        let name = format!("active.{extension}");
        std::fs::write(f._dir.path().join("scope").join(&name), "active").unwrap();
        let r = f.request(&url(&s, &name), "GET", None, None, false).await;
        assert_eq!(r.status(), 200);
        if extension == "html" || extension == "htm" {
            assert!(!r.headers().contains_key(header::CONTENT_DISPOSITION));
            assert!(!r.headers().contains_key(header::CONTENT_SECURITY_POLICY));
            assert_eq!(text(r).await, "active");
            continue;
        }
        assert!(r.headers()[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .starts_with("attachment"));
        assert!(r.headers()[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .contains("sandbox"));
        assert_eq!(r.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    }
}

#[tokio::test]
async fn encodings_methods_previews_range_and_resource_isolation() {
    let f = Fixture::new().await;
    let s = f.share("scope", TargetKind::Directory, None, None).await;
    let path = url(&s, "%E4%B8%AD%E6%96%87%20%23.txt");
    let r = f
        .request(&path, "GET", None, Some("bytes=1-3"), false)
        .await;
    assert_eq!(r.status(), 206);
    assert_eq!(text(r).await, "bcd");
    let r = f
        .request(&path, "HEAD", None, Some("bytes=1-3"), false)
        .await;
    assert_eq!(r.status(), 206);
    assert_eq!(text(r).await, "");
    assert_eq!(
        f.request(&path, "POST", None, None, false).await.status(),
        403 // Missing target CSRF cookie is rejected before type/body processing.
    );
    for tail in [
        "../sibling.txt",
        "%2e%2e/sibling.txt",
        "%252e%252e/sibling.txt",
        "%2fetc/passwd",
        "%5cetc",
        "sub//file",
        "missing",
    ] {
        assert_eq!(
            f.request(&url(&s, tail), "GET", None, None, false)
                .await
                .status(),
            404
        );
    }
    for path in [
        "/_share/",
        "/_share",
        "/_share/bad/",
        &format!("/_share/{}x/", s.token),
    ] {
        assert_eq!(
            f.request(path, "GET", None, None, false).await.status(),
            404
        );
    }
    let mut altered = s.token.clone();
    altered.replace_range(..1, if altered.starts_with('A') { "B" } else { "A" });
    let denied = f
        .request(&format!("/_share/{altered}/"), "GET", None, None, false)
        .await;
    assert_eq!(denied.status(), 404);
    assert_eq!(text(denied).await, "分享不存在或已失效");
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            f._dir.path().join("sibling.txt"),
            f._dir.path().join("scope/link"),
        )
        .unwrap();
        assert_eq!(
            f.request(&url(&s, "link"), "GET", None, None, false)
                .await
                .status(),
            404
        );
    }
    let r = f
        .request(&url(&s, "doc.md"), "GET", None, None, false)
        .await;
    let page = text(r).await;
    assert!(page.contains("https://example.com/image.png"));
    assert!(page.contains("%20%23.txt"));
    let single = f.share("scope/doc.md", TargetKind::File, None, None).await;
    assert_eq!(
        f.request(&url(&single, "中文%20%23.txt"), "GET", None, None, false)
            .await
            .status(),
        404
    );
    let r = f
        .request(
            &url(&s, "doc.md?raw=1"),
            "GET",
            None,
            Some("bytes=0-2"),
            false,
        )
        .await;
    assert_eq!(r.status(), 206);
    assert!(r.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("text/plain"));
    let r = f
        .request(&url(&s, "doc.md?download=1"), "HEAD", None, None, false)
        .await;
    assert_eq!(r.status(), 200);
    assert!(r.headers().contains_key(header::CONTENT_DISPOSITION));
    let image = image::RgbaImage::new(2, 2);
    image
        .save_with_format(
            f._dir.path().join("scope/pic.tiff"),
            image::ImageFormat::Tiff,
        )
        .unwrap();
    let r = f
        .request(&url(&s, "pic.tiff"), "GET", None, None, false)
        .await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()[header::CONTENT_TYPE], "image/png");
    for mode in ["raw", "download"] {
        let r = f
            .request(
                &url(&s, &format!("pic.tiff?{mode}=1")),
                "GET",
                None,
                Some("bytes=0-3"),
                false,
            )
            .await;
        assert_eq!(r.status(), 206);
        assert_eq!(to_bytes(r.into_body(), 100).await.unwrap().len(), 4);
    }
}

#[tokio::test]
async fn expiry_at_boundary_and_before_response_uses_fresh_clock() {
    use std::sync::atomic::{AtomicU64, Ordering};
    let f = Fixture::new().await;
    let s = f
        .share("scope/中文 #.txt", TargetKind::File, None, Some(100))
        .await;
    for (start, expected) in [(99, 307), (100, 404), (101, 404)] {
        let mut r = Request::builder()
            .uri(url(&s, ""))
            .body(Body::empty())
            .unwrap();
        r.extensions_mut().insert(ConnectInfo(
            "127.0.0.1:1234".parse::<std::net::SocketAddr>().unwrap(),
        ));
        assert_eq!(
            crate::share_routes::deliver_with_clock(&f.config, &f.access, r, "", false, || start)
                .await
                .status(),
            expected
        );
    }
    let calls = AtomicU64::new(0);
    let mut r = Request::builder()
        .uri(url(&s, ""))
        .body(Body::empty())
        .unwrap();
    r.extensions_mut().insert(ConnectInfo(
        "127.0.0.1:1234".parse::<std::net::SocketAddr>().unwrap(),
    ));
    assert_eq!(
        crate::share_routes::deliver_with_clock(&f.config, &f.access, r, "", false, || {
            if calls.fetch_add(1, Ordering::SeqCst) < 2 {
                99
            } else {
                100
            }
        })
        .await
        .status(),
        404
    );
}

#[tokio::test]
async fn legacy_reserved_mapping_keeps_address_but_blocks_share_creation() {
    let mut f = Fixture::new().await;
    f.config.mappings[0].route = "_share".into();
    assert!(f.config.validate().is_ok());
    assert!(crate::config::ensure_share_route_available(&f.config).is_err());
    assert!(f.config.validate_edit(&Config::default()).is_err());
    assert!(f.config.validate_edit(&f.config).is_ok());
    let mut edited = f.config.clone();
    edited.mappings[0].name = "changed".into();
    assert!(edited.validate_edit(&f.config).is_err());
    f.access
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    assert_eq!(
        text(
            f.request(
                "/_share/sibling.txt",
                "GET",
                Some(&basic("admin", "password123")),
                None,
                false
            )
            .await
        )
        .await,
        "secret"
    );
}

#[tokio::test]
async fn changes_during_password_validation_never_release_old_response() {
    for change in ["revoke", "password", "expiry"] {
        let f = Fixture::new().await;
        let s = f
            .share("scope", TargetKind::Directory, Some("share-password"), None)
            .await;
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let entered = std::sync::Mutex::new(Some(entered_tx));
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let release = std::sync::Mutex::new(release_rx);
        *f.access.auth.hook.lock().unwrap() = Some(Arc::new(move || {
            entered.lock().unwrap().take().unwrap().send(()).unwrap();
            release.lock().unwrap().recv().unwrap();
        }));
        let access = f.access.clone();
        let id = s.id.clone();
        let mutation = async move {
            entered_rx.await.unwrap();
            match change {
                "revoke" => access.revoke(&id).await.unwrap(),
                _ => {
                    access
                        .update(
                            &id,
                            UpdateShare {
                                name: "new".into(),
                                expires_at: if change == "expiry" { Some(3) } else { None },
                                password_change: if change == "password" {
                                    PasswordChange::Set("changed-password".into())
                                } else {
                                    PasswordChange::Keep
                                },
                            },
                            2,
                        )
                        .await
                        .unwrap();
                }
            }
            release_tx.send(()).unwrap();
        };
        let path = url(&s, "");
        let auth = basic("share", "share-password");
        let (response, ()) =
            tokio::join!(f.request(&path, "GET", Some(&auth), None, false), mutation);
        assert_eq!(response.status(), 404);
        assert_eq!(text(response).await, "资源不存在");
    }
}
