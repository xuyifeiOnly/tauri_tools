//! 访问日志的窗口、容量与脱敏边界。重点是「不能因为记录而泄露密钥」和
//! 「被扫时不能无限增长」，这两条不靠人工回归。
use crate::visits::*;
use std::net::SocketAddr;

fn visit_at(ts: u64, ip: &str, path: &str, status: u16) -> Visit {
    Visit {
        ts,
        ip: ip.into(),
        ua: "curl/8.0".into(),
        method: "GET".into(),
        path: path.into(),
        status,
        kind: "folder".into(),
        ms: 1,
    }
}

#[test]
fn recent_returns_newest_first() {
    let base = now().saturating_sub(100);
    let log = VisitLog::memory();
    log.record(visit_at(base, "1.1.1.1", "/a", 200));
    log.record(visit_at(base + 1, "2.2.2.2", "/b", 200));
    log.record(visit_at(base + 2, "3.3.3.3", "/c", 404));
    let (items, total, _) = log.recent(10, None);
    assert_eq!(total, 3);
    assert_eq!(
        items.iter().map(|v| v.ip.as_str()).collect::<Vec<_>>(),
        ["3.3.3.3", "2.2.2.2", "1.1.1.1"]
    );
}

#[test]
fn kind_filter_narrows_without_dropping_the_rest() {
    let log = VisitLog::memory();
    let mut probe = visit_at(now(), "9.9.9.9", "/wp-admin", 404);
    probe.kind = "probe".into();
    log.record(probe);
    log.record(visit_at(now(), "8.8.8.8", "/my_mac/", 200));
    let (items, total, _) = log.recent(10, Some("probe"));
    assert_eq!(total, 2);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].ip, "9.9.9.9");
}

#[test]
fn capacity_keeps_the_newest_and_counts_drops() {
    let base = now().saturating_sub(MAX_ENTRIES as u64 + 10);
    let log = VisitLog::memory();
    for i in 0..(MAX_ENTRIES + 5) {
        log.record(visit_at(base + i as u64, "1.1.1.1", "/x", 200));
    }
    let (items, total, dropped) = log.recent(MAX_ENTRIES + 10, None);
    assert_eq!(total as usize, MAX_ENTRIES);
    assert_eq!(dropped, 5);
    // 保留的是最新的那批。
    assert_eq!(items[0].ts, base + (MAX_ENTRIES as u64 + 4));
}

#[test]
fn loading_drops_records_outside_the_retention_window() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("visits.jsonl");
    let stale = serde_json::to_string(&visit_at(
        now().saturating_sub(RETENTION_SECS + 60),
        "6.6.6.6",
        "/old",
        200,
    ))
    .unwrap();
    let fresh = serde_json::to_string(&visit_at(now(), "7.7.7.7", "/new", 200)).unwrap();
    std::fs::write(&path, format!("{stale}\n{fresh}\n")).unwrap();
    let log = VisitLog::at(path.clone());
    let (items, total, _) = log.recent(10, None);
    assert_eq!(total, 1, "超过 30 天的记录必须在加载时丢弃");
    assert_eq!(items[0].ip, "7.7.7.7");
    // 裁剪会重写文件，旧行不再保留在磁盘上。
    let body = std::fs::read_to_string(&path).unwrap();
    assert!(!body.contains("/old"));
}

#[test]
fn scrub_removes_share_keys_but_keeps_the_probe_signal() {
    let uri: axum::http::Uri = "/my_mac/_app/web/?k=SUPERSECRET&v=2".parse().unwrap();
    let path = scrub(&uri);
    assert!(!path.contains("SUPERSECRET"), "{path}");
    assert!(path.contains("v=2"), "{path}");
    // 扫描器常把攻击载荷塞进 query，保留下来才有排查价值。
    let attack: axum::http::Uri = "/?cmd=cat%20/etc/passwd&token=abc".parse().unwrap();
    let path = scrub(&attack);
    assert!(path.contains("cmd=cat"), "{path}");
    assert!(!path.contains("token=abc"), "{path}");
    assert!(path.contains('…'), "{path}");
}

#[test]
fn static_assets_are_skipped_but_documents_are_not() {
    assert!(is_static("/web-manager/assets/tools-BlfbL9uP.js"));
    assert!(is_static("/x.woff2"));
    assert!(is_static("/favicon.ico"));
    // 下载类请求是「有人拿走了什么」的证据，必须留。
    assert!(!is_static("/my_mac/docs/report.pdf"));
    assert!(!is_static("/my_mac/docs/data.zip"));
    assert!(!is_static("/my_mac/"));
}

#[test]
fn client_ip_only_trusts_forwarding_headers_from_loopback() {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert("x-forwarded-for", "203.0.113.9, 10.0.0.1".parse().unwrap());
    let loopback = Some("127.0.0.1:5000".parse::<SocketAddr>().unwrap());
    assert_eq!(client_ip(&headers, loopback), "203.0.113.9");
    // 公网直连的请求自带这个头也不能采信，否则 IP 可被任意伪造。
    let remote = Some("198.51.100.7:5000".parse::<SocketAddr>().unwrap());
    assert_eq!(client_ip(&headers, remote), "198.51.100.7");
}

#[test]
fn classify_separates_probes_from_normal_traffic() {
    let c = crate::config::Config {
        base_path: "/my_mac".into(),
        apps: vec![crate::config::PortMapping {
            id: "a".into(),
            name: "本地服务".into(),
            local_port: 4079,
            route: "web_tools".into(),
            enabled: true,
            allow_lan: false,
            access_key: String::new(),
            expires_at: None,
        }],
        ..crate::config::Config::default()
    };
    assert_eq!(classify(&c, "/my_mac/_app/web_tools/", 200), "app");
    assert_eq!(classify(&c, "/my_mac/_share/abc", 200), "share");
    assert_eq!(classify(&c, "/my_mac/", 401), "auth");
    assert_eq!(classify(&c, "/wp-admin", 404), "probe");
    assert_eq!(classify(&c, "/my_mac/", 200), "folder");
}

#[test]
fn record_appends_one_line_per_visit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("visits.jsonl");
    let log = VisitLog::at(path.clone());
    log.record(visit_at(now(), "5.5.5.5", "/a", 200));
    log.record(visit_at(now(), "5.5.5.5", "/b", 200));
    let body = std::fs::read_to_string(&path).unwrap();
    assert_eq!(body.lines().count(), 2);
    assert!(body.contains("/a") && body.contains("/b"));
}

#[test]
fn internal_visits_never_reach_the_log() {
    let log = VisitLog::memory();
    for ip in [
        "127.0.0.1",
        "::1",
        "192.168.1.23",
        "10.0.0.7",
        "169.254.4.4",
        "100.64.1.1",
        "",
        "not-an-ip",
    ] {
        log.record(visit_at(now(), ip, "/local", 200));
    }
    log.record(visit_at(now(), "8.8.8.8", "/public", 200));
    let (items, total, _) = log.recent(10, None);
    assert_eq!(total, 1, "本机 / 局域网 / 非法地址都不能入日志");
    assert_eq!(items[0].ip, "8.8.8.8");
}

#[test]
fn loading_purges_internal_records_written_by_older_versions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("visits.jsonl");
    let local = serde_json::to_string(&visit_at(now(), "127.0.0.1", "/local", 200)).unwrap();
    let lan = serde_json::to_string(&visit_at(now(), "192.168.1.23", "/lan", 200)).unwrap();
    let public = serde_json::to_string(&visit_at(now(), "9.9.9.9", "/public", 200)).unwrap();
    std::fs::write(&path, format!("{local}\n{lan}\n{public}\n")).unwrap();
    let log = VisitLog::at(path.clone());
    let (items, total, _) = log.recent(10, None);
    assert_eq!(total, 1, "历史文件里的内网记录必须在加载时丢弃");
    assert_eq!(items[0].ip, "9.9.9.9");
    // 裁剪会重写文件，旧的内网行不能继续留在磁盘上。
    let body = std::fs::read_to_string(&path).unwrap();
    assert!(!body.contains("127.0.0.1") && !body.contains("192.168.1.23"));
}
