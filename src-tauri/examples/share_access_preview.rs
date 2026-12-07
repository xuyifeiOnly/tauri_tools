//! Isolated HTTP acceptance fixture. Production router, no HTTP test backdoor.
//! stdin: `revoke`, `expire` (expires the short share in 2 seconds),
//! `change-password` (protected share only), `stop`.
#![allow(dead_code)]
#[path = "../src/access.rs"]
mod access;
#[path = "../src/access_auth.rs"]
mod access_auth;
#[cfg(test)]
#[path = "../src/access_auth_tests.rs"]
mod access_auth_tests;
#[path = "../src/app_proxy.rs"]
mod app_proxy;
#[path = "../src/auth_page.rs"]
mod auth_page;
#[path = "../src/config.rs"]
mod config;
#[path = "../src/credentials.rs"]
mod credentials;
#[path = "../src/file_response.rs"]
mod file_response;
#[path = "../src/files.rs"]
mod files;
#[path = "../src/geo.rs"]
mod geo;
#[path = "../src/image_preview.rs"]
mod image_preview;
#[path = "../src/listing.rs"]
mod listing;
#[cfg(test)]
#[path = "../src/management_test_hooks.rs"]
mod management_test_hooks;
#[path = "../src/markdown.rs"]
mod markdown;
#[path = "../src/platform.rs"]
mod platform;
#[path = "../src/secure_fs.rs"]
mod secure_fs;
#[path = "../src/share_management.rs"]
mod share_management;
#[path = "../src/share_routes.rs"]
mod share_routes;
#[path = "../src/visits.rs"]
mod visits;
#[path = "../src/web_auth.rs"]
mod web_auth;
#[path = "../src/web_management.rs"]
mod web_management;
#[path = "../src/web_management_page.rs"]
mod web_management_page;
#[path = "../src/web_sessions.rs"]
mod web_sessions;

use access::{NewShare, PasswordChange, TargetBinding, TargetKind, UpdateShare};
use std::io::BufRead;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Explicit opt-in for isolated LAN acceptance; default remains loopback-only.
    let lan = std::env::args().any(|arg| arg == "--lan");
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("files");
    std::fs::create_dir_all(root.join("文档/子目录"))?;
    std::fs::create_dir(root.join("文档/空目录"))?;
    std::fs::create_dir(root.join("文档/HTML"))?;
    std::fs::write(root.join("private-sibling.txt"), "OUTSIDE_SHARE_MARKER")?;
    std::fs::write(root.join("文档/单文件.txt"), "single file fixture\n")?;
    std::fs::write(root.join("文档/子目录/返回测试.txt"), "nested fixture")?;
    std::fs::write(
        root.join("文档/HTML/index.html"),
        "<!doctype html><meta charset=utf-8><title>可信 HTML fixture</title><h1>HTML index 已执行</h1><script>window.fixtureExecuted=true</script>",
    )?;
    std::fs::write(root.join("文档/100%#?.txt"), "encoded query fixture\n")?;
    std::fs::write(
        root.join("文档/active.svg"),
        "<svg xmlns='http://www.w3.org/2000/svg' onload='alert(1)'/>",
    )?;
    std::fs::write(
        root.join("文档")
            .join(format!("{}说明.txt", "超长中文名称".repeat(10))),
        "long name",
    )?;
    let image = image::RgbImage::from_fn(480, 160, |x, _| {
        if x < 240 {
            image::Rgb([37, 99, 235])
        } else {
            image::Rgb([219, 234, 254])
        }
    });
    image.save(root.join("文档/图片.png"))?;
    std::fs::write(root.join("文档/阅读.md"), "# 独立分享阅读\n\n![蓝色测试图片](图片.png)\n\n```rust\nfn main() { println!(\"fixture\"); }\n```\n\n[进入子目录](子目录/)\n")?;
    let access = access::AccessStore::load(dir.path().join("access.json"))?;
    access
        .set_admin("fixture-admin".into(), "fixture-admin-password".into())
        .await?;
    let mut config = config::Config::default();
    config.mappings.push(config::Mapping {
        id: "fixture".into(),
        name: "隔离测试目录".into(),
        local_path: root.to_string_lossy().into(),
        route: "docs".into(),
        enabled: true,
        allow_lan: lan,
        username: "legacy".into(),
        password_hash: "ignored-legacy".into(),
    });
    // 归属地预览：预置缓存让验收截图不依赖外网；下面两条本机/局域网
    // fixture 记录会在写入时被过滤，用来核对「日志只存公网访问」。
    let geo_path = dir.path().join("geo.json");
    let geo_ts = visits::now();
    std::fs::write(
        &geo_path,
        serde_json::json!({
            "203.0.113.24": {"ip":"203.0.113.24","country":"中国","region":"广东","city":"深圳","isp":"中国电信","source":"ip.sb","ts":geo_ts},
            "198.51.100.7": {"ip":"198.51.100.7","country":"中国","region":"北京","city":"北京","isp":"中国联通","source":"ip.sb","ts":geo_ts},
            "192.0.2.55": {"ip":"192.0.2.55","country":"美国","region":"California","city":"Mountain View","isp":"Google LLC","source":"ip.sb","ts":geo_ts},
            "198.51.100.90": {"ip":"198.51.100.90","country":"日本","region":"东京","city":"东京","isp":"Amazon","source":"iplocation.net","ts":geo_ts}
        })
        .to_string(),
    )?;
    let geo = std::sync::Arc::new(geo::GeoLookup::at(geo_path));
    // 预览用：灌几条有代表性的访问，便于核对日志表格与状态色。
    let visits = std::sync::Arc::new(visits::VisitLog::memory());
    {
        let ts = visits::now();
        let chrome = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
        let safari = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";
        for (ago, ip, ua, method, path, status, kind) in [
            (30u64, "203.0.113.24", chrome, "GET", "/my_mac/", 200u16, "folder"),
            (95, "203.0.113.24", chrome, "GET", "/my_mac/_share/8KSGkj4Fat8My2ow49Um-9v7U5VufbeFpAFbQv1m4q4/", 200, "share"),
            (140, "198.51.100.7", safari, "GET", "/my_mac/_share/q_E0hHhZ6fUU8uDqzdhvJ-0FJCLLgH2b5EceFqfW-Bg/", 200, "share"),
            (260, "192.0.2.55", "curl/8.7.1", "GET", "/wp-login.php", 404, "probe"),
            (265, "192.0.2.55", "curl/8.7.1", "GET", "/.env", 404, "probe"),
            (300, "192.0.2.55", "python-requests/2.32", "POST", "/my_mac/", 401, "auth"),
            (640, "198.51.100.90", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36 Edg/130.0.0.0", "GET", "/my_mac/docs/report.pdf", 200, "folder"),
            (1500, "203.0.113.24", chrome, "GET", "/my_mac/?v=1", 200, "folder"),
            (1700, "192.168.1.23", chrome, "GET", "/my_mac/docs/", 200, "folder"),
            (1800, "127.0.0.1", chrome, "GET", "/my_mac/", 200, "folder"),
            (3200, "192.0.2.55", "sqlmap/1.8.7#stable", "GET", "/?id=1%20AND%201=1", 404, "probe"),
        ] {
            visits.record(visits::Visit {
                ts: ts.saturating_sub(ago), ip: ip.into(), ua: ua.into(),
                method: method.into(), path: path.into(), status, kind: kind.into(), ms: 7,
            });
        }
    }
    let log_config = config.clone();
    let listener =
        tokio::net::TcpListener::bind(if lan { "0.0.0.0:0" } else { "127.0.0.1:0" }).await?;
    #[cfg(unix)]
    let mut interrupt = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::interrupt())?;
    let base = format!("http://{}", listener.local_addr()?);
    let mut manifest = serde_json::json!({"base":base,"admin":"fixture-admin","password":"fixture-admin-password","sharePassword":"fixture-share-password"});
    let mut controls = Vec::new();
    for (key, relative, kind, password) in [
        ("directory", "文档", TargetKind::Directory, None),
        ("single", "文档/单文件.txt", TargetKind::File, None),
        (
            "protected",
            "文档",
            TargetKind::Directory,
            Some("fixture-share-password".to_owned()),
        ),
        (
            "protectedB",
            "文档",
            TargetKind::Directory,
            Some("fixture-share-password".to_owned()),
        ),
        (
            "short",
            "文档",
            TargetKind::Directory,
            Some("fixture-share-password".to_owned()),
        ),
        (
            "revocable",
            "文档",
            TargetKind::Directory,
            Some("fixture-share-password".to_owned()),
        ),
    ] {
        let view = access
            .create(
                NewShare {
                    name: key.into(),
                    mapping_id: "fixture".into(),
                    relative: relative.into(),
                    expires_at: None,
                    password,
                },
                TargetBinding {
                    mapping_id: "fixture".into(),
                    root_path: root.to_string_lossy().into(),
                    relative: relative.into(),
                    kind,
                },
                now(),
            )
            .await?;
        manifest[key] = serde_json::json!(format!("{base}/_share/{}/", view.token));
        controls.push((key, view.id));
    }
    // Test-only URLs/credentials deliberately printed here, never in production logs.
    println!("FIXTURE={manifest}");
    println!("TEMP_DIR={}", dir.path().display());
    println!("CONTROL=stdin: revoke | expire | change-password | change-admin | integrity | stop; EOF also stops; temp data removed after graceful shutdown");
    let (tx, rx) = tokio::sync::oneshot::channel();
    // A dedicated stdin thread avoids Tokio stdin's uncancellable blocking read
    // holding runtime shutdown open after Ctrl+C. This thread has no file handles
    // or policies and is safely detached if stdin stays open when main exits.
    let (commands, mut input) = tokio::sync::mpsc::channel(8);
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let stop = line.trim() == "stop";
            if commands.blocking_send(line).is_err() || stop {
                break;
            }
        }
    });
    let control_access = access.clone();
    let control_root = root.clone();
    let controller = tokio::spawn(async move {
        while let Some(line) = input.recv().await {
            match line.trim() {
                "change-admin" => {
                    let result = control_access
                        .set_admin("fixture-admin".into(), "fixture-admin-new-password".into())
                        .await;
                    println!("CHANGE_ADMIN={}", result.is_ok());
                }
                "integrity" => {
                    let checks = [
                        ("private-sibling.txt", "OUTSIDE_SHARE_MARKER"),
                        ("文档/单文件.txt", "single file fixture\n"),
                    ];
                    println!(
                        "INTEGRITY={}",
                        checks
                            .iter()
                            .all(|(path, expected)| std::fs::read_to_string(
                                control_root.join(path)
                            )
                            .is_ok_and(|value| value == *expected))
                    );
                }
                "change-password" => {
                    let id = &controls
                        .iter()
                        .find(|(key, _)| *key == "protected")
                        .unwrap()
                        .1;
                    let result = control_access
                        .update(
                            id,
                            UpdateShare {
                                name: "protected".into(),
                                expires_at: None,
                                password_change: PasswordChange::Set("fixture-new-password".into()),
                            },
                            now(),
                        )
                        .await;
                    println!("CHANGE_PASSWORD={}", result.is_ok());
                }
                "revoke" => {
                    let id = &controls
                        .iter()
                        .find(|(key, _)| *key == "revocable")
                        .unwrap()
                        .1;
                    println!("REVOKE={:?}", control_access.revoke(id).await);
                }
                "expire" => {
                    let id = &controls.iter().find(|(key, _)| *key == "short").unwrap().1;
                    let result = control_access
                        .update(
                            id,
                            UpdateShare {
                                name: "short".into(),
                                expires_at: Some(now() + 2),
                                password_change: PasswordChange::Keep,
                            },
                            now(),
                        )
                        .await;
                    println!("EXPIRE={}", result.is_ok());
                }
                "stop" => break,
                _ => println!("UNKNOWN_CONTROL"),
            }
        }
        let _ = tx.send(());
    });
    axum::serve(
        listener,
        files::router(config, "share-acceptance-fixture".into(), access)
            .layer(axum::Extension(geo.clone()))
            .layer(axum::Extension(visits.clone()))
            .layer(axum::middleware::from_fn_with_state(
                (visits, log_config),
                visits::record,
            ))
            .into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        #[cfg(unix)]
        tokio::select! { _ = rx => {}, _ = interrupt.recv() => {} }
        #[cfg(not(unix))]
        tokio::select! { _ = rx => {}, _ = tokio::signal::ctrl_c() => {} }
    })
    .await?;
    controller.abort();
    let _ = controller.await;
    drop(dir);
    println!("STOPPED=temp directory removed, HTTP listener released");
    Ok(())
}
