//! Valid Windows filenames; runs on macOS too, and explicitly on the Windows CI.
use super::{login, mutate};
use crate::{
    access::AccessStore,
    config::{Config, Mapping},
};
use serde_json::json;
use std::future::IntoFuture;

#[tokio::test]
async fn windows_sharing_listing_file_range_and_browser_create_receive() {
    let d = tempfile::tempdir().unwrap();
    let shared = d.path().join("中文 目录");
    std::fs::create_dir(&shared).unwrap();
    let name = "read me%#.txt";
    std::fs::write(shared.join(name), "abcdef").unwrap();
    std::fs::write(shared.join("阅读.md"), "# Windows preview").unwrap();
    std::fs::write(shared.join(".secret"), "hidden").unwrap();
    let store = AccessStore::load(d.path().join("access.json")).unwrap();
    store
        .set_admin("admin".into(), "password123".into())
        .await
        .unwrap();
    let mut config = Config::default();
    config.mappings.push(Mapping {
        id: "docs".into(),
        name: "Windows docs".into(),
        route: "docs".into(),
        local_path: shared.to_string_lossy().into(),
        enabled: true,
        allow_lan: true,
        username: String::new(),
        password_hash: String::new(),
    });
    let entries = crate::browser::entries(&config, "docs", "").unwrap();
    assert_eq!(entries.len(), 2);
    assert!(serde_json::to_value(&entries)
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| entry["name"] == name));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let server = tokio::spawn(
        axum::serve(
            listener,
            crate::files::router(config, "windows-check".into(), store.clone())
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
    let listing = client
        .get(format!("{base}/docs/"))
        .header("cookie", &session)
        .send()
        .await
        .unwrap();
    assert_eq!(listing.status(), 200);
    let html = listing.text().await.unwrap();
    assert!(html.contains("read me%#.txt"));
    assert!(!html.contains(">.secret<"));
    let encoded =
        percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC).to_string();
    let file_url = format!("{base}/docs/{encoded}");
    assert_eq!(client.get(&file_url).send().await.unwrap().status(), 401);
    for method in [reqwest::Method::GET, reqwest::Method::HEAD] {
        let response = client
            .request(method.clone(), &file_url)
            .header("cookie", &session)
            .header("range", "bytes=1-3")
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 206);
        assert_eq!(response.headers()["content-range"], "bytes 1-3/6");
        assert_eq!(response.headers()["content-length"], "3");
        assert_eq!(
            response.text().await.unwrap(),
            if method == reqwest::Method::HEAD {
                ""
            } else {
                "bcd"
            }
        );
    }
    let md = client
        .get(format!(
            "{base}/docs/{}",
            percent_encoding::utf8_percent_encode("阅读.md", percent_encoding::NON_ALPHANUMERIC)
        ))
        .header("cookie", &session)
        .send()
        .await
        .unwrap();
    assert_eq!(md.status(), 200);
    assert!(md.text().await.unwrap().contains("Windows preview</h1>"));
    let endpoint = format!("{base}/?{}", crate::web_management::QUERY);
    // Exercise the browser protocol, including session-bound single-use challenge.
    let file_share = mutate(&client, &base, &endpoint, &session,
        json!({"operation":"create","mappingId":"docs","relative":name}),
        json!({"new":{"mappingId":"docs","relative":name,"name":"Windows file","password":null,"expiresAt":null}})).await;
    let file_share_url = file_share["result"]["shareUrl"].as_str().unwrap();
    let response = client
        .get(format!("{base}{file_share_url}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 307);
    let location = response.headers()["location"].to_str().unwrap();
    let response = client
        .get(format!("{base}{location}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.text().await.unwrap(), "abcdef");
    let directory_share = mutate(&client, &base, &endpoint, &session,
        json!({"operation":"create","mappingId":"docs","relative":""}),
        json!({"new":{"mappingId":"docs","relative":"","name":"Windows directory","password":"secret123","expiresAt":crate::access_auth::now()+3600}})).await;
    let directory_url = format!(
        "{base}{}",
        directory_share["result"]["shareUrl"].as_str().unwrap()
    );
    assert_eq!(
        client.get(&directory_url).send().await.unwrap().status(),
        401
    );
    let response = client
        .get(&directory_url)
        .basic_auth("share", Some("secret123"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert!(response.text().await.unwrap().contains("read me%#.txt"));
    let response = client
        .get(format!("{directory_url}{encoded}?download=1"))
        .basic_auth("share", Some("secret123"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    assert!(response.headers()["content-disposition"]
        .to_str()
        .unwrap()
        .starts_with("attachment"));
    assert_eq!(response.text().await.unwrap(), "abcdef");
    mutate(
        &client,
        &base,
        &endpoint,
        &session,
        json!({"operation":"revoke","id":directory_share["result"]["id"]}),
        serde_json::Value::Null,
    )
    .await;
    assert_eq!(
        client
            .get(&directory_url)
            .basic_auth("share", Some("secret123"))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    assert_eq!(store.snapshot().shares.len(), 2);
    assert_eq!(
        std::fs::read_to_string(shared.join(name)).unwrap(),
        "abcdef"
    );
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}
