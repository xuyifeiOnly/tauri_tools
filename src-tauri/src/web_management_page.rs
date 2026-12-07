//! Management is an explicit capability passed only by the ordinary admin router.
use crate::files::escape;

pub(crate) struct Target {
    pub href: String,
    pub mapping_id: String,
    pub relative: String,
    pub name: String,
}
pub(crate) struct ManagementLinks {
    pub lan: bool,
    pub endpoint: String,
    pub workspace: String,
    pub current: Option<Target>,
    pub targets: Vec<Target>,
}
pub(crate) struct Page {
    pub body: String,
    pub csp: String,
}
fn button(target: &Target, label: &str) -> String {
    format!("<button type=\"button\" class=\"share-target\" data-mapping=\"{}\" data-relative=\"{}\" data-name=\"{}\" hidden>{}</button>", escape(&target.mapping_id), escape(&target.relative), escape(&target.name), label)
}
pub(crate) fn enhance(mut body: String, links: &ManagementLinks) -> Page {
    let nonce = uuid::Uuid::new_v4().simple().to_string();
    // Attach a sibling button, never an interactive child of the resource link.
    for target in &links.targets {
        let anchor = format!("<a class=\"row\" href=\"{}\"", escape(&target.href));
        if let Some(start) = body.find(&anchor) {
            if let Some(end) = body[start..].find("</a>") {
                body.insert_str(start + end + 4, &button(target, "分享"));
            }
        }
    }
    let home = links.workspace.split('#').next().unwrap_or("/");
    let navigation = format!(concat!(
        "<div class=\"workspace-toolbar\"><nav class=\"management-nav\" aria-label=\"工作台\"><a data-view=\"files\" href=\"{}\">文件浏览</a><a data-view=\"shares\" href=\"{}\">分享列表</a><a data-view=\"visits\" href=\"{}\">访问日志</a></nav>",
        "<details class=\"management-risk\"><summary>使用提示</summary><p>仅分享可信内容。同源 HTML 可借用已登录管理员权限创建或撤销分享。<span id=\"transport-note\"></span></p></details></div>",
        "<noscript><p>分享管理需要启用 JavaScript。</p></noscript>",
        "<div id=\"suixiang-management\" data-endpoint=\"{}\"><div id=\"management-feedback\" role=\"status\" aria-live=\"polite\"></div><a id=\"management-login\" href=\"{}\" hidden>重新登录工作台</a>",
        "<section id=\"share-list\" aria-label=\"全局分享列表\" hidden><div class=\"share-list-toolbar\"><h1>分享列表</h1><div class=\"share-filters\"><label><span class=\"control-label\">搜索分享</span><input id=\"share-search\" type=\"search\" placeholder=\"搜索名称或位置\"></label><label><span class=\"control-label\">筛选状态</span><select id=\"share-filter\"><option value=\"\">全部状态</option><option value=\"active\">有效</option><option value=\"expired\">过期</option><option value=\"revoked\">撤销</option><option value=\"unavailable\">映射失效</option></select></label><button id=\"share-refresh\" type=\"button\">刷新</button></div></div>",
        "<div class=\"share-columns\" aria-hidden=\"true\"><span>名称 / 位置</span><span>状态</span><span>到期时间</span><span>操作</span></div><div id=\"share-records\"></div>",
        "<nav class=\"share-pagination\" aria-label=\"分享分页\"><span id=\"share-page-info\" role=\"status\" aria-live=\"polite\"></span><label>每页 <select id=\"share-page-size\"><option value=\"10\">10 条</option><option value=\"20\">20 条</option><option value=\"50\">50 条</option></select></label><button id=\"share-page-prev\" type=\"button\">上一页</button><button id=\"share-page-next\" type=\"button\">下一页</button></nav></section>",
        "<section id=\"visit-log\" aria-label=\"访问日志\" hidden><div class=\"share-list-toolbar\"><h1>访问日志</h1><div class=\"share-filters\">",
        "<label><span class=\"control-label\">类型</span><select id=\"visit-filter\"><option value=\"\">全部</option><option value=\"auth\">认证失败</option><option value=\"probe\">探测 404</option><option value=\"share\">分享访问</option><option value=\"app\">端口映射</option><option value=\"folder\">目录浏览</option></select></label>",
        "<label><span class=\"control-label\">筛选</span><input id=\"visit-search\" type=\"search\" placeholder=\"IP、地址或归属地\"></label><button id=\"visit-refresh\" type=\"button\">刷新</button>",
        "<button id=\"visit-geo-toggle\" type=\"button\" aria-pressed=\"true\">归属地：开</button><button id=\"visit-geo-refresh\" type=\"button\">查询归属地</button></div></div>",
        "<p class=\"visit-geo-note\" id=\"visit-geo-note\">仅保存公网访问；本机与局域网请求不写入日志，归属地只查询公网 IP。</p>",
        "<p class=\"visit-note\" id=\"visit-note\" role=\"status\" aria-live=\"polite\"></p>",
        "<div class=\"visit-columns\" aria-hidden=\"true\"><span>时间</span><span>来源 IP</span><span>归属地</span><span>请求</span><span>状态</span><span>浏览器</span></div><div id=\"visit-records\"></div>",
        "<nav class=\"share-pagination\" aria-label=\"日志分页\"><span id=\"visit-page-info\" role=\"status\" aria-live=\"polite\"></span><label>每页 <select id=\"visit-page-size\"><option value=\"20\">20 条</option><option value=\"50\">50 条</option><option value=\"100\">100 条</option></select></label><button id=\"visit-page-prev\" type=\"button\">上一页</button><button id=\"visit-page-next\" type=\"button\">下一页</button></nav></section></div><div id=\"file-view\">"
    ), escape(home), escape(&links.workspace), escape(&format!("{home}#suixiang-visits")), escape(&links.endpoint), escape(&links.workspace));
    let navigation = if links.lan {
        navigation.replace(
            &format!(
                "<a data-view=\"visits\" href=\"{}\">访问日志</a>",
                escape(&format!("{home}#suixiang-visits"))
            ),
            "",
        )
    } else {
        navigation
    };
    body = body.replacen("<main>", &format!("<main>{navigation}"), 1);
    let current = links
        .current
        .as_ref()
        .map(|t| button(t, "分享此目录"))
        .unwrap_or_default();
    body = body.replacen(
        "</span></section><section class=\"browser\"",
        &format!("</span>{current}</section><section class=\"browser\""),
        1,
    );
    body = body.replacen("</main>", "</div></main>", 1);
    body = body.replace("<style>", &format!("<style nonce=\"{nonce}\">"));
    body = body.replacen(
        "</head>",
        &format!(
            "<style nonce=\"{nonce}\">{}</style></head>",
            include_str!("web_management_page.css")
        ),
        1,
    );
    body = body.replacen(
        "</body>",
        &format!(
            "{}<script nonce=\"{nonce}\">{}\n{}</script></body>",
            include_str!("web_management_dialog.html"),
            include_str!("web_management_core.js"),
            include_str!("web_management_page.js")
        ),
        1,
    );
    Page { body, csp: format!("default-src 'none'; style-src 'nonce-{nonce}'; script-src 'nonce-{nonce}'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'") }
}
pub(crate) fn response(
    body: String,
    links: Option<&ManagementLinks>,
    head: bool,
) -> axum::response::Response {
    match links {
        None => crate::files::html(body, head),
        Some(links) => {
            let page = enhance(body, links);
            let mut response = crate::files::html(page.body, head);
            response.headers_mut().insert(
                axum::http::header::CONTENT_SECURITY_POLICY,
                page.csp.parse().unwrap(),
            );
            response
        }
    }
}
#[cfg(test)]
#[path = "web_management_page_tests.rs"]
mod tests;
