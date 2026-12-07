//! 访问日志：为排查「谁在访问、有没有人在扫」保留最近 30 天的请求记录。
//!
//! **只保存公网访问**：本机回环、局域网、链路本地、运营商 NAT、组播/保留段
//! 一律不落盘，也不查归属地；判定口径与 `geo::is_public` 共用。启动加载历史
//! 文件时也会把旧版本写入的内网记录清掉，避免日志里混进本机调试流量。
//! 只记录**页面级**请求与所有错误响应：静态资源会跳过，否则一个端口映射页面
//! 就能刷出几十条噪音；而 4xx/5xx 恰恰是探测与爆破的主要信号，必须留。
//! 记录永不阻塞响应：内存里维护窗口，落盘是追加写，裁剪按时间窗批量重写。
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::Mutex,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

/// 保留窗口：一个月。超过的记录在裁剪时丢弃。
pub(crate) const RETENTION_SECS: u64 = 30 * 24 * 3600;
/// 硬上限：防止被扫时把内存和磁盘撑爆。
pub(crate) const MAX_ENTRIES: usize = 20_000;
const UA_LIMIT: usize = 240;
const PATH_LIMIT: usize = 400;
/// 两次重写日志文件的间隔，避免每个请求都做一次全量 IO。
const PRUNE_INTERVAL: u64 = 6 * 3600;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Visit {
    pub ts: u64,
    pub ip: String,
    pub ua: String,
    pub method: String,
    pub path: String,
    pub status: u16,
    /// folder / share / app / admin / probe
    pub kind: String,
    pub ms: u64,
}

pub(crate) struct VisitLog {
    file: Option<PathBuf>,
    inner: Mutex<Inner>,
}

struct Inner {
    entries: VecDeque<Visit>,
    /// 因超出上限被丢弃的条数，界面上用来提示「更早的记录已滚动清理」。
    dropped: u64,
    last_prune: u64,
    /// 加载历史时丢过行（内网 / 过期 / 损坏），需要把文件重写干净。
    dirty: bool,
}

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 是否是公网来源：日志与归属地共用 `geo::is_public` 这一套判定，避免
/// 两处标准不一致（例如一边记了内网、一边拒绝查归属地）。无法解析的
/// 空值/非法值同样不记录。
pub(crate) fn is_public_ip(ip: &str) -> bool {
    ip.parse::<IpAddr>()
        .is_ok_and(|parsed| crate::geo::is_public(&parsed))
}

impl Inner {
    fn prune(&mut self, file: Option<&PathBuf>) {
        let cutoff = now().saturating_sub(RETENTION_SECS);
        let before = self.entries.len();
        // 顺带清掉历史文件里旧版本写入的内网记录，重写后磁盘上也干净。
        self.entries
            .retain(|v| v.ts >= cutoff && is_public_ip(&v.ip));
        let removed = before - self.entries.len();
        while self.entries.len() > MAX_ENTRIES {
            self.entries.pop_front();
            self.dropped = self.dropped.saturating_add(1);
        }
        if let Some(path) = file {
            // 重写而不是无限追加：窗口外的行连同已滚动的行一起消失。
            if removed > 0 || self.dropped > 0 || self.dirty {
                let body = self
                    .entries
                    .iter()
                    .map(|v| serde_json::to_string(v).unwrap_or_default())
                    .collect::<Vec<_>>()
                    .join("\n");
                let _ = std::fs::write(path, body);
                self.dropped = 0;
                self.dirty = false;
            }
        }
        self.last_prune = now();
    }
}

impl VisitLog {
    /// 纯内存模式：测试与未指定数据目录时使用。
    pub(crate) fn memory() -> Self {
        Self {
            file: None,
            inner: Mutex::new(Inner {
                entries: VecDeque::new(),
                dropped: 0,
                last_prune: now(),
                dirty: false,
            }),
        }
    }

    /// 绑定到数据目录下的 `visits.jsonl`，启动时加载窗口内的历史。
    pub(crate) fn at(path: PathBuf) -> Self {
        if !path.exists() {
            let _ = std::fs::write(&path, "");
        }
        // 日志里有真实访问 IP，只允许当前用户读取。
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        let mut entries = VecDeque::new();
        let mut dirty = false;
        if let Ok(body) = std::fs::read_to_string(&path) {
            for line in body.lines().take(MAX_ENTRIES * 2) {
                if line.is_empty() {
                    continue;
                }
                match serde_json::from_str::<Visit>(line) {
                    // 旧版本可能把本机调试流量写进来，加载时一并丢弃。
                    Ok(v) if is_public_ip(&v.ip) => entries.push_back(v),
                    _ => dirty = true,
                }
            }
        }
        let log = Self {
            file: Some(path),
            inner: Mutex::new(Inner {
                entries,
                dropped: 0,
                last_prune: now(),
                dirty,
            }),
        };
        let file = log.file.clone();
        if let Ok(mut inner) = log.inner.lock() {
            inner.prune(file.as_ref());
        }
        log
    }

    pub(crate) fn record(&self, visit: Visit) {
        // 双保险：中间件已过滤，这里再挡一次，任何调用点都写不进内网记录。
        if !is_public_ip(&visit.ip) {
            return;
        }
        let Ok(mut inner) = self.inner.lock() else {
            return;
        };
        let overflow = inner.entries.len() >= MAX_ENTRIES;
        inner.entries.push_back(visit);
        if overflow {
            inner.entries.pop_front();
            inner.dropped = inner.dropped.saturating_add(1);
        }
        if let Some(path) = &self.file {
            use std::io::Write;
            let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            else {
                return;
            };
            if let Ok(line) = serde_json::to_string(inner.entries.back().unwrap()) {
                let _ = writeln!(f, "{line}");
            }
        }
        let due = now().saturating_sub(inner.last_prune) >= PRUNE_INTERVAL;
        if due {
            let file = self.file.clone();
            inner.prune(file.as_ref());
        }
    }

    /// 倒序返回最近的记录，`kind` 为空表示不过滤。
    pub(crate) fn recent(&self, limit: usize, kind: Option<&str>) -> (Vec<Visit>, u64, u64) {
        let Ok(inner) = self.inner.lock() else {
            return (vec![], 0, 0);
        };
        let mut items: Vec<Visit> = inner
            .entries
            .iter()
            .filter(|v| kind.is_none_or(|k| v.kind == k))
            .cloned()
            .collect();
        // 并发写入时时间戳可能交错，按时间排而不是按插入顺序排。
        items.sort_unstable_by(|a, b| b.ts.cmp(&a.ts));
        items.truncate(limit.min(MAX_ENTRIES));
        (items, inner.entries.len() as u64, inner.dropped)
    }
}

/// 从请求里取真实来源 IP。只有回环来源（本机 nginx / SSH 隧道）才信任
/// `X-Forwarded-For`，否则任何人都能伪造成任意 IP。
pub(crate) fn client_ip(headers: &axum::http::HeaderMap, peer: Option<SocketAddr>) -> String {
    let loopback = peer.is_none_or(|p| p.ip().is_loopback());
    if loopback {
        for name in ["x-forwarded-for", "x-real-ip"] {
            let Some(value) = headers.get(name).and_then(|v| v.to_str().ok()) else {
                continue;
            };
            for part in value.split(',') {
                let candidate = part.trim();
                if let Ok(ip) = candidate.parse::<IpAddr>() {
                    return ip.to_string();
                }
            }
        }
    }
    peer.map(|p| p.ip().to_string()).unwrap_or_default()
}

/// 静态资源不值得进日志：一次页面访问会连带几十个 js/css/图片请求。
/// 但文档下载（pdf/zip/md 等）要留，那是「有人拿走了什么」的线索。
pub(crate) fn is_static(path: &str) -> bool {
    let ext = path
        .rsplit_once('.')
        .map(|(_, e)| e.split(['?', '#']).next().unwrap_or(""))
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "js" | "mjs"
            | "css"
            | "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "svg"
            | "ico"
            | "webp"
            | "avif"
            | "woff"
            | "woff2"
            | "ttf"
            | "otf"
            | "map"
    )
}

/// 路径里可能带分享票据或口令，落盘前必须抹掉，否则日志页本身就是泄密点。
pub(crate) fn scrub(uri: &axum::http::Uri) -> String {
    let path = uri.path();
    let Some(query) = uri.query() else {
        return path.chars().take(PATH_LIMIT).collect();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .filter(|pair| {
            let key = pair.split('=').next().unwrap_or("").to_ascii_lowercase();
            !matches!(
                key.as_str(),
                "k" | "key" | "token" | "password" | "secret" | "auth" | "session"
            )
        })
        .collect();
    let mut out = path.to_string();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if kept.len() < query.split('&').filter(|p| !p.is_empty()).count() {
        out.push_str(if out.ends_with('?') { "" } else { "&" });
        out.push_str("…");
    }
    out.chars().take(PATH_LIMIT).collect()
}

/// 给请求归类，便于在界面上按「目录 / 分享 / 端口映射 / 扫描」筛。
pub(crate) fn classify(c: &crate::config::Config, raw: &str, status: u16) -> String {
    if status == 401 || status == 403 {
        return "auth".into();
    }
    let local = raw.strip_prefix(c.base_path.as_str()).unwrap_or(raw);
    if raw == "/_health" || local == "/_health" {
        return "health".into();
    }
    if local == "/_share" || local.starts_with("/_share/") {
        return "share".into();
    }
    if let Some((route, _)) = crate::app_proxy::split(local) {
        if c.apps.iter().any(|a| a.route == route) {
            return "app".into();
        }
    }
    if status == 404 {
        return "probe".into();
    }
    "folder".into()
}

fn trim_ua(headers: &axum::http::HeaderMap) -> String {
    let raw = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    raw.chars()
        .filter(|c| !c.is_control())
        .take(UA_LIMIT)
        .collect()
}

pub(crate) async fn record(
    axum::extract::State((log, config)): axum::extract::State<(
        std::sync::Arc<VisitLog>,
        crate::config::Config,
    )>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let started = Instant::now();
    let peer = request
        .extensions()
        .get::<axum::extract::ConnectInfo<SocketAddr>>()
        .map(|p| p.0);
    let ip = client_ip(request.headers(), peer);
    let method = request.method().as_str().to_owned();
    let path = scrub(request.uri());
    let ua = trim_ua(request.headers());
    let raw_path = request.uri().path().to_owned();
    let own_api = request
        .uri()
        .query()
        .is_some_and(|q| q.contains(crate::web_management::QUERY));
    let response = next.run(request).await;
    let status = response.status().as_u16();
    // 静态资源成功命中就不记；任何错误都留痕。本机/局域网请求从不入日志。
    let interesting =
        !own_api && (status >= 400 || (!is_static(&raw_path) && !raw_path.starts_with("/_health")));
    if interesting && is_public_ip(&ip) {
        log.record(Visit {
            ts: now(),
            ip,
            ua,
            method,
            path,
            status,
            kind: classify(&config, &raw_path, status),
            ms: started.elapsed().as_millis().min(600_000) as u64,
        });
    }
    response
}
