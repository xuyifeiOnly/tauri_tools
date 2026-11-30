use crate::{access_auth::AuthScope, web_sessions::*};

fn mapping() -> crate::config::Mapping {
    crate::config::Mapping {
        id: "docs".into(),
        name: "docs".into(),
        local_path: String::new(),
        route: "docs".into(),
        enabled: true,
        allow_lan: false,
        username: String::new(),
        password_hash: String::new(),
    }
}

#[test]
fn literal_encoded_names_and_safe_query_roundtrip_challenge() {
    let store = WebSessions::new();
    let paths = ReturnPaths::new("/my_mac").unwrap();
    let token = "a".repeat(43);
    for scope in [AuthScope::Admin, AuthScope::Share(token.clone())] {
        let root = match &scope {
            AuthScope::Admin => "/docs/".into(),
            _ => format!("/_share/{token}/"),
        };
        for tail in [
            "100%25.txt",
            "report%252e.txt",
            "%252e%252e/",
            "ordinary%2520.txt",
            "a%23b.txt",
            "a%3fb.txt",
            "index.html?next=https%3A%2F%2Fexample.test&literal=%252f",
        ] {
            let target = format!("{root}{tail}");
            let c = store
                .issue_challenge(scope.clone(), &target, &paths, 100)
                .unwrap();
            assert_eq!(
                store
                    .consume_challenge(&c.token, &c.cookie, &scope, 100)
                    .unwrap(),
                target
            );
        }
    }
}

#[test]
fn scope_matches_raw_dispatch_not_decoded_namespace_or_token() {
    let token = "a".repeat(43);
    let scope = AuthScope::Share(token.clone());
    for base in ["/my_mac", "/_share", "/_share/aaa"] {
        let paths = ReturnPaths::new(base).unwrap();
        for path in [
            format!("/%5fshare/{token}/"),
            format!("{base}/%5fshare/{token}/"),
            format!("/_share/%61{}/", "a".repeat(42)),
            format!("{base}/_share/%61{}/", "a".repeat(42)),
        ] {
            assert!(
                !paths.validate(&scope, &path),
                "encoded route must not grant share scope"
            );
        }
    }
    let paths = ReturnPaths::new("/my_mac").unwrap();
    for path in [
        format!("/%5fshare/{token}/"),
        format!("/my_mac/%5fshare/{token}/"),
    ] {
        assert!(paths.validate(&AuthScope::Admin, &path));
    }
    assert!(!paths.validate(
        &AuthScope::Admin,
        &format!("/_share/%61{}/", "a".repeat(42))
    ));
    for tail in [
        "../x", "%2e%2e/x", "%2Fetc", "%5cx", "a?x=%00", "a?x=%0a", "a?x=%GG", "a?x=%", "a?x=\r\n",
    ] {
        assert!(!paths.validate(&scope, &format!("/_share/{token}/{tail}")));
    }
    let paths = ReturnPaths::new(&format!("/_share/{token}")).unwrap();
    // Actual dispatcher reserves the base root, even though it looks like a token root.
    assert!(!paths.validate(&scope, &format!("/_share/{token}/")));
    for path in ["/_health".into(), format!("/_share/{token}/_health")] {
        assert!(!paths.validate(&scope, &path));
    }
    let mut config = crate::config::Config::default();
    config.mappings.push(crate::config::Mapping {
        route: "_share".into(),
        ..mapping()
    });
    let paths = ReturnPaths::from_config(&config).unwrap();
    assert!(!paths.validate(&scope, &format!("/_share/{token}/")));
    assert!(paths.validate(&AuthScope::Admin, &format!("/_share/{token}/")));
}

#[cfg(unix)]
#[tokio::test]
async fn legitimate_original_files_match_real_http_scope() {
    use crate::access::*;
    use axum::{
        body::{to_bytes, Body},
        extract::{ConnectInfo, State},
        http::Request,
    };
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let access = AccessStore::load(dir.path().join("access.json")).unwrap();
    let share = access
        .create(
            NewShare {
                name: "test".into(),
                mapping_id: "docs".into(),
                relative: "".into(),
                expires_at: None,
                password: None,
            },
            TargetBinding {
                mapping_id: "docs".into(),
                root_path: dir.path().to_str().unwrap().into(),
                relative: "".into(),
                kind: TargetKind::Directory,
            },
            100,
        )
        .await
        .unwrap();
    let mut config = crate::config::Config::default();
    config.mappings.push(crate::config::Mapping {
        local_path: dir.path().to_str().unwrap().into(),
        ..mapping()
    });
    let paths = ReturnPaths::from_config(&config).unwrap();
    let scope = AuthScope::Share(share.token.clone());
    std::fs::create_dir(dir.path().join("%2e%2e")).unwrap();
    for (name, encoded) in [
        ("100%.txt", "100%25.txt"),
        ("report%2e.txt", "report%252e.txt"),
        ("ordinary%20.txt", "ordinary%2520.txt"),
        ("a#b.txt", "a%23b.txt"),
        ("%2e%2e/file.txt", "%252e%252e/file.txt"),
    ] {
        std::fs::write(dir.path().join(name), "original contents").unwrap();
        let target = format!(
            "/_share/{}/{encoded}?next=https%3A%2F%2Fexample.test",
            share.token
        );
        assert!(paths.validate(&scope, &target));
        let mut request = Request::builder().uri(&target).body(Body::empty()).unwrap();
        request.extensions_mut().insert(ConnectInfo(
            "127.0.0.1:1234".parse::<std::net::SocketAddr>().unwrap(),
        ));
        let response = crate::files::deliver(
            State(Arc::new((config.clone(), "test".into(), access.clone()))),
            request,
        )
        .await;
        assert_eq!(response.status(), 200);
        assert_eq!(
            to_bytes(response.into_body(), 1024).await.unwrap(),
            "original contents"
        );
    }
    for (target, status) in [
        (format!("/%5fshare/{}/", share.token), 503),
        (
            format!("{}/%5fshare/{}/", config.base_path, share.token),
            503,
        ),
        (
            format!(
                "/_share/%{:02X}{}/",
                share.token.as_bytes()[0],
                &share.token[1..]
            ),
            404,
        ),
    ] {
        assert!(!paths.validate(&scope, &target));
        let mut request = Request::builder().uri(&target).body(Body::empty()).unwrap();
        request.extensions_mut().insert(ConnectInfo(
            "127.0.0.1:1234".parse::<std::net::SocketAddr>().unwrap(),
        ));
        let response = crate::files::deliver(
            State(Arc::new((config.clone(), "test".into(), access.clone()))),
            request,
        )
        .await;
        assert_eq!(response.status(), status);
    }
}
