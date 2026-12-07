use super::*;

#[tokio::test]
async fn authenticated_public_peer_cannot_list_challenge_or_any_write() {
    let d = tempfile::tempdir().unwrap();
    let store = AccessStore::load(d.path().join("access.json")).unwrap();
    store
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    let auth = crate::web_auth::WebAuth::new(store.clone());
    let session = auth.test_management_session();
    let c = crate::config::Config::default();
    let service = crate::share_management::ShareManagement::new(c.clone(), store.clone());
    for operation in ["list", "create", "update", "revoke", "delete"] {
        for method in ["GET", "POST"] {
            let mut r = Request::builder()
                .method(method)
                .uri("/?__suixiang=management-v1")
                .header("cookie", &session)
                .header("x-forwarded-for", "127.0.0.1")
                .header("forwarded", "for=127.0.0.1")
                .header(
                    "x-suixiang-command",
                    format!(r#"{{"operation":"{operation}","id":"test"}}"#),
                )
                .body(Body::empty())
                .unwrap();
            r.extensions_mut().insert(ConnectInfo(
                "8.8.8.8:3456".parse::<std::net::SocketAddr>().unwrap(),
            ));
            assert_eq!(
                crate::web_management::dispatch(&c, &store, &auth, &service, &mut r)
                    .await
                    .status(),
                403
            );
        }
    }
    assert!(store.snapshot().shares.is_empty());
}

#[tokio::test]
async fn production_aliases_legacy_mapping_and_ordinary_query_keep_files() {
    use std::future::IntoFuture;
    for base_path in ["/my_mac", "/_share"] {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("index.html"), "<h1>trusted</h1>").unwrap();
        std::fs::write(d.path().join("%2e#?.txt"), "original").unwrap();
        let access = AccessStore::load(d.path().join("access.json")).unwrap();
        access
            .set_admin("admin".into(), "password123".into())
            .await
            .unwrap();
        let mut c = crate::config::Config::default();
        c.base_path = base_path.into();
        for route in ["docs", "_share"] {
            c.mappings.push(crate::config::Mapping {
                id: route.into(),
                name: route.into(),
                local_path: d.path().to_string_lossy().into(),
                route: route.into(),
                enabled: true,
                allow_lan: true,
                username: String::new(),
                password_hash: String::new(),
            });
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (stop, stopped) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(
            axum::serve(
                listener,
                crate::files::router(c.clone(), "test".into(), access)
                    .into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .into_future(),
        );
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .unwrap();
        let session = login(&client, &base).await;
        for prefix in ["", base_path] {
            let url = format!("{base}{prefix}/?{}", crate::web_management::QUERY);
            // Exact query alone is not enough: a normal clicked link remains ordinary HTML.
            let ordinary = client
                .get(&url)
                .header("cookie", &session)
                .send()
                .await
                .unwrap();
            assert_eq!(ordinary.status(), 200);
            assert!(ordinary.headers()["content-type"]
                .to_str()
                .unwrap()
                .contains("text/html"));
            let listing = ordinary.text().await.unwrap();
            assert!(listing.contains("id=\"suixiang-management\""));
            assert!(listing.contains(&format!("href=\"{base_path}/#suixiang-shares\"")));
            assert!(listing.contains("data-mapping=\"docs\""));
            let api = client
                .get(&url)
                .header("cookie", &session)
                .header("x-suixiang-management", "1")
                .send()
                .await
                .unwrap();
            assert_eq!(api.status(), 200);
            assert!(api.text().await.unwrap().contains("\"shares\""));
            for route in ["docs", "_share"] {
                // When the configured base itself is /_share, that raw prefix
                // already wins in the existing dispatcher; use its prefixed alias.
                if base_path == "/_share" && prefix.is_empty() && route == "_share" {
                    continue;
                }
                let url = format!(
                    "{base}{prefix}/{route}/%252e%23%3F.txt?__suixiang=management-v1&raw=1"
                );
                let response = client
                    .get(&url)
                    .header("cookie", &session)
                    .header("range", "bytes=0-3")
                    .header("x-suixiang-management", "1")
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.status(), 206, "{url}");
                assert_eq!(response.text().await.unwrap(), "orig");
                let response = client
                    .head(&url)
                    .header("cookie", &session)
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.status(), 200);
                assert!(response.bytes().await.unwrap().is_empty());
                let response = client
                    .get(format!("{base}{prefix}/{route}/"))
                    .header("cookie", &session)
                    .send()
                    .await
                    .unwrap();
                assert_eq!(response.text().await.unwrap(), "<h1>trusted</h1>");
            }
        }
        stop.send(()).unwrap();
        server.await.unwrap().unwrap();
    }
}
