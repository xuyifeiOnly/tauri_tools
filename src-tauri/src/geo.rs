//! IP 归属地：仅在管理员打开「访问日志」时按需查询，结果缓存 30 天。
//!
//! 设计边界：
//! - 只统计公网访问：回环 / 局域网 / 链路本地 / 保留段直接跳过，既不查询
//!   也不展示归属地，内网地址绝不发给第三方；
//! - 公网 IP 才查第三方接口，**请求里只带 IP**，不带路径、Cookie 或 UA；
//! - 查询失败不写缓存、不阻塞日志渲染，界面显示「查询失败」；
//! - 缓存落盘 `geo.json`（权限 600），容量与有效期都有上限。
//!
//! 注意：能否看到真实公网 IP，取决于公网入口是否转发 `X-Forwarded-For`。
//! 若服务器只把请求转进隧道而不带该头，日志里全是 127.0.0.1，归属地
//! 只能是「本机回环」——这不是查询失败，而是链路没传来源 IP。

use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    net::IpAddr,
    path::PathBuf,
    sync::Mutex,
    time::Duration,
};

/// 单次请求最多解析多少个 IP，避免把日志页变成对外扫描器。
pub(crate) const MAX_BATCH: usize = 24;
/// 与访问日志一致：归属地缓存也只留一个月。
pub(crate) const CACHE_TTL: u64 = 30 * 24 * 3600;
/// 缓存硬上限，防止被扫时把内存与 geo.json 撑大。
const MAX_CACHED: usize = 5_000;
const TIMEOUT: Duration = Duration::from_secs(3);
/// 每批并发数；免费接口有限流，别一次打满。
const CONCURRENCY: usize = 4;
const BATCH_DEADLINE: Duration = Duration::from_secs(8);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Geo {
    pub ip: String,
    /// 国家/地区（公网 IP 的归属地）。
    pub country: String,
    pub region: String,
    pub city: String,
    pub isp: String,
    /// local / ip.sb / iplocation.net
    pub source: String,
    pub ts: u64,
}

pub(crate) struct GeoResult {
    pub entries: BTreeMap<String, Geo>,
    pub failed: Vec<String>,
}

pub(crate) struct GeoLookup {
    client: reqwest::Client,
    cache: Mutex<HashMap<String, Geo>>,
    file: Option<PathBuf>,
}

fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("suixiang-geo/1.0")
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

impl GeoLookup {
    /// 纯内存模式：测试与未指定数据目录时使用。
    pub(crate) fn memory() -> Self {
        Self {
            client: http_client(),
            cache: Mutex::new(HashMap::new()),
            file: None,
        }
    }

    /// 绑定数据目录下的 `geo.json`，启动时加载未过期的缓存。
    pub(crate) fn at(path: PathBuf) -> Self {
        if !path.exists() {
            let _ = std::fs::write(&path, "{}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        let mut cache: HashMap<String, Geo> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let cutoff = crate::visits::now().saturating_sub(CACHE_TTL);
        cache.retain(|_, g| g.ts >= cutoff && g.ip.parse::<IpAddr>().is_ok());
        Self {
            client: http_client(),
            cache: Mutex::new(cache),
            file: Some(path),
        }
    }

    /// 解析逗号分隔的 IP 列表：规范化、去重、拒绝非法值、限制批量。
    /// 只有能通过 `IpAddr` 解析的值才会进入 URL，避免 SSRF 与头注入。
    pub(crate) async fn resolve(&self, raw: &str) -> GeoResult {
        let ts = crate::visits::now();
        let mut result = GeoResult {
            entries: BTreeMap::new(),
            failed: Vec::new(),
        };
        let mut pending: Vec<String> = Vec::new();
        {
            let cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
            // parse_ips 已经滤掉本机/局域网/保留段：这些来源不做归属地统计，
            // 也不占用查询额度，更不会把内网地址发给第三方接口。
            for ip in parse_ips(raw) {
                if let Some(hit) = cache.get(&ip) {
                    if ts.saturating_sub(hit.ts) < CACHE_TTL {
                        result.entries.insert(ip.clone(), hit.clone());
                        continue;
                    }
                }
                if !pending.contains(&ip) {
                    pending.push(ip);
                }
            }
        }
        // 分批并发，任何一批超时就放弃该批，绝不拖住日志页。
        for chunk in pending.chunks(CONCURRENCY) {
            let mut set = tokio::task::JoinSet::new();
            for ip in chunk {
                let client = self.client.clone();
                let owned = ip.clone();
                set.spawn(async move { (owned.clone(), query(client, &owned).await) });
            }
            let batch = tokio::time::timeout(BATCH_DEADLINE, async {
                let mut out = Vec::new();
                while let Some(Ok(item)) = set.join_next().await {
                    out.push(item);
                }
                out
            })
            .await
            .unwrap_or_default();
            let mut fresh = Vec::new();
            for (ip, found) in batch {
                match found {
                    Some(g) => {
                        result.entries.insert(ip.clone(), g.clone());
                        fresh.push(g);
                    }
                    None => result.failed.push(ip),
                }
            }
            if !fresh.is_empty() {
                self.store(fresh, ts);
            }
        }
        result
    }

    fn store(&self, items: Vec<Geo>, ts: u64) {
        let Ok(mut cache) = self.cache.lock() else {
            return;
        };
        for g in items {
            cache.insert(g.ip.clone(), g);
        }
        let cutoff = ts.saturating_sub(CACHE_TTL);
        cache.retain(|_, g| g.ts >= cutoff);
        while cache.len() > MAX_CACHED {
            let Some(oldest) = cache.values().min_by_key(|g| g.ts).map(|g| g.ip.clone()) else {
                break;
            };
            cache.remove(&oldest);
        }
        if let Some(path) = &self.file {
            if let Ok(body) = serde_json::to_string(&*cache) {
                let _ = std::fs::write(path, body);
            }
        }
    }
}

/// 逗号分隔 → 规范化**公网** IP 列表。非法值、本机/局域网/保留段全部丢弃；
/// 规范化后去重，最多 MAX_BATCH 个。本地与局域网访问不参与归属地统计。
pub(crate) fn parse_ips(raw: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for part in raw.split(',') {
        if out.len() >= MAX_BATCH {
            break;
        }
        let s = part.trim();
        if s.is_empty() || s.len() > 64 {
            continue;
        }
        if let Ok(ip) = s.parse::<IpAddr>() {
            if !is_public(&ip) {
                continue;
            }
            let key = ip.to_string();
            if seen.insert(key.clone()) {
                out.push(key);
            }
        }
    }
    out
}

/// 是否需要查归属地：只有公网单播地址才需要。
pub(crate) fn is_public(ip: &IpAddr) -> bool {
    local_label(ip).is_none()
}

/// 本地能确定语义的地址不查外网。TEST-NET 文档地址（203.0.113.x 等）故意
/// 不在这里拦截：它们虽是保留段，但出现在日志里通常是验收数据，交给在线
/// 查询返回「保留地址」或空结果，比直接猜一个归属地更诚实。
pub(crate) fn local_label(ip: &IpAddr) -> Option<&'static str> {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            if v.is_loopback() {
                Some("本机回环")
            } else if v.is_private() {
                Some("内网地址")
            } else if v.is_link_local() {
                Some("链路本地")
            } else if v.is_unspecified() {
                Some("未指定地址")
            } else if o[0] == 100 && (64..=127).contains(&o[1]) {
                Some("运营商 NAT")
            } else if o[0] == 0 || o[0] >= 224 {
                Some("组播 / 保留")
            } else {
                None
            }
        }
        IpAddr::V6(v) => {
            if v.is_loopback() {
                Some("本机回环")
            } else if v.is_unspecified() {
                Some("未指定地址")
            } else {
                let s = v.segments();
                // fc00::/7 唯一本地地址；fe80::/10 链路本地。
                if (s[0] & 0xfe00) == 0xfc00 {
                    Some("内网地址")
                } else if (s[0] & 0xffc0) == 0xfe80 {
                    Some("链路本地")
                } else {
                    None
                }
            }
        }
    }
}

/// ISO 3166-1 两位码 → 中文。中国香港/中国台湾/中国澳门按规范写成中国的一部分，
/// 不做成独立国家。未收录的用接口返回的英文名兜底。
pub(crate) fn country_name(code: &str, english: &str) -> String {
    let name = match code.trim().to_ascii_uppercase().as_str() {
        "CN" => "中国",
        "HK" => "中国香港",
        "MO" => "中国澳门",
        "TW" => "中国台湾",
        "US" => "美国",
        "JP" => "日本",
        "KR" => "韩国",
        "SG" => "新加坡",
        "MY" => "马来西亚",
        "TH" => "泰国",
        "VN" => "越南",
        "ID" => "印度尼西亚",
        "PH" => "菲律宾",
        "IN" => "印度",
        "PK" => "巴基斯坦",
        "BD" => "孟加拉国",
        "RU" => "俄罗斯",
        "UA" => "乌克兰",
        "GB" => "英国",
        "DE" => "德国",
        "FR" => "法国",
        "NL" => "荷兰",
        "BE" => "比利时",
        "CH" => "瑞士",
        "AT" => "奥地利",
        "IT" => "意大利",
        "ES" => "西班牙",
        "PT" => "葡萄牙",
        "PL" => "波兰",
        "CZ" => "捷克",
        "SE" => "瑞典",
        "NO" => "挪威",
        "FI" => "芬兰",
        "DK" => "丹麦",
        "IE" => "爱尔兰",
        "GR" => "希腊",
        "TR" => "土耳其",
        "IR" => "伊朗",
        "IL" => "以色列",
        "AE" => "阿联酋",
        "SA" => "沙特阿拉伯",
        "EG" => "埃及",
        "NG" => "尼日利亚",
        "ZA" => "南非",
        "CA" => "加拿大",
        "MX" => "墨西哥",
        "BR" => "巴西",
        "AR" => "阿根廷",
        "CL" => "智利",
        "CO" => "哥伦比亚",
        "AU" => "澳大利亚",
        "NZ" => "新西兰",
        "KZ" => "哈萨克斯坦",
        "RO" => "罗马尼亚",
        "HU" => "匈牙利",
        _ => "",
    };
    if !name.is_empty() {
        name.into()
    } else if !english.trim().is_empty() {
        english.trim().chars().take(60).collect()
    } else if !code.trim().is_empty() {
        code.trim().chars().take(8).collect()
    } else {
        "未知地区".into()
    }
}

/// 将中国 IP 归属地接口常见的英文省份、城市名转为中文。
/// 接口已返回中文时原样保留，其他国家/地区不做转换。
pub(crate) fn china_location_name(value: &str, is_city: bool) -> String {
    let value = value.trim();
    let key = value.to_ascii_lowercase();
    let translated = if is_city {
        match key.as_str() {
            "beijing" => Some("北京"),
            "shanghai" => Some("上海"),
            "tianjin" => Some("天津"),
            "chongqing" => Some("重庆"),
            "guangzhou" => Some("广州"),
            "shenzhen" => Some("深圳"),
            "hangzhou" => Some("杭州"),
            "nanjing" => Some("南京"),
            "chengdu" => Some("成都"),
            "wuhan" => Some("武汉"),
            "xian" | "xi'an" | "xi an" => Some("西安"),
            "suzhou" => Some("苏州"),
            "qingdao" => Some("青岛"),
            "dalian" => Some("大连"),
            "xiamen" => Some("厦门"),
            "jinan" => Some("济南"),
            "zhengzhou" => Some("郑州"),
            "changsha" => Some("长沙"),
            "kunming" => Some("昆明"),
            "hefei" => Some("合肥"),
            "fuzhou" => Some("福州"),
            "nanchang" => Some("南昌"),
            "shijiazhuang" => Some("石家庄"),
            "taiyuan" => Some("太原"),
            "haikou" => Some("海口"),
            "sanya" => Some("三亚"),
            "urumqi" | "wulumuqi" => Some("乌鲁木齐"),
            "lhasa" => Some("拉萨"),
            "hong kong" | "hongkong" => Some("香港"),
            "macau" | "macao" => Some("澳门"),
            _ => None,
        }
    } else {
        match key.as_str() {
            "beijing" => Some("北京"),
            "shanghai" => Some("上海"),
            "tianjin" => Some("天津"),
            "chongqing" => Some("重庆"),
            "guangdong" => Some("广东"),
            "jiangsu" => Some("江苏"),
            "zhejiang" => Some("浙江"),
            "sichuan" => Some("四川"),
            "hubei" => Some("湖北"),
            "hunan" => Some("湖南"),
            "fujian" => Some("福建"),
            "jiangxi" => Some("江西"),
            "shandong" => Some("山东"),
            "henan" => Some("河南"),
            "hebei" => Some("河北"),
            "shanxi" => Some("山西"),
            "anhui" => Some("安徽"),
            "liaoning" => Some("辽宁"),
            "jilin" => Some("吉林"),
            "heilongjiang" => Some("黑龙江"),
            "guangxi" | "guangxi zhuang autonomous region" => Some("广西"),
            "yunnan" => Some("云南"),
            "guizhou" => Some("贵州"),
            "shaanxi" => Some("陕西"),
            "gansu" => Some("甘肃"),
            "qinghai" => Some("青海"),
            "hainan" => Some("海南"),
            "xinjiang" | "xinjiang uyghur autonomous region" => Some("新疆"),
            "tibet" | "xizang" | "tibet autonomous region" => Some("西藏"),
            "inner mongolia" | "inner mongolia autonomous region" => Some("内蒙古"),
            "ningxia" | "ningxia hui autonomous region" => Some("宁夏"),
            "hong kong" | "hongkong" => Some("中国香港"),
            "macau" | "macao" => Some("中国澳门"),
            "taiwan" => Some("中国台湾"),
            _ => None,
        }
    };
    translated.unwrap_or(value).to_string()
}

/// 免费接口对文档/保留地址常返回 "-"、unknown 这类占位值，不能当成国家。
fn invalid_country(country: &str) -> bool {
    let s = country.trim();
    s.is_empty()
        || s == "未知地区"
        || s == "-"
        || s.eq_ignore_ascii_case("unknown")
        || s.eq_ignore_ascii_case("private")
}

fn field(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect()
}

/// 解析 ip.sb 的 geoip 响应。
pub(crate) fn parse_ipsb(body: &str, ip: &str, ts: u64) -> Option<Geo> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let country = country_name(&field(&value, "country_code"), &field(&value, "country"));
    let is_china = country == "中国";
    let isp = field(&value, "isp");
    let organization = field(&value, "organization");
    let asn = field(&value, "asn_organization");
    // 无效国家名（部分接口对保留段返回 "-"）不能当成归属地。
    if invalid_country(&country) {
        return None;
    }
    Some(Geo {
        ip: ip.into(),
        country,
        region: if is_china {
            china_location_name(&field(&value, "region"), false)
        } else {
            field(&value, "region")
        },
        city: if is_china {
            china_location_name(&field(&value, "city"), true)
        } else {
            field(&value, "city")
        },
        isp: if isp.is_empty() {
            if organization.is_empty() {
                asn
            } else {
                organization
            }
        } else {
            isp
        },
        source: "ip.sb".into(),
        ts,
    })
}

/// 解析 iplocation.net 的备用响应（只有国家与 ISP，没有省市）。
pub(crate) fn parse_iplocation(body: &str, ip: &str, ts: u64) -> Option<Geo> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    if field(&value, "response_code") != "200" {
        return None;
    }
    let country = country_name(
        &field(&value, "country_code2"),
        &field(&value, "country_name"),
    );
    if invalid_country(&country) {
        return None;
    }
    Some(Geo {
        ip: ip.into(),
        country,
        region: String::new(),
        city: String::new(),
        isp: field(&value, "isp"),
        source: "iplocation.net".into(),
        ts,
    })
}

async fn query(client: reqwest::Client, ip: &str) -> Option<Geo> {
    let ts = crate::visits::now();
    // ip 已经过 IpAddr 解析并重新格式化，只能拼成地址段，不能注入 URL 结构。
    for (url, parser) in [
        (
            format!("https://api.ip.sb/geoip/{ip}"),
            parse_ipsb as fn(&str, &str, u64) -> Option<Geo>,
        ),
        (
            format!("https://api.iplocation.net/?ip={ip}"),
            parse_iplocation as fn(&str, &str, u64) -> Option<Geo>,
        ),
    ] {
        let Ok(response) = client.get(&url).send().await else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        let Ok(text) = response.text().await else {
            continue;
        };
        if let Some(geo) = parser(&text, ip, ts) {
            return Some(geo);
        }
    }
    None
}
