use super::*;

#[test]
fn renderer_is_nonce_bound_and_only_explicit_management_mode_has_controls() {
    let links = ManagementLinks {
        lan: false,
        endpoint: "/my_mac/?__suixiang=management-v1".into(),
        workspace: "/my_mac/#suixiang-shares".into(),
        current: None,
        targets: vec![Target {
            href: "./x".into(),
            mapping_id: "docs".into(),
            relative: "报告%#?<script>".into(),
            name: "\"<img>".into(),
        }],
    };
    let plain = crate::listing::render(
        "files",
        &[],
        None,
        vec![crate::listing::Entry {
            name: "\"<img>".into(),
            href: "./x".into(),
            directory: false,
            size: None,
            protected: false,
        }],
        true,
    );
    assert!(!plain.contains("suixiang-management"));
    let page = enhance(plain, &links);
    assert!(!page.body.contains("<script>"));
    assert!(page.body.contains("&lt;img&gt;"));
    assert!(page.body.contains("分享管理需要启用 JavaScript"));
    assert!(page.body.contains("share-page-size"));
    assert!(page.body.contains("<details class=\"management-risk\">"));
    assert!(!page.body.contains("管理员工作台 · 文件只读"));
    assert!(!page.body.contains("rootPath"));
    let nonce = page
        .csp
        .split("'nonce-")
        .nth(1)
        .unwrap()
        .split('\'')
        .next()
        .unwrap();
    assert!(page.body.contains(&format!("nonce=\"{nonce}\"")));
    assert!(!page.csp.contains("unsafe-inline"));
    assert!(!page.body.contains("https://"));
    assert!(page
        .body
        .contains("</a><button type=\"button\" class=\"share-target\""));
}
