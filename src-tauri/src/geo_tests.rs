//! 归属地模块的离线测试：绝不在测试里访问第三方接口。
use crate::geo::{
    china_location_name, country_name, is_public, local_label, parse_iplocation, parse_ips,
    parse_ipsb, GeoLookup, MAX_BATCH,
};
use std::net::IpAddr;

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

#[test]
fn only_public_ips_are_kept_and_deduplicated() {
    let raw = "8.8.8.8, 127.0.0.1 , 192.168.1.2, 10.0.0.1, 172.16.5.4, \
               169.254.1.1, 100.64.0.1, ::1, fc00::1, fe80::1, 0.0.0.0, \
               224.0.0.1, not-an-ip, 8.8.8.8, 1.1.1.1";
    assert_eq!(parse_ips(raw), vec!["8.8.8.8", "1.1.1.1"]);
    assert!(parse_ips("").is_empty());
    assert!(parse_ips("999.1.1.1, ; rm -rf /").is_empty());
}

#[test]
fn batch_is_capped_even_for_a_huge_header() {
    let raw = (1..80)
        .map(|i| format!("8.8.8.{i}"))
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(parse_ips(&raw).len(), MAX_BATCH);
}

#[test]
fn local_and_lan_ranges_are_not_public() {
    for s in [
        "127.0.0.1",
        "10.0.0.1",
        "172.16.0.1",
        "172.31.255.255",
        "192.168.1.1",
        "169.254.1.1",
        "100.64.0.1",
        "0.0.0.0",
        "224.0.0.1",
        "::1",
        "::",
        "fc00::1",
        "fd12::1",
        "fe80::1",
    ] {
        assert!(!is_public(&ip(s)), "{s} should be local/LAN");
    }
    for s in [
        "8.8.8.8",
        "1.1.1.1",
        "172.32.0.1",
        "203.0.113.5",
        "2001:4860:4860::8888",
    ] {
        assert!(is_public(&ip(s)), "{s} should be public");
    }
}

#[test]
fn local_labels_explain_why_no_lookup_happens() {
    assert_eq!(local_label(&ip("127.0.0.1")), Some("本机回环"));
    assert_eq!(local_label(&ip("192.168.1.2")), Some("内网地址"));
    assert_eq!(local_label(&ip("169.254.1.1")), Some("链路本地"));
    assert_eq!(local_label(&ip("100.64.0.1")), Some("运营商 NAT"));
    assert_eq!(local_label(&ip("8.8.8.8")), None);
}

#[test]
fn chinese_country_names_follow_the_official_position() {
    assert_eq!(country_name("HK", "Hong Kong"), "中国香港");
    assert_eq!(country_name("MO", "Macao"), "中国澳门");
    assert_eq!(country_name("TW", "Taiwan"), "中国台湾");
    assert_eq!(country_name("CN", "China"), "中国");
    assert_eq!(country_name("us", "United States"), "美国");
    assert_eq!(country_name("ZZ", "Atlantis"), "Atlantis");
    assert_eq!(country_name("", ""), "未知地区");
}

#[test]
fn chinese_locations_are_translated_without_touching_other_values() {
    assert_eq!(china_location_name("Beijing", false), "北京");
    assert_eq!(china_location_name("Beijing", true), "北京");
    assert_eq!(china_location_name("Guangdong", false), "广东");
    assert_eq!(china_location_name("Shenzhen", true), "深圳");
    assert_eq!(china_location_name("北京市", false), "北京市");
    assert_eq!(china_location_name("California", false), "California");
}

#[test]
fn parses_both_providers_and_rejects_empty_responses() {
    let body = r#"{"ip":"8.8.8.8","country":"United States","country_code":"US",
        "region":"California","city":"Mountain View","isp":"Google",
        "organization":"Google LLC"}"#;
    let g = parse_ipsb(body, "8.8.8.8", 100).unwrap();
    assert_eq!(g.country, "美国");
    assert_eq!(g.region, "California");
    assert_eq!(g.city, "Mountain View");
    assert_eq!(g.isp, "Google");
    assert_eq!(g.source, "ip.sb");
    assert_eq!(g.ts, 100);

    let china = parse_ipsb(
        r#"{"country":"China","country_code":"CN","region":"Beijing","city":"Beijing"}"#,
        "183.241.167.121",
        101,
    )
    .unwrap();
    assert_eq!(china.country, "中国");
    assert_eq!(china.region, "北京");
    assert_eq!(china.city, "北京");

    let backup = r#"{"ip":"1.1.1.1","country_name":"Australia","country_code2":"AU",
        "isp":"Cloudflare","response_code":"200"}"#;
    let g2 = parse_iplocation(backup, "1.1.1.1", 200).unwrap();
    assert_eq!(g2.country, "澳大利亚");
    assert_eq!(g2.isp, "Cloudflare");
    assert_eq!(g2.source, "iplocation.net");

    assert!(parse_ipsb("{}", "8.8.8.8", 1).is_none());
    assert!(parse_ipsb("<html>rate limited</html>", "8.8.8.8", 1).is_none());
    assert!(parse_ipsb(
        r#"{"country":"-","country_code":"-","isp":"TEST-NET"}"#,
        "192.0.2.55",
        1
    )
    .is_none());
    assert!(parse_iplocation(r#"{"response_code":"429"}"#, "1.1.1.1", 1).is_none());
    assert!(parse_iplocation(
        r#"{"response_code":"200","country_name":"-","country_code2":"-"}"#,
        "192.0.2.55",
        1
    )
    .is_none());
}

#[tokio::test]
async fn local_and_lan_requests_never_trigger_a_lookup() {
    let lookup = GeoLookup::memory();
    // 全是本地/局域网地址：parse_ips 直接滤空，不会有任何网络请求。
    let result = lookup
        .resolve("127.0.0.1,192.168.1.2,10.0.0.1,::1,fc00::1")
        .await;
    assert!(result.entries.is_empty());
    assert!(result.failed.is_empty());
}

#[tokio::test]
async fn cached_public_result_is_reused_without_network() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("geo.json");
    let ts = crate::visits::now();
    std::fs::write(
        &path,
        serde_json::json!({
            "8.8.8.8": {"ip":"8.8.8.8","country":"美国","region":"California",
                "city":"Mountain View","isp":"Google","source":"ip.sb","ts": ts}
        })
        .to_string(),
    )
    .unwrap();
    let lookup = GeoLookup::at(path.clone());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let result = lookup.resolve("8.8.8.8,192.168.1.9").await;
    assert_eq!(
        result.entries.len(),
        1,
        "only the cached public IP is returned"
    );
    assert_eq!(result.entries["8.8.8.8"].country, "美国");
    assert!(
        result.failed.is_empty(),
        "LAN address must not be reported as failed"
    );
}
