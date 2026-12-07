# 随享项目开发指引

- 应用已更名“随享”，当前系统目录`/Applications/随享.app`为0.1.4；旧用户目录0.1.2已按标识核验并删除。内部identifier `cn.rutang.mac-tunnel`、可执行文件mac-tunnel、数据位置均保持兼容。旧文档安装路径仅作历史，不再代表当前安装产物。
- `scripts/app_bundles.py`在限定目录按Info.plist核验身份、拒绝危险符号链接并去重；安装成功后真正删除构建.app（不是只lsregister注销），避免再次扫描。`python3 scripts/test_app_install.py`有6项回归。首次安装及再次同版本覆盖已验收：仅随享.app和一条LaunchServices注册。直接Tauri打包/--no-install仍可能产生副本，不保证任意手工复制；不能宣称启动台视觉已验收。

本文件用于后续开发快速恢复上下文。更新功能或规划后，请同步维护本文件、README 和验收记录；不要把规划当成已完成功能。

## 项目定位与当前阶段

- 项目目录：`/Users/xuyifei_coco/Documents/tools/mac_tools/ssh_mac_server`。
- macOS 桌面工具，将多个本地目录通过一个 SSH 反向隧道映射到公网；新电脑不依赖本地 Nginx。
- 技术栈：Tauri 2、Vue 3 Composition API + TypeScript、Vite、Rust、系统 OpenSSH，包管理使用 Bun。
- 当前为 **0.1.0 开发预览阶段**：前后端主体已实现并生成 debug `.app`，不是正式发布或完整安全验收版本。
- 用户已批准整体设计与开发，无需再次询问是否开始；涉及新增范围、真实服务器变更或部署仍须获得相应授权。

## 开发前必读

1. 检查 Git 工作区，保留用户已有修改，不动父仓库其他项目。
2. 项目规则存在时先读 `tmp/project.md`。
3. 阅读 `README.md` 和 `acceptance-report.md`，了解实际可用范围及未验证项。
4. 阅读设计 `docs/superpowers/specs/2026-11-24-mac-tunnel-design.md` 和计划 `docs/superpowers/plans/2026-11-24-mac-tunnel.md`。
5. 存在 `.codegraph/` 时，定位、理解代码优先使用 CodeGraph；不要自行重建索引。
6. Vue 开发加载 `vue-best-practices`；界面参考 `ui-ux-pro-max`，保持紧凑蓝灰桌面工具风格、系统字体和清晰状态。

## 当前已实现的主体功能

- 2026-12-07 Windows共享端安全读取（源码完成、原生待验）：secure_fs_windows.rs复用cap-std4.0.3逐个分量句柄相对打开，OPEN_REPARSE_POINT|BACKUP_SEMANTICS、share READ|WRITE不含DELETE，打开后检查reparse/device属性；支持普通/扩展磁盘绝对路径，拒绝UNC/设备/ADS/尾点空格与相对名称~别名，配置根祖先允许系统短名。目录浏览/普通文件/分享创建与读取复用接口，不再Windows全拒绝。新增Windows5项专项及1项跨平台HTTP协议回归，独立scripts/windows-fs-check直接包含生产模块；Windows目标--tests检查0warning，本机Rust180/Bun82及build/typecheck通过。独立Windows sharing checks工作流不发布，已有build流程增加专项。未原生执行Windows测试/安装打包/增版/推送/触发远端工作流；旧Windows501交付阻塞由“缺实现”变为“实现待原生验证”，不可称已验收。详见docs/windows-secure-sharing-acceptance.md。

- 2026-12-05 局域网创建分享（源码完成）：真实RFC1918/IPv6 ULA来源+管理员session可使用现有工作台，仅enabled且allowLan目录；列表、challenge、POST均限制目标，不信转发头，visits/geo仍仅回环。Ego TaskSpace2/p1+p2经192.168.1.105:61308完成登录、带密码/1小时目录分享、无密码单文件、接收访问、清密码/永久有效、撤销及失效页；Rust179/Bun82（729断言）、build/typecheck/fmt通过。fixture完整性true、exit0、临时目录删除、端口关闭、空间finish。未安装增版/操作现有服务/跨设备验收。详见docs/lan-share-management-acceptance.md；旧“LAN管理员一律拒绝”为历史。

- 2026-12-05 公网创建分享403已定位为代理Host丢失：公网 `http://82.156.234.208/my_mac/` 格式探测带公网Origin返回403，无Origin或回环上游Origin返回415；本机20005同源返回415、上游Origin返回403。无登录/无凭据/无创建数据。`read.md`补Host `$http_host`和X-Forwarded-Proto，后端same_site保持；实际服务器修改须授权，尚未执行，不能称已修复线上。详见docs/public-share-403-diagnosis.md。

- 访问日志口径收紧（2026-11-30，待独立审查）：用户要求「不区分内外网，只存外网访问」。`visits.rs` 新增 `is_public_ip()` 复用 `geo::is_public`，在中间件、`VisitLog::record`、`at()` 加载、`prune()` 裁剪四处过滤非公网；`Inner.dirty` 保证旧版写入的 `127.0.0.1`/`192.168.*` 历史行在启动时重写清除。页面移除「来源」筛选、公网/内网徽标与内网提示，`geoCell` 不再有「—」分支，说明改为「仅保存公网访问」。Runtime 接线测试改带公网 `X-Forwarded-For` 并断言本机直连不落盘，新增 2 项 visits 单测。Rust176 串行、Bun82、fmt/check(all-targets)/release build/vue-tsc/build 0 warning；fixture 验证 visits 视图只返回公网 IP，亮/暗/390px 截图核对。**前提**：公网入口必须转发 `X-Forwarded-For`，否则日志恒为空。**未打包安装**。
- 访问日志（2026-11-30，待独立审查）：Web 工作台新增第三个页签，`visits.rs` 中间件挂在 `Runtime::start_with_access` 的路由外层（`Extension(VisitLog)` + `from_fn_with_state`），`visits.jsonl`（600）保留 30 天、上限 2 万条、每 6 小时裁剪；静态资源与 `_health` 不记而 4xx/5xx 全记，`?k=`/`token`/`password` 等参数落盘前脱敏；仅回环来源采信 `X-Forwarded-For`；管理 API 自身请求跳过；GET `X-Suixiang-View: visits`（可选 `X-Suixiang-Kind`）返回列表，只读。Rust166 串行（新增 9 项 visits + 1 项 Runtime 接线）、fmt/check(all-targets) 通过；亮/暗/390px 三种视图截图核对。**未打包安装**。
- IP 归属地（2026-11-30，待独立审查）：新增 `geo.rs`/`geo_tests.rs`；`GeoLookup` 由 `Runtime.geo` 持有，桌面绑定 `app_data_dir/geo.json`（600），只读视图 GET `X-Suixiang-View: geo` + `X-Suixiang-Ips`。**只统计公网单播**：回环/局域网/链路本地/CGNAT/组播保留段由后端 `parse_ips`/`is_public` 与前端 `api.isPublic` 双端过滤，不查询、不外发、不计入失败。主 `api.ip.sb`、备 `api.iplocation.net`，单次 3s/整批 8s 超时，缓存 30 天/5000 条；国家码转中文（HK/MO/TW 按「中国香港/中国澳门/中国台湾」），过滤 `-`/unknown 占位值。日志页新增「归属地」列、公网/内网徽标与来源筛选（**后续已按用户要求移除，见上一条**）、搜索含归属地、`归属地：开/关`（localStorage）与「查询归属地」手动重试。Rust174 串行、Bun82、fmt/check(all-targets)/release build/vue-tsc/build 0 warning；fixture 预置 geo.json + CDP 截图核对亮/暗/390px、筛选 9 公网/5 内网、开关持久化。**前提**：公网服务器 nginx 必须 `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;`；口径收紧后不转发会导致日志恒为空。**未打包安装**。
- 端口映射（2026-11-30，待独立审查）：`{basePath}/_app/{route}/` 反代到 `127.0.0.1:{localPort}`，复用单条 `-R` 与现有 nginx 配置；`Config.apps` 最多20条，目标端口只从配置取（禁止等于 `localPort`、禁止 `_app`/`_share`/`_health` 路由），`validate_edit` 禁止把目录改名为 `_app`。请求剥离 `Authorization` 与 `suixiang_*`/`share_*` Cookie，`Host` 改写为回环、补 `X-Forwarded-*`；响应改写 `Location` 与 `Set-Cookie` Path，状态/头/体流式直通且默认 `no-store`/`nosniff` 不套用；Admin scope 认证 + LAN 开关 + revision 复核；WebSocket 返回501，连不上502脱敏。界面：导航「端口映射」（`AppsPanel.vue` + `utils/appLinks.ts`）支持增删改、启用/局域网开关、打开与复制地址、`check_port` 本机探测，前端预校验冲突并禁用保存；概览启动条件已由「只看目录」改为「目录或端口」。Rust156串行（新增17项）、Bun81、build含typecheck、fmt通过；亮暗主题无头截图核对。分享（Task3）：`PortMapping.accessKey`（24–128位URL安全字符，空=仅管理员）+`expiresAt`；`?k=` 校验后302去掉密钥并下发 `suixiang_app_{id}`（Path=该应用前缀、HttpOnly、SameSite=Lax、https补Secure），常量时间比较，`suixiang_*` 与 `?k=` 转发前剥离；判定顺序为「先票据后管理员」，避免向分享访客抛 Basic 挑战，错误/过期403，未带票据回落管理员；清空密钥即撤销。绝对路径应用若在 nginx 改写公开路径，需同 location 加 `proxy_cookie_path` 与 `proxy_redirect`（已实测），否则子资源403。**未做 `_app` 入口列表、无真机/公网/LAN 验收、未安装增版**；应用需支持子路径部署，否则绝对路径资源404。详见docs/port-mapping-task1.md。

- 紧凑浏览器工作台（2026-11-30）：顶部功能区收敛，风险提示折叠；分享列表前端分页10/20/50、搜索筛选回页、删除夹页及本地YYYY-MM-DD HH:mm时间；文件页分享此目录置于标题。Ego TaskSpace4/p1真实23条记录回环、390亮色/桌面亮暗无横溢出，Bun75/668、Rust138、build/typecheck/fmt/diff通过。空间finish、fixture正常清理，未安装增版；详见docs/compact-browser-workspace-acceptance.md。

- 2026-11-30复制专项：Web分享复制在Clipboard API缺失/拒绝时增加模态输入内兼容copy，仅成功返回才提示成功，失败保留手动复制。Ego空间3/p1真实非安全HTTP无Clipboard API点击→Meta+V粘贴匹配（生产脚本+模拟数据）；Bun72/648、build含typecheck、相关Rust12通过。未安装增版，用户当前0.1.11保留；详见docs/clipboard-copy-fix.md。

- 浏览器分享工作台最终独立复核通过：Task1–4及Task5已执行范围完成，401重登录修复关闭；最终独立重跑Rust138/Bun69（612断言）、typecheck/build/check/examples/fmt/diff通过。Task5精确pending焦点窗口、剪贴板自然拒绝等未覆盖保持；桌面仅mock非原生，Windows501/旧desktop390/原生公网LAN发布阻塞不变。未安装增版，后续“待最终独立审查”为历史。reload重载当前文档，不保证跳回根。详见docs/browser-share-management-acceptance.md。

- 浏览器分享管理Task5（2026-11-30，部分验收完成待最终独立审查）：Task1–4已独立通过含Task4P2。唯一Ego空间2/p1+p2，真实随机回环生产router覆盖fragment登录、目录/文件/当前目录创建、接收者密码/MD图片/HTML、Keep/Set/Clear、搜索撤销删除与原文件、到期时钟及401；发现同URL重登录无新GET，最小reload修复先定向4过1失败后Bun69/612并真实复验。最终Rust138串行/typecheck/build/check/examples/fmt/diff通过。精确pending刷新焦点未捕获，桌面仅mock，原生/公网/跨设备LAN、Windows501/旧desktop390保持。空间finish/三轮fixture exit0/诊断tempdir消失/端口拒连/mockTERM143已清理。0.1.10/.workbuddy保留，无安装增版服务操作；详见docs/browser-share-management-acceptance.md，下方Task4待审/Task5未做为历史。

- Task4独立审查P2修订（最新，待复审）：useAdminAccess运行时严格校验AccessStatus字段/类型/语义，load坏shape不建立submit能力；save仅configured true且合法username/error===null才清密码成功，并同步返回username。失败留输入，unknown error/reject统一固定脱敏文案，不输出任意IPC详情；revision/disposed与finally保留。新增失败回归先6过6失败，修复后定向12/289、完整Bun69/611、typecheck/build/diff通过；无Rust改动未重跑。Task5未做，无浏览器安装增版服务操作，0.1.10/.workbuddy保留。详见Task4报告最新修订；下方64/397为首次交付历史。

- 浏览器分享管理Task4桌面收敛（2026-11-30，源码完成待独立审查）：Task1/2独立通过，Task3焦点P2最终关闭且源码审查通过（最新57Bun322/相关Rust12；完整138为上一轮历史）。桌面导航改“访问保护”，唯一AccessProtectionPanel/useAdminAccess只access_status/set_admin_access，不list_shares；断开App/Mappings/DirectoryBrowser share-target与创建入口，原share组件/IPC/磁盘数据全保留。加载/存储失败阻止提交、失败留密码、成功/离开清密码、pending/revision/disposed保护；不保存草稿或停服务。新增7测试，完整Bun64/397、独立typecheck/build/diff通过；无Rust改动未重跑。Task5浏览器未做，未安装增版或操作20005/SSH，0.1.10不变。见docs/browser-share-management-task4.md；下方Task3待审/Task4未开始为历史。

- Task3 P2残留finally专项修订（最新，待复审）：先新增pending GET时完成/Esc恢复新edit按钮、不手动转移焦点的回归，3过2失败；refresh loading改请求身份{revision}，旧finally仅释放自身且stale不render，新revision可刷新、旧finally不清新loading。焦点5/31、完整Bun57/322、相关Rust web_management12串行/build含typecheck/fmt/diff通过；本轮未重跑Rust全套，上一轮138为历史。未浏览器/Task4/5/安装增版/服务操作，0.1.10不变；见Task3报告最新修订。

- 浏览器分享管理Task3独立审查P2最小修订（2026-11-30，待复审）：编辑成功后台重绘断开opener后，close按原连接触发器→dataset同shareId/action重绘按钮→稳定刷新/禁用时列表标题恢复；不拼不可信CSSselector。撤销删除刷新后再关，revision/disposed避免取消后迟到抢焦点；文件创建原触发器保留。新DOM mock真实disconnect先1过2失败，修复后55Bun/303、138Rust串行/build含typecheck/fmt/diff通过；无浏览器/Task4/5/安装增版服务操作，0.1.10不变。见docs/browser-share-management-task3.md修订节。

- 浏览器分享管理Task3（2026-11-30，源码完成待独立审查）：Task2独立通过136Rust；loopback管理员session-only listing管理壳、根#suixiang-shares普通导航、行/当前目录分享及全局CRUD/search/filter/复制与HTTP手动fallback；nonce内嵌小JS/CSS，Keep秒/DST/本次密码清理/单challenge及迟到保护，管理员原生form只保留精确工作台hash。138Rust串行、52Bun/291/typecheck/build/check/examples/fmt/diff通过，未浏览器不称视觉交互/fragment登录通过。Task4桌面与Task5浏览器未推进，0.1.10不变无安装服务操作；详见docs/browser-share-management-task3.md。下方Task2待审/无UI为历史。

- 浏览器分享管理Task2（2026-11-30，源码待独立审查）：根精确query+专用header API，loopback真peer+admin session only，单次操作/目标/session绑定challenge，复用有界body；AccessStore同一updates锁内f/hash前和persist前复核grant/服务gate，原生改密不能被旧授权排队写绕过，取消supervisor租约排空保留。普通导航约定根#suixiang-shares留Task3实现，不要求点击自造header；无WebUI、不推进Task3/安装/增版。版本0.1.10；准确协议/提交边界/未测见docs/browser-share-management-task2.md，最终测试见acceptance-report。下方Task1“未推进Task2/待审”为历史，Task1已获独立通过。

- 浏览器分享管理Task1（2026-11-30，待独立审查）：AppState-free ShareManagement复用安全目标/AccessStore，原IPC ShareView契约不变；Web DTO无rootPath/hash/session。Runtime关闭admission并等待独立supervisor租约排空后才stop返回/切配置，取消请求不丢阻塞事务；不是仅atomic提交保证。Rust125串行/check/examples/fmt/diff通过；无Web管理协议/UI、不推进Task2、不安装增版，实际版本0.1.10保持。接口/锁序/局限见docs/browser-share-management-task1.md。

- Task4专项复验最新（2026-11-30，待最终独立审查）：唯一Ego TaskSpace1/p1真实随机55592，same-origin认证/重试原生POST非null Origin；admin/share303成功关闭本次Origin403（仅新form替代范围）。错误近字段/原路径前缀query真实下载/受保护MD图片HTML index刷新/scope隔离/改密旧session拒绝新密码/已登录撤销到期/无JS Enter通过，新桌面亮暗390截图。119Rust/Bun46/261/typecheck/build/examples/fmt通过；仅文档，无生产修改、保留0.1.9。空间finish/fixture stop清理详见docs/auth-pages-acceptance.md；429真实等待、错误目标404/txt inline尝试均记录。旧Basic原生兼容/密码管理器pending未测，Windows501/desktop390失败/真实WebView原生公网LAN保持，不可发布。下方未复验/403阻塞为历史。

- Task4 Origin:null 源码核查（2026-11-30，未重新Ego）：Fetch §3.2 明确非CORS非GET/HEAD在no-referrer下将Origin序列化null，原生navigate POST适用；不是文档opaque或Ego异常的证明。保留已有认证/重试页same-origin策略、关闭页/内容no-referrer，后端same_site严格拒绝null不变；本轮尝试的null兼容分支已全部撤销。Rust119/Bun46/261/typecheck/build/examples/fmt/diff通过；真实登录仍待复验，不关闭阻塞，不安装增版/操作现有服务。详见docs/auth-pages-acceptance.md新增规范结论。

- auth-pages Task4最新（2026-11-28，待最终独立审查）：Task1/2/3独立通过；唯一Ego TaskSpace6/p1真实随机回环56705发现原生POST Origin:null使管理员/share正确错误密码均403。no-referrer与Origin严格规则兼容线索，未放宽安全或修改生产认证；成功登录/Cookie隔离/改密旧会话阻塞，不可关闭旧Basic浏览器认证阻塞。认证页桌面/390亮暗/单密码/显示隐藏/历史清密码及匿名撤销到期关闭页通过；公开无密码Markdown图片/HTML index/下载通过不代替认证。118Rust、Bun46/261/typecheck/build/examples/fmt/diff通过；仅扩fixture stdin改密与临时数据，空间finish、服务stop exit0/端口拒连。未安装增版/20005/SSH/用户文件。docs/auth-pages-acceptance.md为最新；Windows501/desktop管理390/原生公网LAN保持。下方Task4未执行/Task3待审为历史。

- 表单认证最新（2026-11-28）：Task2独立复核两P2已关闭，115 Rust基线。Task3已实现auth_page.rs/.css/.js及独立测试，web_auth稳定page seam接蓝灰窄卡片/admin双字段/share仅密码；nonce CSP内置CSS/JS无新公共路径，关闭错误页保留状态码、不反复要求密码。桌面ShareEditor/Management移除share用户名提示，显式Basic CLI仍兼容。Task3待独立审查，Task4 Ego未执行，不宣称亮暗/390px/UI通过；未安装/增版/操作20005或服务器。详见docs/auth-pages-task3.md。下方Task2待复审/未做Task3均为历史。

- 表单认证Task2独立审查2P2修订待复审：成功consume后统一恢复服务端原始target，格式/密码/繁忙/限流重试保留完整query；body前CSRF Cookie gate，每实例16个try读取slot、16KiB、10秒总deadline固定408，超时/超限/取消释放且Argon2前释放。新增admin/share HTTP重试和随机回环TCP慢body等6项测试，不推进Task3。详见docs/auth-pages-task2.md。

- 表单认证Task2已接源码、待独立审查：原资源POST+operation，不新增抢占路径；router每实例Arc<WebAuth>绑定AccessStore，随机namespace Cookie避免跨port覆盖但不隔离同源脚本。管理员双字段/share单密码、CSRF+Origin/FetchMetadata/16KiB提交、303存储原路径query、Cookie逐资源scope/revision/LAN复核，显式Basic不challenge。按用户决定仅分享HTML/HTM恢复inline及index.html优先，其他主动类型仍附件；同源可信HTML借用已登录权限风险明确接受。Task3视觉/Ego未做，详情docs/auth-pages-task2.md；未安装增版/操作现有服务。

- 表单认证Task1独立审查2P2修订：返回路径按RAW dispatcher判scope，再对tail仅解码一次，支持字面百分号/#/?文件名及安全query原样绑定；新增from_config纳入历史_share冲突、base root/health。此前“嵌套编码均拒绝”已被本项取代。用户已明确接受可信同源HTML借用已登录权限风险（非隔离能力）；Cookie跨port同名影响记录给Task2实例namespace，不在本任务解决。未接生产路由，待复审。

- 表单认证新Task1：独立web_sessions内存store/单次CSRF挑战及严格返回路径模型已实现，尚待独立审查；未接生产路由、不改变HTML行为。Cookie同源HTML脚本冒用风险未解决，后续集成不得把HttpOnly/scope校验当作脚本隔离；既有share HTML附件+sandbox及不优先index与用户直接访问期望存在差异，本任务仅记录。

- 最终当前摘要（2026-11-28）：Task1–7独立复核通过；Task8隔离回归与问题记录已经独立审查，部分通过。暗色按钮背景过渡P2已最小修复并独立复核关闭（Bun44/245断言、typecheck/build/diff再次通过）。下方暗色失败/空间阻塞/待复核仅为历史；390px管理页失败、Basic浏览器交互阻塞、Windows501与原生/公网/跨设备LAN未覆盖仍在，源码未安装、不可发布。

- 2026-11-28当前仓库`/Users/xuyifei_coco/Documents/tools/tauri_tools`。Task1–7已独立复核通过；下方“待审/尚无UI/复制未接入/未推进Task8”均为历史。Unix普通/分享已用安全句柄读取，下面旧TOCTOU待办被此项取代；Windows Unsupported/HTTP501仍重大交付阻塞。
- Task8部分回归完成、待最终独立审查：新增临时fixture `src-tauri/examples/share_access_preview.rs`，随机回环、stdin控制、无HTTP管理接口。Rust93/Bun44（245断言）及check/examples/typecheck/build通过。Ego TaskSpace4/p1真实HTTP与外部mock UI分开验收，TaskSpace已finish，fixture正常stop清理，harness已停。Basic交互阻塞；暗色按钮对比度和390px管理页失败，未扩大修复范围。接收者手机列表通过。完整场景/日志/截图见`docs/task8-share-acceptance.md`。未安装增版/操作20005/SSH/用户文件，真实WebView/公网/LAN未验收，不可发布。
- Task8暗色按钮P2专项尝试：Ego列举仅用户空间0，原TaskSpace4已不存在；按限定不新建/不接管，computed与截图复验阻塞。现有controls已定义appearance/主题/禁用/hover，原harness无CSS注入，根因未确认，未猜测修改生产CSS。Bun44/245断言及typecheck/build/diff基线通过；未启动服务。详见Task8专项记录，暗色失败及其他阻塞不变，等待新专项空间授权与独立复核。
- Task8暗色P2授权后修订（待独立复核）：唯一新专项TaskSpace5/p1实际证明背景transition首帧白底而文字已切暗，动画结束正常，非native appearance；controls仅补button transition:none。亮暗普通/禁用/hover、6次立即切换及重载截图通过；禁用为临时DOM样式状态，不是pending IPC。Bun44/245断言/typecheck/build/diff通过。空间finish，外部harness PID91472超时TERM143已消失、5174拒绝连接。前阻塞留历史，Basic/Windows501/390管理失败不变，不是Task8全过；详见专项证据。

- Task7唯一P2修订（待独立复核）：useShareDelivery在LAN查询后及所有public/local直接路径的复制/打开前额外查询一次status，随后读取最新配置并同步重建链接，保留根绑定/渠道/到期撤销及disposed/revision保护。deferred LAN先复现停服务仍复制，再修复；补公网变可达/失败、配置根/源站变化、多IP重选等待、最终IPC失败/取消/离开回归。Bun44项245断言、typecheck/build/diff通过。最多2次status、1次LAN查询，不循环；初选公网后变失败无已查询LAN时拒绝并让用户重试。仅保证最终IPC返回后同步校验至副作用调用，非服务状态原子保证，已发出副作用不能撤回；未推进Task8或改后端/安装/版本/现有服务。

- Task7 时间/分享分发规则（源码实现，待独立审查）：统一shareExpiry替换Task6最小转换，Unix秒/精确Keep、严格本地日期与DST跳时拒绝，实际时区及当时offset展示；shareLinks复用fileLinks可用性，根绑定/启用/服务/撤销/到期校验，已验证公网优先否则真实私网IPv4 LAN、多IP按需选择，本机仅单独打开。HTTP允许但风险提示，前缀编码一次、token原样、文件根307、不附管理员凭据或密码。一次性保存结果单独复制本次create/set密码，下次管理操作/取消/离开清除；实时秒钟使到期按钮更新。新增纯函数及delivery/receipt测试，Bun39项202断言、typecheck/build/diff通过；未重跑Rust（本项无后端改动），未做Task8浏览器/原生/跨设备/公网验收，未安装/增版/操作20005或服务器。下方Task6“复制未接入”为历史阶段。

- Task6唯一P2修订（待独立复核）：修复Rust Result<()>经Tauri返回null时revoke/remove误报失败；mutate改为明确{ok,value}/{ok:false}，void成功仅取ok，管理员/create/update保留原nullable返回契约，revision/pending/disposed保护不变。先改真实null mock复现4项失败，再修复；新增删除null成功与pending/disposed迟到保护，Bun29项118断言/typecheck/build/diff通过。未推进Task7/8、未改后端或操作安装/版本/服务。

- Task6 分享管理 UI（源码待独立审查）：目录映射后新增分享管理，7个原生权限IPC独立提交、不保存Config草稿/不停止服务；管理员设置、已保存enabled映射选择/复用browser原始相对名称、目录/单文件新建编辑与确认撤销/删除。旧目录密码控件移除但配置保留，原直链标管理员认证；HTTP风险/单文件依赖/缺失或损坏认证显式提示。请求revision防迟到、重复提交禁用、失败保留、成功/离开清明文。bun27项99断言/typecheck/build/diff通过；Task7完整时间/链接规则未做，复制链接明确禁用不生成地址；Task8页面验收未做。未改Rust/安装/增版/操作20005或服务器。

- Task5 P2修订（待独立复核）：AccessStore创建/重载将relative作为原始名称，只校验真实路径分量，不再误拒绝字面`%2e`，不引入URL递归解码。新增浏览原始名→create_core→reload→实际随机回环HTTP编码一次访问回归，含`report%2e.txt`/`%2e%2e`单文件及含此名目录根、穿越拒绝/根绑定不变。完整Rust串行93项与check/examples/fmt/diff检查通过；旧Task5的字面`%2e`限制已移除，Windows阻塞及未安装/无Task6范围不变。

- Task5 分享管理 IPC（源码待独立审查）：`access_commands.rs` 注册 access_status/set_admin_access/list_shares/create_share/update_share/revoke_share/delete_share；runtime→配置快照→AccessStore 锁顺序与配置保存串行，std Mutex 不跨 await，安全句柄确定目标类型并复核绑定/退出。权限变更不保存草稿、不 stop 本地或 SSH。错误固定脱敏，ShareView 管理视图保留已知 rootPath 用于绑定核对；6 项新增测试，完整 Rust 串行92项通过。尚无Task6 UI、未安装/原生验收，Windows Unsupported/501仍阻塞。

- Task4 P2复审修订：分享路径严格校验原始百分号转义后仅解码一次，支持`100%.txt`和字面`%20`/`%2e%2e`，不再限制所有含百分号文件；`base_path=/_share`两种分享别名均可访问，普通根/健康/历史映射语义保留。新增2项先失败后通过回归，完整Rust串行86项、examples/fmt/diff检查通过，待独立复审，不推进Task5。

- 独立分享路由Task4（源码，待独立审查）：`share_routes.rs`接`/_share/<token>/`及公网前缀别名，单文件307到编码文件名、目录虚拟根不越级；共用句柄预览/Range/下载，独立share用户名认证，响应前用当前时间复核revision/到期。主动内容及非白名单MIME附件+sandbox，所有分享响应no-store/no-referrer。保留旧`_share`映射普通地址，`config::ensure_share_route_available`供Task5创建前拒绝冲突，配置编辑拒绝新增/修改保留名。新增10项测试，Rust串行84项/examples通过；IPC/UI未实现，Windows安全读取501仍阻塞，未安装/操作现有服务。

- 浏览器共享目录样式（源码，未安装）：`listing.rs/listing.css`服务端统一首页/目录列表，蓝灰系统字体、彩色SVG、类型/大小、目录优先、前缀保留的面包屑/返回、空态、亮暗/手机适配；手机密码标记保留，长名完整换行。files.rs沿用安全筛选与认证/LAN/index优先；列表HTML加CSP/no-store/nosniff，无脚本/CDN。Rust串行37项、bun18项与构建通过；Ego TaskSpace4独立临时fixture验收首页→子目录→返回/Markdown、空态和桌面/390px，无横溢出；已finish/停止测试服务，未替换20005。

- TIFF 兼容（源码，未安装）：`image_preview.rs`通过image(TIFF/PNG)将本地`.tif/.tiff`默认转PNG第一帧；files.rs既有路径/认证/LAN校验后分派，无需改Markdown。raw=1原字节/download=1原图附件保留Range，预览忽略Range/HEAD空正文。16MiB输入、8192宽高/16M像素、128MiB库解码预算（非硬进程上限）、2个并发忙时503，损坏422/超限413，无远程代理/缓存/落盘。Ego独立回环端口只读验证用户ceshi.md的image.tiff正常655×312；20005安装服务未替换。example可显式传只读共享目录参数。

- Markdown 预览（源码，未安装）：`files.rs` 在既有路径/认证/LAN 校验后，将 `.md/.markdown` 默认交给 `markdown.rs` 服务端渲染，样式 `markdown.css`；pulldown-cmark + syntect(default-fancy) + ammonia，无 CDN/脚本。支持标准 Markdown 图片、表格/任务列表/删除线、代码高亮；移除原始 HTML，允许 HTTP/HTTPS 图片，保留相对链接和公网前缀。`?raw=1` 文本、`?download=1` 原文件下载均沿用 ServeFile/Range；预览不按原文件 Range 截取。有界读取2MiB、UTF-8检查；代码块>64KiB降级普通代码。独立 example `markdown_preview` 使用临时目录/随机回环端口，无SSH。Ego图片加载/多色高亮/源码/下载/亮色桌面及390px暗色手机通过，未更新20005当前安装服务，未真实公网验收。

- 新生成 SSH 密钥的 `-C` 注释改为 `suixiang-xyf-key`；已有/导入密钥不改。临时生成密钥测试验证公钥注释通过，需重新构建安装生效。

- 共享工作台优化（源码，未安装）：概览按本地、SSH、公网展示下一步；连接配置先本地，再可选公网与高级设置。目录先选本地路径，地址按本机、局域网、公网区分，共用已保存快照与 `shareBlockReason`/`fileLink`。无变化保存不停止服务；运行中保存配置或密码明确提示会停止共享，完成后可手动重新启动本地服务。相关旧版按钮位置以此条和 README 新章节为准。

- 连接表单修复长密钥select的隐式grid最小宽度：fields标签列minmax(0,1fr)、控件限宽。scroll-region仅纵向auto、不预留空滚动槽，6px安全内边距；输入/select焦点为主题色2px外框+1px偏移，避免裁边。连接表单压缩间距并移除空反馈占位；矮窗口后台运行仍需纵向滚动，禁止一律隐藏。Ego亮暗/长选项/1200×707及1000×700无横溢出、1200×1000无滚动通过；尚未安装原生验收。

- 目录映射本地打开/复制改用系统lan_addresses查询的私网IPv4，单IP直达、多IP按需选择；共用fileLink编码，检查保存配置对应端口/路径/启用/LAN及本地运行状态。LAN复选框与标签8px紧凑排列、说明独立弱化。浏览器模拟IPC验证通过，尚未安装/跨设备验收；概览127.0.0.1入口保持不变。

- 文件浏览弹窗使用Lucide彩色SVG与36px列表行、28px独立“局域网/公网隧道”复制按钮（桌面密集操作取舍）；不常驻地址，仅复制LAN且多网卡时显示选择。`src/utils/fileLinks.ts`封装文件分类和两渠道独立校验/编码，`tests/file-links.test.ts`覆盖。复制失败仅Toast，不堆叠常驻错误。公网需可访问，LAN需目录授权及有效IP，两者都需本地服务启动。

- 目录映射收起行约54px，提供独立目录树dialog，按已保存映射ID懒加载子项、文件复制链接；新组件 `DirectoryBrowser.vue`，后端 `browser.rs`。公网链接需状态“可访问”；未配域名则选择系统私网IPv4。实际跨设备访问尚未验收。
- 每目录 `allowLan` 默认false，旧配置兼容。启用LAN目录存在时监听0.0.0.0，否则127.0.0.1；HTTP以真实TCP来源隔离非回环请求，只能列出和访问允许LAN目录，健康端点不向LAN公开，不信任代理头。修改需保存和重启。

- 左导航：概览、目录映射、连接配置、密钥管理、部署助手、运行日志。
- 一个连接配置承载多个目录映射；可新增、修改、启停和移除映射，移除不删除磁盘资料。
- 本地服务只监听 `127.0.0.1`，可独立启动，不依赖 SSH；`/` 展示启用目录入口，`/docs/` 访问对应目录。
- 上述回环监听为默认策略；开启目录级LAN后的监听与隔离规则见本节开头。
- 同一文件服务也识别带公网基础前缀的地址，如 `/my_mac/docs/`；本地与公网认证规则一致。
- 只读 GET/HEAD、index.html 优先、安全目录列表、文件流式响应与 Range；拒绝点文件、敏感密钥文件、路径穿越和现有符号链接。
- 每目录 HTTP Basic 用户名密码，Argon2id 哈希保存，所有子资源统一认证；密码至少8位，公网必须建议 HTTPS。
- 配置保存到应用数据目录，原子替换、配置文件600；私钥目录700、私钥600；前端不回传真实密码哈希。
- 系统 `ssh-keygen` 生成 Ed25519 或导入无口令私钥，展示公钥及指纹，不上传私钥。
- 部署助手生成公钥追加脚本与 Nginx 片段，仅展示/复制，不自动执行服务器变更；目标低权限账号需预先存在。
- 扫描主机指纹，用户通过独立渠道核对后确认信任，使用应用专用 known_hosts。
- SSH 参数数组执行，独立配置文件、严格主机校验、回环反向转发、心跳与断线退避重连；主机身份校验失败停止重试。
- 本地、SSH进程、公网可达性分别展示；公网探测核对健康端点的应用实例标识，不能把进程存在当公网可用。
- 关闭窗口隐藏到菜单栏；菜单栏提供显示窗口与停止服务退出；可选登录启动，仅启动应用，不自动公开目录。
- 启动时读取系统主题，可手动切换亮暗；未保存修改切换页面有提示。
- 目录映射已有项默认收起、新增自动展开，各项独立展开且收起保留输入；地址、公钥、部署脚本复制成功使用共享2秒浮动轻提示，失败仍保留明确错误。
- 所有操作反馈统一使用 `AppToast.vue` / `useToast.ts`（success 2秒、info 5秒、error手动关闭），不使用顶部长条；预览环境说明保留普通文字，未保存离开确认保留。
- 生成/导入密钥后自动选入当前连接草稿；加载时未选密钥且只有一个可用密钥则默认选择，需保存配置。空密钥选择与不存在密钥给出明确错误，不再将未选择误报为密钥ID非法。
- 密钥管理显示应用托管的私钥/公钥完整路径并支持复制路径，绝不向前端返回私钥内容。
- 应用图标为“文件夹向外连接”图形；侧栏和应用包使用彩色 SVG 生成的 PNG/ICNS，菜单栏使用单独的透明单色模板图标，由 macOS 按菜单栏主题着色。

### 重要运行语义

- macOS Dock点击由RunEvent::Reopen调用show_main_window恢复已有窗口（含隐藏/最小化），不同于第二进程的single-instance回调。仅源码编译及串行Rust26项通过，未安装/原生点击验收；并发全套再次出现既有监听端口重绑AddrInUse，串行全通过，保留未定原因。

- Builder首个插件为tauri-plugin-single-instance（2.5.5），在setup前阻止重复实例；回调及托盘打开复用show_main_window(show/unminimize/set_focus)。应用单实例，不禁止WebView/SSH合法子进程，不扫描/强杀旧版本进程；升级前需正常退出旧实例。macOS Rust26项、bun18项及构建通过；Windows实机多开/隐藏/最小化唤起未验收。

- Windows 子进程统一通过 platform::background_command/background_async_command 设置 CREATE_NO_WINDOW 和默认 stdin null，覆盖 SSH、keygen/keyscan、ipconfig、打开地址 cmd；扫描指纹管道显式覆盖 stdin。SSH 退出记录退出码，远端转发失败提示多设备端口冲突，不自动停止其他设备。macOS Rust26项、bun15项及构建通过；Windows专属两项进程回归接入构建工作流，尚未在Windows执行，不宣称断线根因或原生弹窗验收完成。

- `orphan_ssh.rs`为连接前孤立SSH恢复：macOS sysctl读真实argv，必须完整匹配实际Command（包括专用密钥/known_hosts及全部参数）；同用户且PPID1才TERM，信号前复核身份/argv，最多等5秒；其他父进程报冲突，失败停止连接。Runtime首次spawn前执行，测试假程序跳过。身份取UID/PPID/lstart，不包含易变stat。当前只源码与22项Rust回归，未安装/未真实清理验收，禁止宣称可清理任意端口占用。

- 概览本地入口必须复用openAddress/open_url，禁止仅target=_blank（桌面WebView可能无外部窗口响应）。2026-11-25清理确认的升级前孤立64677后，当前随享自动重连，公网实例匹配；不是新版退出泄漏证据。链接源码修复尚未覆盖安装，原生点击仍待验收。

- 公网健康检查：每次SSH进程启动后约3秒首检，之后检查完成起600秒再检；右上角“验证公网”通过check_public命令向同一隧道任务排队，结果返回前不持有Runtime锁，停止/断线可取消。手动检查完成重置自动期限。界面status轮询、SSH心跳不变；公网显示是上次结果而非持续保障。

- DeploymentPanel确认信任成功后绿色勾选/禁用；失败不变绿，读取或主机/端口改变会清除确认，revision防迟到响应误标新主机。此为面板内反馈，尚未从known_hosts恢复跨页面/重启的可信显示。

- `Runtime::stop_tunnel/stop/connect`现为async，调用必须await；oneshot停止信号由持有Child的任务接收，kill().await回收后join返回，禁止正常路径直接abort隧道任务。退避/健康探测均可取消；本地HTTP取消后await。托盘退出只请求exit，统一ExitRequested先prevent_exit，异步stop成功置exit_ready后再次exit，exiting阻止启动/连接/配置修改。关闭窗口仍隐藏；Drop只尽力发送停止信号，强杀/崩溃不保证。假进程回归覆盖回收、重复连接、退避、健康请求、Drop及监听释放；原生退出与更新安装尚未实测。

- SSH `UserKnownHostsFile` 的值必须按OpenSSH配置语法双引号引用并转义，不能只依赖argv分隔；macOS `Application Support`含空格，否则会误报主机校验失败。保留严格校验。概览通过`src/utils/statusTone.ts`统一异常红/运行与可达绿/连接重连黄/空闲中性，不能用SSH进程绿色替代公网健康验证。

- 桌面布局由`src/desktop-layout.css`约束：窗口根节点不滚动，左导航/右顶栏固定；`workspace-panel`、`scroll-region`、`workspace-heading/footer`定义分区，表单/目录/密钥内部滚动，保存固定底部；脚本限高240px、日志独立滚动。新增面板需保留min-width/min-height:0，禁止长文本撑宽窗口。弹窗仅文件列表滚动。

- 概览未保存时提供“保存并启动本地服务”，串行保存成功后启动；保存失败保留草稿且不启动。阶段文案及防重复提交由`src/composables/useServiceControls.ts`负责，`tests/service-controls.test.ts`覆盖（`bun test`）。服务运行时禁用重复启动，dirty时提供明确会停止服务的保存入口。公网按钮展示未满足条件，本地不依赖服务器/密钥；首次指引分本地与可选公网。

- 默认本地端口 `20005`，服务器转发端口 `18790`，公网前缀 `/my_mac`；服务器和域名默认不预填真实环境。
- 启动本地服务与连接公网隧道是独立按钮，连接隧道前必须启动本地服务。
- 单独断开隧道保留本地服务；停止全部同时停止两者。
- 保存配置或修改密码会停止旧服务，需手动重新启动，当前不是无中断热更新。
- `bun run dev` 仅为浏览器界面预览，无原生后端，操作必须明确报错，不得伪装真实服务成功。

## 代码结构

| 路径 | 职责 |
| --- | --- |
| `src/App.vue` | 应用导航、概览、状态轮询、配置与操作入口 |
| `src/components/ConnectionPanel.vue` | 连接配置、登录启动设置 |
| `src/components/MappingsPanel.vue` | 目录映射、访问保护、地址打开/复制 |
| `src/components/AppToast.vue`、`src/composables/useToast.ts`、`src/composables/useCopyFeedback.ts` | 全局浮动提示、计时及剪贴板反馈 |
| `src/components/KeysPanel.vue` | 密钥生成、导入和公钥展示 |
| `src/components/DeploymentPanel.vue` | 授权/Nginx脚本、主机指纹确认 |
| `src/api.ts`、`src/types.ts` | 原生调用适配和前端类型 |
| `src/styles.css`、`src/controls.css` | 布局主题及系统按钮样式修正 |
| `src-tauri/src/lib.rs` | Tauri命令、应用状态、托盘与窗口生命周期 |
| `src-tauri/src/config.rs` | 配置模型、校验、持久化 |
| `src-tauri/src/files.rs` | 目录路由、认证、安全路径和文件服务 |
| `src-tauri/src/keys.rs` | 系统密钥操作 |
| `src-tauri/src/deployment.rs` | 部署脚本生成 |
| `src-tauri/src/runtime.rs` | 本地服务与SSH进程、重试、状态探测 |
| `src-tauri/tauri.conf.json`、`src-tauri/capabilities/` | 应用与最小权限配置 |

## 后续规划与优先级

### P0：安全与生命周期收尾

- 文件路径当前先检查再交给文件服务打开，存在 TOCTOU 竞态；需改为描述符级安全打开，防止检查后被替换为符号链接导致逃逸。未解决前，仅分享可信且不会被其他进程恶意替换的目录。
- 正常停止/退出等待子进程回收已实现并有假进程回归；继续实测Tauri原生Cmd+Q/托盘/更新安装退出和真实远端端口释放，调查并发测试一次本地端口立即重绑失败（随后全套及5轮runtime回归通过），完善异常退出策略。
- 增加可替换SSH进程驱动，测试首次失败、远端端口占用、退避、主动停止、配置切换、指纹变化及日志脱敏。
- 检查主机指纹扫描/确认与配置切换并发行为，确保不会信任错主机或意外替换既有信任。

### P1：功能与自动化测试完善

- 扩展 HTTP 测试：HEAD、UTF-8/空格、双编码、目录列表转义、隐藏文件、404、密码修改/取消及多目录隔离。
- 支持加密私钥及 ssh-agent 已解锁密钥，不能保存私钥口令。
- 补配置 schemaVersion、迁移、损坏配置恢复及安全导入导出；导出排除私钥、密码哈希和凭据。
- 补字段级错误、加载与禁用状态、系统/亮/暗主题持久化，以及前端独立单元测试。
- 完善部署助手的端口冲突、低权限账号设置和授权撤销说明，兼容旧OpenSSH。

### P2：完整验收与交付

- 原生实测：IPC、目录/密钥选择、真实本地访问、托盘隐藏/恢复/退出、登录启动。
- 经授权使用独立端口及测试目录验证公网、断网恢复、睡眠唤醒，不影响既有服务。
- 完成 release 构建、目标架构说明、图标原生呈现检查、签名/公证和分发流程；没有实际完成不得宣称已签名或可无提示分发。

## 构建与验证命令

- 0.1.4系统安装只读诊断：arm64匹配，codesign/spctl报code has no resources but signature indicates they must be present，仅linker adhoc签名、无资源封装，带Chrome隔离标记。GitHub macOS打ZIP前增加完整bundle临时签名/严格验签、解压回读验签；未远端执行，不等同Developer ID/公证，不擅自清除隔离或修改安装包。

- 仅同步三处版本用 `bun run version:bump`（scripts/bump-version.ts），默认patch+1，支持 `--version X.Y.Z`/`--dry-run`；不打包、不安装、不发布，Cargo.lock由后续Cargo更新。已先增版再本地打包时用package.sh --keep-version避免加两次。

- Windows Release 附件现为 `suixiang_<版本>_windows_x64.zip`，内含原始 NSIS exe，解压后安装，非便携版；上传前 PowerShell 解压回读并校验 SHA-256。仅上传 ZIP，不删除历史 Release 已有 exe；macOS zip不变。Windows归档实测待GitHub runner执行，不把ZIP封装当作损坏根因修复。

- GitHub `.github/workflows/build.yml`：手动 Run workflow 与推送 `v*` 标签均在双平台构建成功后发布 Release（Windows exe/macOS zip），同时保留 artifact。`scripts/release-metadata.ts` 校验三处版本一致与标签匹配，手动以源码版本生成标签，不自动增版；同版本重跑更新附件但不移动已有标签。只有 release job 可写仓库。未配置签名/公证，远端构建发布尚未实测；本地 `bun test tests/release-metadata.test.ts` 回归。

- `scripts/service.sh`：Linux/root非交互准备脚本，参数集中顶部，账号/可选密码/公钥预填后直接运行；禁止填入私钥或提交真实密码。默认mac-tunnel；目标配置标记存在跳过创建，已有账号无标记拒绝接管。无yes确认，无独立--check。Nginx仅输出片段，端到端验证须Mac连接后核对回环及公网健康实例标识。项目开发时不直接在真实服务器执行。`python3 scripts/test_service.py`为本地3项无部署检查，不能替代Linux/OpenSSH7.4验收。

- 安装覆盖固定的 `/Applications/随享.app`，不保留旧版或ZIP备份；仅替换期间临时保留旧包以便失败恢复，成功即删除。禁止在Applications生成备份.app以免Launchpad重复。安装成功撤销并移除debug/release及应用目录内核验身份的重复.app，再注册安装版。此前归档的ZIP不自动清理。

- 本机测试脚本 `scripts/app_install.sh`：默认patch版本+1、release打包并安装到 `/Applications`；支持 `--version X.Y.Z`、`--keep-version`、`--debug`、`--release`、`--no-install`、`--install-dir`、`--open`、`--dry-run`。无系统目录写权限时报错，不自动sudo或回退用户目录；仍扫描旧用户Applications核验去重。
- 版本同步与构建统一由 `scripts/package.sh` 负责（`bun run package` 或直接执行），默认 release 且默认 patch+1；只有显式 `--debug` 才生成 debug 包。安装脚本复用该入口，避免一次操作重复递增版本；同步三处版本，构建失败保留新版本。打包暂存成功后通过应用标识请求旧客户端退出，最多15秒，失败则中止覆盖；成功不保留旧包，不强杀、不清除应用数据、不操作独立手工隧道。客户端退出会中断其托管服务，运行前注意版本变更与目标安装覆盖。

```bash
bun install
bun run tauri dev
bun run build
bun run package
cargo fmt --manifest-path src-tauri/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
./scripts/package.sh --debug
```

- 开发界面：`http://127.0.0.1:1420/`。
- 默认打包产物：`src-tauri/target/release/bundle/macos/随享.app`；显式 `--debug` 时为 `src-tauri/target/debug/bundle/macos/随享.app`。本机架构，未做Developer ID签名/公证。
- Windows `.exe` 不能在 macOS 交叉编译（`ring` 需 MSVC/Windows SDK），使用 `.github/workflows/build.yml` 在 `windows-latest` 构建 NSIS；本地 Windows 可 `bunx tauri build --bundles nsis`。平台差异集中在 `src-tauri/src/platform.rs`，macOS 专属孤立 SSH 检查在其他平台自动跳过。
- 已记录结果：前端类型检查/构建通过；Rust 25项测试通过；Tauri debug打包通过（新默认 release 打包尚未在本轮实测）；Windows 原生编译/运行未实测。
- Ego Lite 已检查目录表单、预览错误反馈、未保存提示、亮暗及1200px无横向溢出；这不等于原生或公网验收。
- 页面回归必须使用 `ego-browser` 技能，先运行 `ego-browser skill`，再使用 `ego-browser nodejs`；同一目标复用TaskSpace，保留截图证据，完成后finish。不得改用Playwright或外部浏览器替代。
- 原生操作、公网连接、断网/睡眠、退出回收、自启动尚未实测。最新结果以 `acceptance-report.md` 为准。

## 现有环境与禁止误操作

- 2026-11-25经用户授权实测新服务器`82.156.234.208:22`，客户端公网源站`http://82.156.234.208`、前缀`/my_mac`、转发18790。OpenResty容器`1Panel-openresty-P5o4`为host网络，配置`/opt/1panel/apps/openresty/openresty/conf/default/00.default.conf`已有代理；备份后仅平滑reload，无内容改动。健康实例匹配、目录与PDF Range通过，未验收HTTPS。曾复现旧应用孤立SSH占18790造成重连等待，已只清理确认的孤立进程；退出回收缺陷未根治，不能泛杀ssh。旧服务器/手工18788仍不可动。

- 用户原有Mac手工隧道仍在使用，**不是本客户端托管实例**：公网 `/xyf_coco_mac/` → 服务器回环 `18788` → Mac回环 `20004`。
- 本机现有Nginx：`/opt/homebrew/etc/nginx/servers/ssh_sui_dao.conf`，分享 `~/Desktop/demo_html/`。
- 现有launchd：`~/Library/LaunchAgents/cn.rutang.xyf-coco-mac-tunnel.plist`。
- 现有私钥：`~/.ssh/xyf_coco_mac_tunnel_ed25519`。不得读取输出、上传、覆盖或默认导入。
- 服务器参考：`211.149.161.30:22000`，低权限隧道用户 `image-tunnel`，公网源站 `https://xyf.rutang.cn`。
- 手机使用云端18787及18789，Mac既有18788；开发默认18790，但真实连接前仍须确认占用及授权。
- 云端OpenSSH 7.4不支持新版PermitListen限制，不可生成假定支持的配置。
- 之前临时root公钥授权已撤销，不能假定仍有root访问权限，不索取或保存root密码。
- 不自动接管、停止或修改现有launchd/Nginx/手机服务；不删共享文件；不复制手机私钥；未经明确授权不执行服务器变更、git push或部署。
