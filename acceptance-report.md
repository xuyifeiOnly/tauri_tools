# Mac Tunnel 开发预览验收记录

日期：2026-11-24。状态：已生成开发包，尚未完成正式验收。

## Windows共享端安全读取（2026-12-07，源码完成、原生待验）

Windows目录浏览、文件读取和分享创建接入安全句柄实现，取消普通Windows目录统一Unsupported/501的分支；仍拒绝reparse point和不支持的路径形式。Windows目标生产模块及专项测试`cargo check --tests`通过、无warning；本机Rust180项串行、Bun82项（729断言）、前端类型检查/构建通过。新增真实HTTP回归覆盖目录树/列表、认证、Range/HEAD、Markdown、单文件与密码目录分享创建/接收/撤销，**该回归本轮在macOS执行**。新增独立不发布Windows工作流及Windows专项测试，尚未远端执行或生成安装包。详见[准确范围、命令及限制](docs/windows-secure-sharing-acceptance.md)。历史“Windows缺实现返回501”以本条为准，不等于Windows原生验收完成。

## 局域网创建分享（2026-12-05）

源码已允许真实私网来源的管理员会话管理已启用、允许局域网的目录分享，保留Origin、单次challenge及提交授权检查。Rust串行179项、Bun82项（729断言）、前端类型检查/构建、Rust格式检查通过。Ego TaskSpace2/p1+p2在本机私网地址完成登录、密码及有效期目录创建、单文件创建、接收访问、编辑清密码/永久有效、撤销及接收失效页验证。隔离fixture退出0、完整性true、临时目录删除、端口关闭，空间已finish。未更新安装、未验证另一台设备；详细范围和截图见[局域网验收](docs/lan-share-management-acceptance.md)。

## 浏览器分享管理 Task5（2026-11-30，部分通过待最终独立审查）

Task1–4已独立通过（含Task4P2）。唯一Ego TaskSpace2/p1+p2、真实生产router随机回环三轮，覆盖管理员fragment登录、三类创建入口、接收者单密码/Markdown图片/HTMLindex及范围、Keep/Set/Clear、搜索筛选撤销删除不删文件、到期disabled、401无POST重放。发现同URL重新登录链接不请求GET，先定向4过1失败，最小reload修复后真实新密码登录回原hash且失败改名未重放。最终Rust138串行、Bun69/612、typecheck/build/check/examples/fmt/diff通过。

精确pending后台GET焦点没稳定捕获；clipboard成功仅浏览器反馈、拒绝回退明确模拟；桌面仅外部Vite mock不算原生IPC。TaskSpace已finish，fixture三次exit0、两轮诊断tempdir消失/integrity true，所有测试端口拒连，mockTERM143/PID消失。详见[完整矩阵/截图/局限/清理](docs/browser-share-management-acceptance.md)。0.1.10不变、.workbuddy及既有修改保留，无安装增版/20005/SSH用户文件操作。Windows501/旧desktop390/真实WebView原生公网LAN未覆盖仍保留，不可发布；下方Task4待审与Task5未做均为历史。

## 浏览器分享管理 Task4 P2修订（最新，待独立复审）

运行时校验AccessStatus三个字段的类型和配置/用户名/error语义；坏load不建立提交能力，正常未配置可设置，error拒提交。save仅合法configured=true/error=null成功，返回username同步表单；坏shape/错误/未配置结果失败留密码，不success，pending正常释放。未知IPC error/reject使用固定脱敏反馈，status也不保留任意error详情；revision/disposed覆盖所有处理分支。

测试先 **6过/6失败、106断言**，修复后 **定向12过/289断言、完整Bun69过/611断言**；独立typecheck/build/diff通过。覆盖null/{}错类型/缺字段/非法username/矛盾状态/error、未配置初设/返回新用户名、secret异常不泄露、迟到错误不更新。无Rust改动未重跑。Task4待复审，Task5未做，无浏览器/原生验收，0.1.10不变；无安装增版提交推送/20005/服务器用户文件操作，保留.workbuddy及所有既有修改。下方64/397等是首次交付历史。详见Task4报告。

## 浏览器分享管理 Task4（2026-11-30，源码完成待独立审查）

Task1/2独立通过；Task3最终焦点P2关闭且源码审查通过，最新基线57Bun/322、相关Rust12，完整138为历史全套结果。桌面“访问保护”接唯一管理员维护面板，专用useAdminAccess仅调用access_status/set_admin_access，不加载分享；App/Mappings/DirectoryBrowser创建入口和share-target事件闭合，旧组件/IPC/数据全部保留。

TDD新增测试先因缺useAdminAccess模块失败（0过/1失败/1导入错误）；实现后7项75断言，覆盖状态独立读取、配置/存储失败、成功失败/重复pending、校验、dispose清明文/迟到不通知或修改、导航源码集成及非分享功能保留。完整 **Bun64 passed/397断言**，独立typecheck、build和diff通过。无Rust改动，未重跑Rust；此前138/12不算本轮结果。保存认证不调用save_config/stop，不从草稿生成新链接。仅文字引导至浏览器，不增加外部打开按钮。

没有浏览器/原生交互或亮暗/390px验收，不以源码集成测试代替UI验证；Task5未做。旧全局desktop390问题、Windows501、原生/公网/跨设备LAN未覆盖保持，不宣称可发布。无安装/增版/commit/push、20005/SSH服务器或用户文件操作，实际版本0.1.10不变。详见[Task4报告](docs/browser-share-management-task4.md)，下方Task3待审/Task4未推进均为历史。

## 浏览器分享管理 Task3（2026-11-30，源码完成待独立审查）

最新P2残留修订待复审：旧refresh finally无条件render仍会断开完成/Esc刚恢复的edit按钮。新增不手动转移焦点的pending GET回归先3过2失败；loading现按request身份/revision持有，stale finally不render、不清新请求loading，同revision互斥、新revision可重新刷新。最新完整Bun **57/322断言**、焦点模块 **5/31**、相关Rust web_management **12串行通过（126 filtered）**、build含typecheck/fmt/diff通过；本轮未跑Rust全套，上轮138不是本轮结果。不浏览器、不推进Task4/5，详见Task3最新修订节。

独立审查P2修订待复审：结果弹窗背景刷新断开opener后的焦点恢复，现按原连接触发器/同shareId同action重绘按钮/稳定刷新入口（禁用则列表标题）处理；撤销删除刷新后再关闭，用户取消后的迟到刷新不抢焦点。DOM mock真实disconnect先 **1 passed/2 failed**，修复后完整 **55 Bun passed/303 assertions、138 Rust串行 passed/0 failed**，build（含typecheck）、fmt/diff通过；细节见Task3修订节。未浏览器，不推进Task4/5或其他范围。

Task2已独立通过136Rust基线。本项仅WebUI：真实loopback管理员session才有listing壳，Basic/LAN/接收者不提升；普通根hash导航和原生登录不改，目录index原样执行，父行可分享；nonce CSS/JS、精确Task2协议、单challenge、取消/disposed迟到保护、ASCII头、严格日期/DST/Keep秒、成功本次密码及HTTP手动复制回退。细节/文件/局限见[Task3交接](docs/browser-share-management-task3.md)。

完整Rust串行 **138 passed/0 failed**，Bun **52 passed/291 assertions**，typecheck/build、cargo check、check --examples、fmt --check和git diff --check通过。管理员原生form仅保留精确工作台hash已mock测试，真实浏览器仍未测。不启动浏览器/常驻fixture，不称视觉/焦点/390亮暗/登录fragment通过；Task4桌面入口未移、Task5统一浏览器验收未做。现有Windows501、原生/公网/跨设备LAN等阻塞保持，不可发布。未commit/push/install/增版、20005/SSH服务器用户文件操作，实际0.1.10与已有工作区/.workbuddy保留。下方Task2待审/不推进Task3为历史。

## 浏览器分享管理 Task2（2026-11-30，源码待独立审查）

Task1已获独立通过，本轮仅Task2后端协议/权限/回归；无Web管理UI、桌面入口未移动、不推进Task3。根精确query+唯一专用header才分派API，普通导航约定根#suixiang-shares（Task3实现renderer），不抢占历史mapping/普通query。真实loopback peer+管理员session only，分享A/B/Basic不提升，带管理员Cookie的LAN仍403，不信代理头。管理挑战绑定操作/目标/session/revision/独立Cookie，单次消费，不接受登录challenge。复用16KiB/10秒/16读取slot及same_site，null与跨站拒绝。

AccessStore Web facade保留同一state/updates；串行锁内f/hash前与persist前检查admin session时间/revision及generation gate，原生set_admin同锁。改密先提交则旧grant排队拒绝；Web先完成最终授权检查则持锁提交先于改密。最终检查与后续磁盘syscall/墙钟/close不是原子，关闭仍等待全部supervisor租约排空；不能把响应隐藏当撤销。真实HTTP排队与原生改密、事务中session到期、取消close排空、持久化失败不改内存/磁盘已有明确回归。

最终：**136 Rust passed，0 failed**（125基线+11项Task2组合测试），`cargo check`、`cargo check --examples`、`cargo fmt -- --check`、`git diff --check`通过。未接UI的workspace_url、默认router与markdown example的既有生命周期dead_code警告保留。无前端修改，不运行Bun；无浏览器验收。测试真实随机回环生产router登录→CSRF→CRUD/KeepSetClear/expiry/原token/字面%#?读取，session A/B/真实登录challenge替用/操作目标篡改/重放/缺重Cookie/重复JSON/null跨站/body超大慢body/取消/16slots，LAN伪造代理头、别名base=/_share及历史mapping/query/HTMLindex/HEAD/Range/raw兼容。临时tempdir/测试listener随测试stop或进程退出回收，没有常驻fixture。

准确请求/响应/状态码、浏览器导航与登录返回约定、模块和提交局限详见[Task2交接](docs/browser-share-management-task2.md)。fragment登录后实际浏览器保留、WebUI/移动亮暗/原生WebView/公网与跨设备LAN尚未验收，Windows501等原阻塞保持；可信HTML可借管理员写权限风险已接受，不宣称隔离或可发布。未commit/push/install/增版/操作20005、SSH服务器或用户文件，实际版本0.1.10不变，保留全部既有工作区及.workbuddy。下方Task1“待审/Task2未开始”为历史。

## 浏览器分享管理 Task1（2026-11-30，待独立审查）

仅共享核心及生命周期：AppState-free ShareManagement、同一AccessStore Arc、安全句柄判定、无disk/hash/session的WebShareView，原IPC类型不变。stop先关闭admission再等待独立管理supervisor全部租约排空，涵盖调用方取消后仍在运行的AccessStore事务；已进入事务允许提交但stop必须等待，不声称atomic检查阻止所有关闭中提交。实际配置保存与退出stop交错、重复/取消关闭、root retarget、持久化失败等6项新增测试；完整Rust串行125通过，check/check examples/fmt/diff通过（预期未接Web接口dead_code与example警告保留）。无前端修改/Bun/浏览器验收；未推进Task2、没有WebUI或HTTP管理协议、未安装增版/操作20005服务器用户文件，实际版本0.1.10保持。详细接口、锁序、未覆盖见[Task1报告](docs/browser-share-management-task1.md)，等待独立审查，不宣称可发布。

## 表单认证 Task4专项复验（2026-11-30，待最终独立审查）

唯一Ego TaskSpace1/p1真实随机55592服务复验：same-origin认证/重试页发出的原生POST Origin非null，管理员/share登录303成功，本次Origin403阻塞在新form替代范围关闭。错误格式/密码近字段、完整前缀路径/query与真实Markdown下载、受保护目录/图片/HTML index/刷新、admin/share/A/B隔离、旧session改密拒绝及新密码、已登录撤销/到期关闭、无JS Enter通过；桌面亮暗及390认证/近字段错误新截图留证。真实429等待后再成功，错误目标404和txt inline下载超时均如实记录，不放宽安全或假报。完整119Rust/Bun46/261、typecheck/build/examples/fmt通过，无生产源码/版本0.1.9更改。finish keep[]/stdin stop回收证据及未覆盖见[最新报告](docs/auth-pages-acceptance.md)。旧Basic原生兼容、密码管理器/pending、Windows501、desktop390、真实WebView/原生公网LAN未覆盖保持，不可发布；下方403失败及未复验是历史。

## 表单认证 Task4（2026-11-28，部分通过，待最终独立审查）

2026-11-30源码核查：Fetch §3.2 的非CORS非GET/HEAD规则解释no-referrer下原生POST的Origin:null；保留已有表单same-origin修订，不放宽后端null拒绝。最终Rust119、Bun46/261、examples/fmt/typecheck/build/diff通过；没有重新Ego，浏览器登录阻塞仍未关闭。详见Task4报告中的规范依据及泄露边界。

Task1/2/3已独立通过。唯一Ego TaskSpace6/p1、真实Rust临时目录随机56705服务发现：管理员和分享原生POST均携带Origin:null，正确/错误密码全部403。页面no-referrer与严格Origin规则存在兼容冲突线索，未绕过校验或猜测修改安全策略；认证成功、Cookie隔离/刷新/改密等阻塞。认证页桌面/390亮暗、单密码DOM、显示隐藏/局部Tab焦点、历史返回清密码、匿名撤销到期关闭页通过；无JS真实Enter也403。公开无密码分享Markdown图片/HTML index脚本/下载通过，不能替代认证通过。

完整Rust串行118、Bun46/261断言、check examples/fmt/typecheck/build/diff通过；只扩展隔离example，不改生产认证/版本/安装。已finish keep[]，stdin stop退出0、临时目录清理/端口拒连确认。完整失败复现、截图绝对路径、逐项矩阵与未覆盖见[Task4验收](docs/auth-pages-acceptance.md)。不能关闭旧浏览器认证阻塞，不是全过或可发布；Windows501/desktop390/原生/公网/LAN保持。下方Task4未执行/Task3待审为历史。

## 表单认证 Task3（2026-11-28，源码待独立审查）

Task2 独立复核两项 P2 已关闭，115 Rust 基线。Task3 新增服务端认证页面及渐进增强，管理员双字段/share仅密码、关闭错误页统一视觉但保持状态码；nonce CSP/escaping/无密码回显、原生无JS表单及脚本DOM mock回归。完整结果及接口见[Task3记录](docs/auth-pages-task3.md)。下方Task2待复审与未推进Task3是历史，不能覆盖最新状态。

最终完整Rust串行118项通过，cargo check/examples/fmt与git diff检查通过（markdown_preview既有dead_code警告保留）；Bun46项261断言、独立typecheck、build通过。新增3项Rust renderer回归与2项脚本DOM mock测试；先缺模块E0583失败后实现。

**Task4 未执行**：无浏览器、截图或视觉验收，不能以测试/构建替代390px、亮暗、密码管理器/真实导航行为验证。未commit/push/install/增版，未操作现有20005/SSH/用户共享文件；Windows501及既有其他交付阻塞不变。

## 表单认证Task2（2026-11-28，源码待独立审查）

独立审查2P2已修订、待复审：consume后统一使用服务端原始完整target生成所有重试challenge，格式400/错误401/繁忙503/限流429均保留query编码；新增admin/share随机回环HTTP格式错误→正确重试303回归。body读前缺CSRF Cookie403/重复400；每实例16个try permit无排队、16KiB、整个读取10秒总deadline、固定408，超时/超限/取消释放且Argon2前释放。新增6项测试（先失败后实现），含真实随机回环TCP不完整body立即403/超时408，测试私有期限40ms。未改Runtime/Argon2取消语义，未推进Task3；详情Task2记录。

修订后完整Rust串行115项通过；cargo check --examples、fmt --check、git diff --check通过，markdown_preview仅既有dead_code警告。原无Cookie POST的2项预期从415改为更早403；有Cookie的类型415/oversize413测试保留。无浏览器/UI验收或安装操作，等待独立复核。

已实现web_auth生产集成及最小表单；先注册模块执行测试以E0583失败，再实现。新增6项模型/真实随机回环HTTP测试，完整Rust串行109项通过、check examples通过（仅markdown example既有dead_code警告）。具体范围、接口、HTML同源风险及Task3交接见[Task2记录](docs/auth-pages-task2.md)。未浏览器验证，不能称UI通过；未安装/增版/操作20005、用户文件或服务器。旧Basic challenge/分享HTML下载预期已按批准方案调整，保留其他主动类型附件、路径/LAN/句柄安全测试；任务等待独立审查，不推进Task3。

## 表单认证新Task1（2026-11-28，待独立审查）

独立审查2P2修订：新增3项回归先运行全部失败，再修复RAW namespace/token分派与tail单次解码，保留安全query；旧“保守拒绝嵌套百分号编码”限制及将%252e%252e当穿越的断言已取代。from_config复刻dispatcher冲突/root/health优先级；真实HTTP测试使用临时文件和内部deliver，不启动监听。用户已明确接受可信同源HTML借用已登录权限风险，后续不再以此要求另行确认；不误称隔离。跨port Cookie同名影响记录给Task2实例namespace。本次不接路由、不改变HTML行为，等待复审。

修订后完整Rust串行103项通过（Task1共10项），cargo check、check --examples、fmt --check、git diff --check通过。未接生产的store仍有预期dead_code警告，example既有警告保留。spec末尾已将“主动内容不可执行”矛盾验收改为保留用户HTML/index兼容、记录同源风险，保留主代理新增用户决策原文。

仅实现web_sessions内存store及return-path校验，未接生产路由/不改变HTML；测试先以E0583缺模块失败再实现。会话/挑战32字节OS随机，8小时/10分钟，各4096上限及并发原子操作；scope/revision/撤销/expiry复核，返回地址绑定配置别名和精确share token。Rust串行100项通过（新增7项），cargo check/check --examples、fmt --check及git diff --check通过；未接生产路由的新模块有预期dead_code警告，example保留既有警告。返回地址保守拒绝嵌套百分号编码（含字面百分号文件名登录返回，不改变实际资源读取）。未安装/增版/改服务器或20005，未做浏览器验证。同源HTML Cookie冒用风险留Task2安全评估，现有分享HTML附件+sandbox与用户直接访问期望的差异未修改。

## 最新结论：Task8（2026-11-28，已独立审查，部分通过）

Task1–7已通过独立复核，源码未安装。Task8新增隔离fixture，Rust93/Bun44（245断言）及check/examples/typecheck/build通过；真实HTTP18项断言通过。Ego唯一TaskSpace4/p1验证真实HTTP目录/Markdown图片/单文件/撤销到期和外部mock管理点击流程，两类证据严格分开。

**部分通过，不是全项验收**：暗色按钮P2已最小修复并独立复核关闭；390px管理布局仍失败，Basic浏览器输入仍阻塞（ERR_INVALID_AUTH_CREDENTIALS）。Windows Unsupported/HTTP501仍重大交付阻塞。TaskSpace已finish，测试服务清理，未操作20005/原生应用/SSH/用户文件。完整URL/视口/场景矩阵/绝对截图目录/测试日志/清理与剩余限制见[Task8详细验收](docs/task8-share-acceptance.md)。

下方保留历史阶段记录，其中待审/尚无UI/复制禁用/未推进Task8及safe_path旧风险均以当前结论为准；Unix已使用安全句柄，不以历史记录误判当前实现。真实WebView/公网/跨设备LAN未覆盖，不宣称可发布。

暗色按钮P2专项复验（2026-11-28）阻塞：完整读取Ego skill后列举仅用户空间0，原TaskSpace4不可恢复；未擅自新建或接管。源码已有appearance/主题/禁用/hover声明，原harness不注入CSS，但无法取得实际computed/native绘制证据，根因未确认，未猜测修改生产代码。现有Bun44项245断言、typecheck/build/diff基线通过；无新截图、未启动服务。详细尝试与后续授权条件见Task8专项记录；原暗色失败、Basic阻塞、390px管理失败及Windows501均保留，待独立复核。

## 历史已验证

### Task8 暗色按钮P2后续授权修订（已独立复核关闭）

在用户明确授权后仅新建TaskSpace5/p1继续：实际computed与动画keyframes证实全局background过渡使切暗首帧底白而字已浅，动画结束正确，appearance已none，非native绘制问题。controls.css仅补button transition:none；light/dark enabled/disabled/hover（disabled临时DOM状态）、6次切换立即断言及重载截图通过。Bun44项245断言、typecheck/build/diff通过，无Rust改动。TaskSpace已finish；harness PID91472期限TERM143退出，PID消失/5174拒绝连接确认。绝对证据目录及截图/computed/范围详见Task8专项记录。旧失败/阻塞保留历史；Basic、Windows501、390px管理失败及原生/公网/LAN未覆盖不变，不宣称Task8全过或发布。

### 时间与分享链接 Task7（2026-11-28，源码待独立审查）

- 唯一P2修订（待独立复核）：新增deferred lan_addresses回归，先执行得到1项失败，明确旧实现服务已停止仍复制LAN地址；改useShareDelivery为初始status→按需LAN查询→最终status→读取最新config并同步重建/校验→复制或打开。所有渠道含直接public/local、多网卡选择均走最终status；任一IPC失败、取消/disposed/revision变化均不执行副作用。
- 新增5项回归（含参数循环）覆盖LAN等待中停服务、公网变可达、映射根/停用/LAN权限/源站变更，初选公网后验证失败、本机打开前停服务、最终status失败、多网卡选择的最终等待中取消/离开，以及最终status等待中根绑定/源站/撤销/到期变化；既有公网命令次数断言明确更新为两次status而非放宽。Bun全套44项245断言、独立typecheck、build、git diff --check通过。
- 精确边界：每次操作最多2次status和1次lan_addresses，无额外重试循环；最终改选LAN但初选公网未查网卡时拒绝本次操作，用户可重新点击查询LAN。最终status返回后读取当前配置，并无额外await地校验到副作用调用；不保证后端状态与剪贴板/系统打开原子一致，副作用发出后不能撤回。无后端修改，未重跑Rust，未推进Task8、未浏览器/原生验收或操作现有服务。

- 新增shareExpiry/shareLinks纯规则、useShareDelivery网络分发/多LAN选择生命周期、useShareReceipt一次性成功结果；接ShareEditor/ShareManagementPanel，App传已保存配置及实时状态。替换useShareDraft最小expiryForForm为统一实现，保留兼容导出和PasswordChange keep/clear/{set}契约。
- 两组新测试先运行：0通过、2缺模块错误/失败；实现后Bun全套39项202断言、typecheck、build、git diff --check通过。时间覆盖Unix秒、精确Keep、默认week、永不过期、严格格式/非法日期/过去拒绝，受控TZ子进程验证UTC、America/New_York DST gap拒绝及重复时刻实际UTC-04:00展示，不依赖宿主时区。
- 链接覆盖Unicode/百分号前缀一次编码、token根不二次编码、HTTP允许warning、不嵌凭据、私网IPv4严格筛选/去重、多LAN显式选择/选择后重新查询有效性、配置公网不可达fallback LAN、撤销/到期边界/映射停用移除根变化/停服务拒绝、本机打开不复制回环。delivery测试覆盖取消/离开迟到IPC不复制、复制失败报错和公网可用不查网卡。UI秒钟每秒更新到期状态（代码接入，未目视验收）。
- 成功创建/重设密码通过一次性结果区单独复制，表单成功卸载清空；keep/clear不提供旧密码，下一管理操作/取消/离开清空receipt，管理员密码不进入URL或receipt。复用useCopyFeedback/Toast，剪贴板异常不显示成功；无真实密码持久化。
- 未改后端/依赖/版本，未重跑已独立复核的93项Rust；未执行Task8浏览器/真实WebView IPC/原生/公网或跨设备LAN验收，不以构建当作UI通过。Windows安全读取Unsupported/501限制保留。未commit/push/install/增版、未操作20005/既有应用/服务器；下面Task6未接复制的描述仅为历史记录。

### 分享管理 UI Task6（2026-11-28，源码待独立审查）

- 唯一P2修订（待独立复核）：Rust revoke/delete Result<()>经Tauri返回null，旧mutate以null为失败哨兵，导致列表虽变更却返回false、Panel不显示成功Toast。将成功mock从undefined改真实null，补返回true与实际列表变化断言，先运行10项得6通过/4失败；随后mutate改discriminated union `{ok:true,value:T}|{ok:false}`，revoke/remove只取ok，setAdmin/create/update对外维持payload/null语义。检查Panel两个void成功路径均以boolean触发原Toast，无须改后端或Panel。
- 补删除null成功及void请求pending/disposed迟到保护；失败false保留列表/错误，既有刷新revision防覆盖回归仍通过。最终Bun全套29项118断言、typecheck、build、diff检查通过。未浏览器/原生验收，不宣称Toast目视通过；未推进Task7/8或改计划完成状态，未改Rust/依赖/版本/服务。

- 新增accessTypes、useShareManagement、useShareDraft、ShareManagementPanel、ShareEditor、ShareTargetPicker；修改App/MappingsPanel/DirectoryBrowser。类型逐字段核对Rust serde：TargetKind=file/directory，PasswordChange=keep/clear/{set:string}，binding保留mappingId/rootPath/relative/kind，七个命令参数不猜测。
- tests/share-management.test.ts先执行得缺失useShareManagement模块失败，再实现；新增9项测试覆盖失败保留表单/列表/密码，重复提交，迟到刷新（包括变更前刷新），撤销禁用复制，删除记录，成功/离开清明文，7个IPC命令参数、编辑密码三态、原始百分号目标及最小到期转换。
- bun test：27项通过、99断言；bun run typecheck及bun run build通过；git diff --check通过。未改Rust，未重跑后端93项（上任务已独立复核）；无新增依赖。旧设计/计划2026-11-24路径在当前仓库不存在，使用当前2026-11-28批准spec/plan。
- **未完成/交接：** Task7完整shareExpiry/shareLinks API和时区/DST/网络规则、实际链接/密码复制未实现；复制链接显式禁用，避免生成错误地址。Task6只有有测试的最小表单适配器，Task7应替换其expiryForForm而非平行实现。Task8未执行Ego页面/真实IPC/原生/公网验收，不以构建代替页面验证；Windows安全句柄Unsupported/501仍阻塞。未commit/push/install/增版、未操作20005或服务器。

### 分享管理 IPC Task5（2026-11-28，源码待独立审查）

- 新增 `src-tauri/src/access_commands.rs` 和 `access_commands_tests.rs`，`lib.rs` 注册7个命令；直接调用相同核心测试，无需真实 Tauri IPC。先执行筛选命令得到 E0583/缺失核心函数失败，再实现；新增6项测试，完整 Rust 串行92项通过。
- 覆盖未配置/损坏store状态、管理员设置、文件/目录类型由安全句柄判定、已保存启用映射绑定、绝对/穿越/符号链接/前端伪造kind和root拒绝、literal百分号不解码、错误不回显敏感输入、退出及保留名冲突、两种配置保存并发排序。运行中的随机回环服务上创建/编辑/改期/改密/清密/撤销/删除不停止服务；失败持久化后列表/管理员状态不变，原配置与config.json未被隐式保存。
- 明确锁顺序 runtime协调→短配置快照→AccessStore，无std Mutex跨await；只协调，不调用stop，不操作SSH。ShareView沿用既定管理端绑定rootPath（load_config已有同等可见性），不含密码哈希；底层错误统一脱敏。现有browser相对名称契约可直接复用，无需改browser。
- P2修订（待独立复核）：移除 `validate_binding` 对原始相对名称 `%2e` 的误拒绝，创建/重载仍共用实际分量校验，绝不递归URL解码。新增 `literal_percent2e_browser_create_reload_and_http_once_encoded`，先复现创建失败，再修复通过；覆盖浏览返回的 `report%2e.txt`、`%2e%2e`、`ordinary%20.txt` 和 `folder%2e%2e` 目录根，create_core→落盘重载→实际随机回环HTTP单次编码访问、单文件重定向、目录虚拟根及编码穿越不逃逸、根绑定变化拒绝。原Task1误把字面编码名认穿越的用例改为实际 `.`/`..`，其余真实穿越/绝对/反斜线/NUL断言保留。完整Rust串行93项、cargo check、examples check、fmt check、diff check通过；example仍有既有dead_code警告。
- 未做Task6 UI、浏览器/真实原生IPC/真实SSH/公网或Windows验收；Windows安全读取Unsupported/501仍阻塞。未commit/push/install/增版、未操作20005/现有应用/服务器；新增HTTP测试监听随机回环端口，已正常停止。

### 独立分享路由 Task4（2026-11-28，源码待独立审查）

- P2复审修订：新增`percent_names_decode_once_and_malformed_escapes_are_denied`和`share_named_base_prefix_preserves_both_aliases_root_and_health`，先实测2项失败（百分号资源404、无前缀分享401），修复后12项分享测试通过，完整Rust串行86项、examples/fmt/diff检查通过。覆盖`100%.txt`单文件307后读取、目录字面`%20`/`%2e%2e`、畸形转义拒绝、双编码不逃逸、Markdown相对百分号资源，以及`base_path=/_share`两别名授权、普通根认证、回环健康/LAN拒绝及旧映射管理员访问。此前“含%文件名不支持”的限制已移除；未推进Task5，待独立复审。

- 新增`share_routes.rs/share_routes_tests.rs`，files分派独立分享认证，listing提供虚拟根导航；抽取句柄级文件预览/原始/附件响应，未复制普通认证或重新打开绝对文件路径。
- 先运行2项新测试均失败：单文件根返回503而非307，目录列表未出现目标资源；实现后新增10项均通过，完整Rust串行84项通过，examples check通过（有Task5尚未接入所致dead_code警告）。
- 自动化覆盖中文/空格/#、别名、兄弟隔离/返回上级/穿越/双编码/反斜线/符号链接，GET/HEAD/Range/Markdown/TIFF/raw/download、HTML/SVG/XML/JS/未知MIME附件+sandbox、no-store/no-referrer、未知/过期/撤销404，密码固定share及管理员隔离、运行中/哈希期间撤销改密改期、fresh clock到期边界、mapping ID/root/停用/删除及LAN不提升。
- 保留旧`_share`映射可运行；配置编辑验证已接保存；Task5须调用`config::ensure_share_route_available`拒绝创建冲突分享。未做Task5 IPC/UI、浏览器/原生/公网验收；Windows安全读取501仍为已知阻塞。未commit/push/install/增版、未启动独立服务或操作20005/服务器。

### 共享目录方案A（2026-11-26，源码未安装）

- 新增`src-tauri/src/listing.rs`、`listing.css`，共享首页/文件列表统一紧凑蓝灰样式；彩色SVG类型图标、类型与大小、目录优先、面包屑/返回上级、访问保护与空态。内置CSS无CDN/脚本；不展示磁盘路径、不修改共享文件。手机隐藏类型列但保留密码标记；长文件名完整换行。
- Rust串行37项通过（新增排序/转义/大小及HTTP导航/前缀/编码/空态/隐藏文件/权限/HEAD/index回归），bun18项63断言、前端类型检查与构建通过。
- Ego Lite TaskSpace4/p1，独立临时fixture `http://127.0.0.1:51275/my_mac/`：点击首页→docs→images→返回→Markdown通过；中文含&空目录进入与返回首页通过。桌面1200×707亮暗及390×844暗色列表/亮色首页目视检查；手机scrollWidth=innerWidth=390，长名无横溢出，密码标记可见，Tab可聚焦链接。
- 证据目录`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/`：`share-home-light.png`、`share-files-light.png`、`share-files-dark.png`、`share-files-mobile.png`、`share-empty-mobile.png`、`share-home-mobile.png`。导航后设备模拟会重置，最终手机首页已重新设390px并核对。TaskSpace已finish，测试服务PID77413已SIGINT正常停止。
- 未覆盖：浏览器原生密码弹窗、真实公网/跨设备LAN、Windows实机、当前20005安装服务；权限与index由HTTP回归覆盖，不宣称原生/公网验收。未打包安装、增版、推送或服务器变更；既有safe_path TOCTOU仍未解决。

### TIFF 图片自动转换（2026-11-26，源码）

- 原问题：实际`ceshi.md`引用`./images/image.tiff`，原服务200/image-tiff，但Chromium无法解码、naturalWidth=0；非路径错误。
- 新增image_preview.rs及image TIFF/PNG依赖，默认本地TIFF返回PNG第一帧，原图/Markdown不变；raw/download保留原字节及Range。路径/认证/LAN检查先于转换，受输入/尺寸/解码预算/并发限制；不代理远程图片。解码内存预算为库的尽力限制，非硬进程内存隔离；原有safe_path TOCTOU未解决。
- Rust串行35项通过（新增4项，覆盖PNG解码尺寸、损坏/文件与尺寸上限、繁忙503、原图及Range、HEAD、编码路径/前缀、401/LAN/符号链接）；bun18项63断言及类型检查/构建通过。
- Ego Lite TaskSpace3/p1，独立`http://127.0.0.1:55073/my_mac/docs/ceshi%2Emd`，显式只读使用`/Users/xuyifei_coco/Documents/ssh_container`：图片成功655×312，响应image/png；无前缀`/docs/ceshi.md`也加载成功。1200×707截图`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/markdown-tiff-fixed.png`已目视检查；TaskSpace已finish，独立服务已SIGINT优雅停止，未改用户文件。
- 当前20005/已安装应用未更新；真实公网/跨设备LAN、多页/各类专业TIFF色彩及Windows实机未验收。不改版本、不安装、不推送，保留用户同期版本/托盘图标等修改。

- 菜单栏图标修正（2026-11-26）：针对顶部蓝色小方块，新增 64×64 透明单色 `tray-template.png` 和 SVG 源稿，托盘改用该资源并设置 `icon_as_template(true)`。Tauri macOS 实现将其按 18pt 高显示，系统可在深色菜单栏绘为白色；`cargo check --manifest-path src-tauri/Cargo.toml` 通过，PNG 角点透明度为 0。尚未安装新包、未在 macOS 菜单栏实际截图验收。

### Markdown 默认阅读预览（2026-11-26，源码）

- `.md/.markdown` 原链接默认服务端渲染，图片、代码高亮、表格/任务列表/删除线；内置 pulldown-cmark/syntect/ammonia，无 CDN 或客户端脚本。查看源码及下载原文件不改变磁盘内容。UTF-8/2MiB 预览上限，单代码块64KiB高亮上限，原始HTML移除，危险协议清洗，预览专用CSP。
- Rust串行31项全通过（新增5项Markdown/HTTP测试，覆盖编码/大小写路径、本地及公网前缀、相对图片、HEAD、预览忽略Range、下载Range、raw、认证拒绝、LAN拒绝、路径穿越、超限/非UTF-8及危险内容）。`cargo check --examples`、`cargo fmt`、`bun test`18项63断言、`bun run build`及`git diff --check`通过。
- Ego Lite TaskSpace **1** / p1，独立example服务 `http://127.0.0.1:57985/my_mac/docs/测试.md`，临时目录/随机回环端口，无SSH。页面标题、图片实际自然宽720、相对含空格图片在公网前缀下加载通过；Rust/JavaScript多色高亮通过；点击源码显示纯文本、点击下载得到`测试.md`且failure=null。桌面1200×707亮色、390×844暗色截图检查通过；手机scrollWidth=390，长代码仅块内滚动，图片328px，表格/禁用勾选任务列表正常。
- 截图位于 `/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/`：`markdown-light.png`、`markdown-dark-mobile.png`、`markdown-table-mobile.png`；下载证据`markdown-downloaded.md`。TaskSpace已finish，独立测试服务已Ctrl+C停止。
- 未覆盖：当前安装应用/20005实际共享目录未更新，未读取或修改用户共享文件；真实公网、跨设备LAN、远程图片网络加载、密码弹窗下图片加载未做浏览器实测（既有HTTP认证测试覆盖子资源要求认证）。未安装、未签名/公证、未推送部署。原始HTML图片不支持，需标准Markdown图片语法。现有safe_path TOCTOU风险未由本次解决。

### 0.1.4 macOS 下载包签名无效（2026-11-26）

- 只读实测`/Applications/随享.app`为0.1.4/arm64，与本机arm64匹配；codesign verify及spctl均失败：`code has no resources but signature indicates they must be present`。签名显示adhoc/linker-signed、Info.plist未绑定、Sealed Resources=none，存在Chrome quarantine标记。不能仅归因于ZIP或泛称未公证。
- GitHub macOS归档前新增完整bundle临时签名和严格验证，ZIP解压回读后再次严格验证；不是Developer ID签名/公证，仍可能被Gatekeeper拒绝。工作流尚未远端执行，当前安装包未修改、未移除隔离标记、未启动。

### 系统 Applications 统一安装（2026-11-26）

- 用户授权后核验两份应用identifier及版本：删除`~/Applications/随享.app`旧0.1.2并注销注册，保留并重新注册`/Applications/随享.app`0.1.4。处理前未检测到客户端主进程，不操作应用数据、密钥或共享目录。
- app_install.sh默认安装目录改为/Applications，保留--install-dir及用户旧目录去重扫描；Bash语法、6项安装安全回归、--dry-run --keep-version通过，预览目标/Applications/随享.app，无实际打包/覆盖安装。启动台视觉刷新未验收，不重置Launchpad或重启Dock。

### macOS Dock 恢复窗口（2026-11-26，源码）

- 补充macOS `RunEvent::Reopen`调用show_main_window，对Dock重新打开恢复隐藏/最小化窗口并聚焦；不新建窗口或重启共享。此前仅处理托盘打开与单实例第二进程，缺少此事件。
- 编译通过；并发Rust全套25通过/1失败，既有stop_releases_local_listener_before_returning出现AddrInUse；串行重跑26项全通过，未修改该测试掩盖问题。cargo fmt及diff检查通过。未安装或原生Dock点击验收，不宣称已复现/彻底解决用户所有打不开场景。

### 应用单实例与已有窗口唤起（2026-11-26，源码）

- 新增官方tauri-plugin-single-instance并作为Builder第一个插件注册，重复启动时唤起已有窗口，不再初始化第二套配置、托盘、运行时；show_main_window统一show/unminimize/set_focus并供托盘复用。
- `cargo test`26项、`bun test`18项63条断言、`bun run build`类型检查/构建通过，cargo fmt完成；Cargo.lock保留原有版本修改并新增插件依赖。
- 未执行原生重复启动/并发启动/隐藏或最小化唤起、Windows安装与退出重启验收。未打包安装或操作当前实例；旧版本已启动的多实例不会自动回收，首次升级须正常退出旧实例。WebView与SSH合法子进程不属于重复客户端。

- 2026-11-26：新生成密钥注释改为 `suixiang-xyf-key`；`cargo test --manifest-path src-tauri/Cargo.toml keys::tests::generated_key_can_be_used_for_deployment` 通过，断言生成公钥的注释并验证部署兼容。未修改已有密钥，未打包安装。

### 独立 TypeScript 版本同步脚本（2026-11-26）

- 新增 `scripts/bump-version.ts` / `bun run version:bump`：默认patch+1，支持显式稳定版、预览、跨工作目录路径解析。先校验三处再写入，保持其余格式与依赖；写入失败尝试恢复本次已写文件。不打包安装或发布，Cargo.lock留待Cargo更新。
- `bun test`18项63条断言、`bun run build`类型检查/构建、`git diff --check`通过；真实仓库仅执行dry-run，输出0.1.2→0.1.3，未修改实际版本。未执行打包、安装或远端发布。

### Windows 安装包 ZIP 分发（2026-11-26，源码）

- Windows NSIS 构建后使用 PowerShell Compress-Archive 生成 `suixiang_<版本>_windows_x64.zip`，内含唯一原始 exe；自动解压回读验证文件数量/名称与 SHA-256，再上传 artifact。Release 只上传 ZIP，检查双平台 ZIP 均存在；macOS 打包不变。
- 本地验证：工作流 YAML 解析、ZIP 上传配置/校验步骤静态检查、`git diff --check` 通过；`bun test`15项55条断言、`bun run build`类型检查及构建通过。未在本机执行Windows PowerShell归档步骤。
- 不自动删除已有 Release 的历史 exe，不改版本，不推送或实际发布。ZIP 是安装程序包装而非便携版，也不能据此宣称已修复此前“损坏”问题。Windows归档和安装仍需GitHub runner/实机验收。

### Windows SSH 控制台弹出与退出诊断（2026-11-26，源码）

- 确认原 SSH 启动未设置 Windows 无控制台标志；统一后台命令构造器设置 CREATE_NO_WINDOW、stdin null，覆盖异步 SSH/指纹扫描、同步密钥及 Windows 网络/打开地址工具。保留 stderr 捕获、严格主机校验、心跳和退避，不改真实服务器或现有隧道。
- 退出日志增加进程退出码；远端端口绑定失败提示其他设备/旧隧道可能占用，不自动杀其他设备。截图不能确认实际断线原因，仍需 Windows 日志。
- macOS `cargo test` 26项通过（新增退出255/远端转发失败日志回归）；`bun test`15项通过；`bun run build`类型检查与构建通过；cargo fmt完成。
- Windows 专属两项测试覆盖 CREATE_NO_WINDOW 下无控制台、stderr及异步退出码，已接入 GitHub Windows 构建 job，但本轮未执行Windows测试/打包/安装或真实SSH连接，不能宣称Windows稳定性已验收。无UI改动，未进行页面回归；未推送、发布或安装。

### 手动工作流发布 Release（2026-11-25，源码）

- 保留当前双平台构建矩阵，新增 prepare 校验三处源码版本及标签；手动运行使用 `vX.Y.Z`，两个平台成功后发布 Windows exe 和 macOS zip，保留 artifact。
- 发布 job 独占 `contents: write`；新建标签指定本轮 commit；同版本重跑更新附件，不移动已有标签。未配置签名/公证，不增加平台或架构。
- 本地验证：`bun test` 15 项、55 条断言通过（含发布元数据 4 项）；`bun run build` 类型检查及构建通过；元数据命令输出版本 0.1.2/标签 v0.1.2；Ruby YAML 解析及 release 依赖/无手动触发限制检查、`git diff --check` 通过。本轮不推送、不触发远端工作流，不代表 GitHub 双平台构建或 Release 发布已实测。

### Windows 跨平台构建支持（2026-11-25，源码）

- 新增 `src-tauri/src/platform.rs` 集中封装平台差异：SSH/ssh-keygen/ssh-keyscan 路径（Windows 优先 `System32\OpenSSH`，回退 PATH）、`open_url`（macOS `open` / Linux `xdg-open` / Windows `cmd /C start`）、`set_private_file`/`set_private_dir`（unix 设 600/700，Windows 忽略）、`lan_addresses`（macOS `ifconfig` / Linux `ip` / Windows `ipconfig`）、`ssh_config_null`（`/dev/null` vs `NUL`）。
- `lib.rs`、`config.rs`、`keys.rs`、`runtime.rs`、`browser.rs`、`orphan_ssh.rs` 改为调用平台层；macOS 专属的孤立 SSH 检查用 `cfg!(target_os = "macos")` 限定，其他平台跳过，避免 Windows 连接被“不支持”错误阻断。unix 专属测试（`/bin/kill`、`/bin/sleep`、`PermissionsExt`、符号链接）按 `cfg(unix)` 隔离。
- `tauri.conf.json` 的 `bundle.targets` 改为 `all`，图标增加 `icons/icon.ico`（由 `tauri icon` 生成后仅保留 ico）。新增 `.github/workflows/build.yml`：`windows-latest` 构建 NSIS 安装包、`macos-latest` 构建 `.app` 并打包为 zip，统一发布至 Release（详见上文“手动工作流发布 Release”）。
- 验证：`cargo check`/`cargo test`（macOS）25 项通过；`bun run build` 类型检查与构建通过；`bun test` 11 项通过；工作流 YAML 通过 `YAML.load_file` 校验。
- 未覆盖：Windows 原生编译/运行未在本机验证（macOS 无法交叉编译 `ring`），需 GitHub Actions 或 Windows 机器实测；Windows 下 OpenSSH 路径、托盘、自启动、局域网访问均未实测。

### 打包默认 release 与自动递增版本（2026-11-25，源码）

- 新增 `scripts/package.sh` 作为统一打包入口：默认 release、默认 patch 版本 +1；`--debug` 才生成 debug 包；保留 `--version X.Y.Z`、`--bump major|minor|patch`、`--keep-version`、`--dry-run`。版本同步 `package.json`、`src-tauri/tauri.conf.json`、`src-tauri/Cargo.toml`，只替换顶层 version 唯一匹配，不误改依赖版本。
- `scripts/app_install.sh` 默认改为 release 并新增 `--debug`，版本同步与构建委托给 `scripts/package.sh`，避免一次操作重复递增版本；保留 stop/check、暂存、原子替换、bundle cleanup、`--no-install` 行为。`package.json` 新增 `package` 脚本（`bun run package`）。
- 验证：`bash -n scripts/package.sh`、`bash -n scripts/app_install.sh` 通过；`--dry-run` 默认显示 release 且版本 0.1.2→0.1.3 不写文件；`--debug`/`--keep-version`/`--bump minor`(0.2.0)/`--version 0.3.0`/非法 `--bump` 语义正确；临时副本验证真实写入三处版本一致且依赖版本不变。`python3 scripts/test_app_install.py` 6 项、`python3 scripts/test_service.py` 3 项通过。
- 未覆盖：真实 release 打包、安装覆盖、原生启动；未修改服务器或现有隧道。

### 共享工作台优化（2026-11-25，未安装）

- `bun run build` 和 `bun test` 通过（11 项）；Rust 23 项通过。新增测试确认相同配置不停止隔离的本地服务、不写盘，实际修改会停止服务并持久化；链接测试覆盖本机回环、目录未保存和公网未验证。
- Ego Lite，`http://127.0.0.1:1420/`，TaskSpace 12/p1，无原生后端。亮色 1000×700：概览主操作与三阶段状态在首屏；目录新增后路径在首位、保存栏固定且无横向溢出。暗色 1200×800：连接配置、高级设置展开与固定保存栏正常，无横向溢出。实际点击验证无修改禁用保存、新目录地址提示先保存、预览保存报错且保留草稿。
- 截图位于 `/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/`：`suixiang-overview-1000.png`、`suixiang-mapping-1000.png`、`suixiang-settings-dark.png`。未执行真实保存密码、外部浏览器打开、原生界面、现有隧道或公网；没有覆盖安装。

### 连接表单溢出与输入焦点（2026-11-25，未安装）

- 表单标签显式minmax(0,1fr)单列、select限宽，避免长密钥指纹撑宽隐式网格；滚动区域仅纵向auto、取消stable空槽，内边距6px。输入/select统一2px主题色outline及1px偏移，不再被边界裁切。连接表单缩减纵向间距、移除空状态段落、分隔线使用主题token。
- Ego Lite TaskSpace10/p1，真实无后端预览`http://127.0.0.1:1420/`，实际点击连接配置、输入焦点、下拉、切换暗色、滚动：注入仅DOM测试长选项后仍无横向溢出。1200×707区域clientWidth/scrollWidth均861；焦点框完整，左侧6px余量。1200×1000区域clientHeight/scrollHeight均629，无横纵滚动。1000×700区域宽度均688、根宽1000；滚动后后台运行可见且window.scrollY为0。较矮窗口真实内容溢出时保留纵向滚动，不能称所有尺寸都无需滚动。
- 截图已查看：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/connection-focus-fixed.png`、同目录`connection-no-overflow.png`、`connection-focus-dark.png`。TaskSpace已finish，测试DOM数据未持久化。
- `bun test`10项42条断言、`bun run build`类型检查及构建通过。未验证原生WebView/macOS常驻滚动条设置、真实密钥选择/保存、自启动；未安装、未停止共享或修改服务器。

### 目录映射电脑IP与LAN设置样式（2026-11-25，未安装）

- 本地打开与复制统一使用电脑私网IPv4，每次查询系统接口；单IP直接执行、多IP按需选择。复用fileLink处理目录编码，不回退127.0.0.1。检查目录启用/LAN授权、保存配置中的端口/目录路径及路由一致、本地运行状态；公网逻辑不变。
- LAN选项改为紧凑左对齐，复选框16px、与文字相隔8px，12px辅助说明紧跟并允许换行。
- `bun test`10项42条断言通过，包含目录根链接和特殊字符路由/自定义端口；`bun run build`类型检查及构建通过。
- Ego Lite TaskSpace9/p1、1200×707，临时`http://127.0.0.1:1420/lan-mapping-fixture.html`明确模拟IPC及剪贴板：点击本地打开/复制得到相同`http://192.168.1.20:20005/test_page/`；多IP选择后复制`http://10.0.0.20:20005/test_page/`；未授权、未保存、服务未运行、无IP错误反馈均通过。实测标签间距8px、无横向溢出，亮暗布局截图已检查。测试页已删除、TaskSpace已finish。
- 截图：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/mapping-lan-light.png`、同目录`mapping-lan-dark.png`。暗色宿主按钮浅底现象仍在，不标记原生暗色按钮验收通过。
- 未覆盖：真实IPC/系统剪贴板/外部浏览器、多网卡实际可达性、防火墙与跨设备访问。未打包安装、未重启当前服务、未修改服务器。

### 连接前孤立SSH检查（2026-11-25，未安装）

- 新orphan_ssh模块使用sysctl真实argv完整匹配应用SSH命令，限定同用户/PPID1，发送TERM前复核UID/PPID/lstart及argv，5秒等待；其他客户端管理的连接报冲突，核验失败不建立新连接。非模糊ps文本匹配，不批量杀SSH，不接管不同配置/远端未知连接。Runtime先回收当前任务，再执行一次检查。
- Rust22项通过：新增完整argv（含空格路径）、所有参数改变拒绝、其他用户/活跃父进程保护、当前进程sysctl真实argv读取。前端10项与类型检查/构建通过。
- 本轮未停止真实连接、未调用真实孤立SSH清理、未模拟PID复用/TERM失败及远端释放，也未覆盖安装；sysctl/ps复核降低误杀风险，但核验与信号之间仍有极短竞态窗口，不宣称原子身份绑定。与本地入口修复均待安装后验收。

### 升级后重连等待与概览入口（2026-11-25）

- 现场确认本地20005入口HTTP200。升级前旧SSH PID64677 PPID1仍占18790，当前随享PID92492；仅对已核对完整主机/端口/密钥路径/转发参数的64677发送TERM。当前客户端自动创建95734（PPID92492），公网健康HTTP200且正文匹配本地实例。未修改Nginx或其他SSH。
- 概览入口原为普通target=_blank，未调用系统open_url；源码改用现有openAddress并展示失败Toast。前端10项测试、类型检查及构建通过；未进行本轮Ego点击/原生外部浏览器验收，不宣称UI端到端通过。
- 链接修复尚未安装，以免未经确认再次中断已恢复的公网；本次事实不证明新版退出遗留，发现的PID64677是升级前旧进程。新版正常退出回收仍待真实验证。

### 随享改名与重复安装（2026-11-25）

- productName、窗口标题、侧栏、菜单栏、共享页与安装包改为随享；HTTP Basic realm使用ASCII Suixiang避免非法头。保留原identifier、二进制名与数据目录，不迁移或读取输出密钥/密码。
- 新增app_bundles.py，限定安装目录、~/Applications、/Applications和项目debug/release打包目录按标识核验；错目标和危险符号链接拒绝处理。安装后真正移除重复包并只注册目标，非仅注销，清理失败报错。临时替换使用.bundle而非.app。
- 首次0.1.2安装已复制新版但清理遇到lsregister -10814（未注册的新构建包）而中止；已补“注册后再注销”兼容与单元测试，不吞掉其他错误。随后--keep-version安装成功，再次完整构建/覆盖安装成功。实际旧Mac Tunnel安装包、旧debug/release以及新debug构建副本均清除。
- 最终限定目录扫描仅`/Users/xuyifei_coco/Applications/随享.app`，LaunchServices dump仅一条identifier cn.rutang.mac-tunnel，名称随享、版本0.1.2。客户端保持退出，不自动启动共享，不更改服务器/手工隧道。
- 安装安全回归6项、服务脚本3项、bun10项、类型检查/构建通过；Rust19项通过，cargo fmt完成。未进行Ego页面或启动台视觉验收、原生启动/共享回归、登录启动迁移；系统注册唯一不等同图标刷新实测。直接Tauri构建/--no-install及其他位置手工复制不属安装后去重保证。

### 手动公网验证与10分钟自动检查（2026-11-25）

- 右上角新增“验证公网”，等待时显示“正在验证…”并禁用；结果用Toast反馈并刷新状态。本地未启动或SSH进程未运行时禁用。后端同一SSH任务串行探测，每次进程启动约3秒首检，后续完成起600秒自动检查；手动检查重置期限，不改变SSH心跳或前端status刷新。
- Rust19项测试通过，新增手动检查无需等待10分钟、自动检查等待截止时间/未连接拒绝请求。bun test10项、类型检查和构建通过。
- Ego Lite TaskSpace8/p1，`http://127.0.0.1:1420/public-check-fixture.html`模拟IPC：实际点击按钮、观察验证中禁用、完成成功/失败提示和公网状态刷新通过；未连接禁用及真实IPC未在本轮浏览器验证。截图：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/public-check-pending.png`、`public-check-failed.png`。临时页已移除，不修改真实服务。
- 未安装、未重启客户端、未更改服务器；未实际等待10分钟或进行真实公网手动验收。两次检查间显示上次结果，不能宣称持续可达。

### 主机信任按钮反馈（2026-11-25）

- DeploymentPanel仅trust_host成功后显示绿色勾选“已确认信任”、禁用重复点击；读取及主机/端口变化清除确认，异步revision避免旧响应变绿。失败允许重试。未增加持久化可信状态查询，离开页面/重启后不恢复绿色。
- Ego Lite TaskSpace 7 / p1，临时`http://127.0.0.1:1420/trust-fixture.html`模拟IPC：实际点击读取/确认后文字、禁用和绿色通过；重新读取清除、模拟失败不误标绿、修改主机清空通过。亮暗截图保存在`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/trust-confirmed-light.png`及`trust-confirmed-dark.png`。暗色宿主禁用按钮底色偏浅仍存在，未宣称原生视觉验收。测试页已移除，未修改真实known_hosts。
- bun test 10项通过、前端类型检查/构建通过；未覆盖原生IPC真实保存、跨页面恢复和安装，未停止当前隧道。

### SSH生命周期清理（2026-11-25，源码修复）

- `Runtime`正常停止不再只abort：oneshot通知持有Child的任务，显式kill/wait后join；重复连接先等待旧进程回收，退避和健康请求可中断，读取stderr任务停止并等待。停止本地服务取消任务后等待完成。
- Tauri托盘退出、Cmd+Q/系统正常退出统一ExitRequested入口；清理成功后允许第二次exit，退出期间禁止启动/连接/配置修改。窗口关闭保持隐藏。Drop发送停止信号兜底；SIGKILL/崩溃不作清理承诺，不扫描或泛杀历史SSH。
- 新测试先确认旧接口不支持await/测试驱动而编译失败，再实现。`cargo check`通过；最终Rust17项通过（新增6项：真实假进程PID消失、重复连接先回收、退避取消、挂起健康请求可停止、Drop通知、监听端口释放）；runtime测试额外连续5轮通过。一次并发全套中端口立即重绑测试报AddrInUse，单项、随后全套及5轮均未复现，原因未定，保留记录不宣称压力稳定性。
- `bun test`10项通过；`bun run build`类型检查及构建通过。没有UI变更，未进行浏览器回归。
- 未覆盖安装、未停止当前公网/手工隧道、未修改服务器。原生托盘/Cmd+Q/安装脚本请求退出及真实远端端口释放仍需安装新版后验收；当前运行旧安装不自动获得修复。强制退出/崩溃、网络断开远端释放延迟不保证。

### 真实公网连接排障（2026-11-25）

- 用户授权排查重连等待、验证公网及必要时修改Nginx。新服务器`82.156.234.208:22`公钥认证成功；Mac孤立旧SSH PID 61817（PPID 1）占用远端18790，当前应用重复绑定失败。核对完整目标/转发参数后仅向该孤立进程发送SIGTERM；原有旧服务器18788手工隧道PID 1674保留。
- OpenResty容器`1Panel-openresty-P5o4`使用host网络。`/opt/1panel/apps/openresty/openresty/conf/default/00.default.conf`已含`/my_mac/`到`127.0.0.1:18790`的保留路径代理，但运行配置未生效，公网404。未改文件内容；先备份为同目录`00.default.conf.bak-20261125-134541`，`nginx -t`通过后`nginx -s reload`平滑重载。重连间隙短暂502，应用自动重连后恢复。
- 当前SSH PID 64677的父进程为已安装客户端PID 62541；远端18790正常监听。公网`http://82.156.234.208/my_mac/_health`返回200，实例标识与本地完全一致。公网PDF Range读取返回206及正确Content-Range、PDF文件头。
- Ego Lite TaskSpace 6 / p1：真实打开`http://82.156.234.208/my_mac/`并点击“测试目录”，目录列表显示PDF及子目录，通过。截图：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/public-tunnel-directory.png`。非模拟数据。未对公网文件执行写入或删除。
- 未覆盖：客户端原生状态文字确认、长期稳定、断网/睡眠恢复、HTTPS、其他目录/全部页面资源。当前HTTP传输未加密；不在此协议下建议发送Basic密码。旧SSH退出遗留为已复现生命周期缺陷，尚未修改代码根治；此次只清理确认的旧进程。

### SSH主机文件路径与状态配色（2026-11-25）

- 定位到`UserKnownHostsFile`未经OpenSSH配置语法引用，`Application Support`被拆为多个文件路径。修复为双引号引用并转义反斜杠/引号，拒绝换行、回车、NUL和无效UTF-8；保留StrictHostKeyChecking=yes，不替换已信任指纹。
- 系统SSH对比握手（禁用登录认证、无-R转发）：原参数读不到指纹文件，引用路径后能匹配已信任服务器主机公钥。此验证不证明账号公钥登录、隧道或公网成功；未修改服务器/Nginx。
- `bun test`10项通过，`bun run build`类型检查和构建通过；`cargo test --manifest-path src-tauri/Cargo.toml`11项通过，新增路径引用/转义/换行拒绝测试。
- Ego Lite TaskSpace 5 / p1，`http://127.0.0.1:1420/status-fixture.html`临时模拟IPC页：通过异常红色、本地运行绿色、暗色SSH进程与公网可访问绿色的用户可见检查；模拟页已删除。截图在`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/`：`status-error-light.png`、`status-error-dark.png`、`status-running-dark.png`。仅配色验收，不代表真实服务已连接。
- 未打包安装，未验证修复后原生SSH连接、公钥登录及真实公网访问；旧安装仍可能报同一错误。

### 固定框架与分区滚动（2026-11-25）

- 新增`src/desktop-layout.css`：窗口根节点不滚动，左导航/右顶栏固定；连接表单、目录和密钥列表独立滚动并固定主要操作，脚本限高240px、日志独立滚动。目录弹窗改为flex高度约束，仅文件列表滚动。
- `bun test`9项、`bun run build`类型检查和构建通过。
- Ego Lite：`http://127.0.0.1:1420/`，TaskSpace 4 / p1，真实预览1200×707。通过：滚轮滚动连接表单202px时window.scrollY、导航/顶栏top仍为0，保存footer位置不变；Home/End聚焦表单后可看到后台运行末尾；保存仍报明确无原生后端错误；新增6个目录后列表滚动1176px而导航/顶栏不动、保存仍可见，亮暗切换及截图检查。
- 临时`/scroll-fixture.html`明确标注模拟IPC/密钥/日志/部署，测试后已删除。通过：8个长指纹/路径密钥列表不撑宽；长脚本内部滚动676px而外内容scrollTop仍0；300行日志滚动980px时框架不动。1000×700根scrollWidth/scrollHeight正好1000/700，连接表单滚动159px时保存底部651px仍可见；1200×800暗色连接截图通过布局检查。未执行真实生成密钥、部署或读取私钥。
- 截图：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/scroll-connection-1000.png`、`scroll-connection-dark-1200.png`、`scroll-mappings-dark.png`（后两者与前者同目录）。宿主浏览器暗色按钮浅填色已知现象保留，不将原生主题呈现标为通过。
- 未覆盖：原生WebView实际窗口缩放/触控板、文件弹窗高度边界专项、系统总是显示滚动条设置、低于最小1000×700窗口。没有打包安装、停止服务或操作公网。

### 文件浏览紧凑改版（2026-11-25）

- 彩色Lucide文件类型图标、36px行、28px复制按钮，移除常驻地址栏；每文件独立LAN/公网复制，多网卡点击后再选。保留目录授权、已保存校验和公网可达性要求。
- `bun test`：9项通过（新增3项含分类、双通道独立性、路径编码及禁用/未启动/未授权/无IP/无源站/公网不可达校验）；`bun run build`类型检查与构建通过。
- Ego Lite：TaskSpace 3 / p1，1200×707，`http://127.0.0.1:1420/`真实预览新增目录并打开浏览弹窗，原生后端缺失错误明确展示，通过。未操作磁盘或真实网络。
- 同一TaskSpace中临时`/browser-fixture.html`明确标注模拟数据及模拟IPC/剪贴板，已移除测试页。通过：目录展开/收起、键盘选择多网卡IP、单网卡直接复制、公网独立复制中文/#编码、不可达公网报错后LAN仍可复制、关闭/重开及Escape。模拟写入分别得到`http://10.0.0.20:20005/docs/1101.pdf`及`https://example.com/my_mac/docs/demo_html/%E4%B8%AD%E6%96%87%20%23.html`。
- 亮暗截图检查、实测36px/28px、列表无横向溢出通过，暗色图标使用独立浅色token。截图：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/file-browser-light.png`、`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/file-browser-dark.png`。宿主暗色关闭按钮填色偏浅现象仍存在，不宣称原生样式已验收。
- 未覆盖原生IPC/系统剪贴板、多网卡实际可达、真实LAN/公网访问、深层目录压力/全类型文件/空与加载专项。未打包安装或修改服务器。

### 启动体验优化（2026-11-25）

- 未保存配置不再禁用本地启动，改为“保存并启动本地服务”；先保存再启动，分阶段文案及防重复提交；运行中禁用重复启动，dirty时保留带停止提示的保存入口。公网连接展示缺失条件，首次指引分本地与可选公网。
- `bun test tests/service-controls.test.ts`：6项通过，26条断言，覆盖顺序、保存失败不启动、启动失败保留已保存状态、阶段文案、重复提交、无服务器/密钥本地启动及连接前提。`bun run build`类型检查与构建通过。
- Ego Lite：`http://127.0.0.1:1420/`，TaskSpace 2 / p1，1200×707，浏览器预览。通过真实点击直接启动显示原生后端缺失错误；新增目录、确认未保存切换、点击“保存并启动”失败后按钮仍可用且服务未启动；公网按钮禁用并列明保存/启动/服务器/密钥条件；本地/公网指引文案可见；亮暗切换、无横向溢出。
- 截图：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/mac-tunnel-start-light.png`、`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/mac-tunnel-start-dark.png`。暗色截图中宿主浏览器部分按钮填色偏浅，为现有宿主呈现问题，本次未把原生暗色样式标为通过。
- 未覆盖：原生保存/启动成功链路、运行中dirty保存按钮真实服务回收、公网连接。顺序与成功状态由单元测试覆盖，不替代原生验收。未覆盖安装、未连接服务器、未停止既有服务。

- 图标增量（2026-11-24）：已将可编辑 SVG 生成 macOS PNG/ICNS，前端侧栏复用同一设计；`bun run build` 和 `bunx tauri build --debug` 通过，debug `.app` 的 Resources 内含新 `icon.icns`。Codex 内置浏览器在 `http://127.0.0.1:1420/` 检查概览页，侧栏新图标可见且与文字对齐。未检查 macOS 菜单栏实际小尺寸显示及 Dock 中的原生呈现。
- `bun run build`：通过 vue-tsc 类型检查及 Vite 生产构建。
- `cargo test --manifest-path src-tauri/Cargo.toml`：6项通过，包括配置注入校验、600权限、脚本引用、路径越界/符号链接、真实回环HTTP认证及Range、本地端口占用不虚报运行。
- HTTP测试：本地 `/docs/` 和公网前缀 `/my_mac/docs/` 均实施认证，未认证子资源返回401；认证后HTML200；Range206；POST405；健康实例标识匹配。
- `bun run tauri build --debug`：通过，生成 `.app`，约41.36MiB；仅本机架构，无Developer ID签名/公证。

## Ego Lite 浏览器检查

环境：`http://127.0.0.1:1420/`，TaskSpace 8 / p1，1200×706，明确显示无原生后端预览。

- 通过：目录新增、名称/路径输入、移除映射后显示空状态。
- 通过：预览保存返回明确错误，不伪装已成功持久化。
- 通过：未保存离开确认后切换连接配置，表单字段可见。
- 通过：亮暗切换；截图检查连接表单及概览；1200px下无横向溢出。修正暗色按钮受系统默认背景影响的问题。
- 截图：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/mac-tunnel-connection-light.png`。
- 截图：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/mac-tunnel-dark-final.png`。

## 未覆盖与已知限制

### 目录折叠与复制反馈增量回归（2026-11-24）

- 环境：Ego Lite，`http://127.0.0.1:1420/`，TaskSpace 9 / p1，1200×706，浏览器无原生后端预览；所有测试目录数据仅在页面内存中。
- 通过：新增目录自动展开；两个目录独立收起/展开；启用开关不触发展开；Enter可展开；收起再展开后名称、子路径及本地路径保留；切换页面返回后已有目录默认收起。
- 通过：真实点击复制本地地址，显示底部“地址已复制”轻提示，无复制成功长条；提示自动消失，连续复制后从最后一次操作重新计时，实测约2046ms。
- 通过：亮色展开/轻提示、暗色两个收起卡片截图可读；1200px无横向溢出；预览保存仍显示明确原生后端错误，不假报成功。
- 通过：`bun run build`、`bun run tauri build --debug`；更新原路径开发包，41.36MiB。未操作运行中的客户端或隧道。
- 证据：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/mac-tunnel-copy-toast-light.png`、`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/mac-tunnel-mappings-collapsed-dark.png`。
- 未覆盖：原生WebView剪贴板、公网地址复制、密钥及部署脚本复制的原生端到端场景；剪贴板拒绝写入错误场景；长名称压力和密码输入收起保留专项测试。后三处复制复用同一逻辑，但不能据此标记全部原生交互通过。

- 原生目录选择、真实IPC全流程、托盘隐藏/退出、登录启动尚未实测，不能标为通过。
- 未连接真实服务器，不修改现有20004/18788隧道；真实公网、断网/睡眠重连、指纹变化、SSH子进程回收仍需集成验证。
- 加密私钥/ssh-agent支持、配置schema迁移/导出、字段级错误、持久化主题选择未完成；现有仅启动时读取系统主题并允许手动切换。
- 前端尚无独立单元测试；SSH可替换驱动/退避状态机测试未完成。
- 路径检查拒绝现有符号链接，但仍需以描述符级打开消除检查与文件读取之间的竞态；公开目录内容应可信且勿由其他进程并发替换为敏感文件链接。
- 密码更新停止旧服务，需要手动重启，不是无中断热更新。

## 结论

### 服务端脚本简化（2026-11-25，取代前版交互流程）

- 按用户要求改为顶部参数、无交互直接创建，保留账号/配置/端口冲突保护；已配置目标跳过凭据变更。可选账号密码但SSH禁用密码登录，只用公钥；不保存用户真实凭据。
- Nginx仅输出片段和连接后回环/公网/实例标识验证方法。移除yes和独立--check，之前交互用法不再适用。
- 本地3项测试通过，未执行真实Linux账号创建或SSH重载，未做Linux/OpenSSH7.4及公网实测。

### 服务端初始化脚本（2026-11-25）

- 完成`scripts/service.sh`：Linux/root保护、交互参数校验、专用账号保护、公钥校验/追加、端口占用保护、SSH候选配置校验/备份/失败恢复/重载，Nginx仅输出片段，提供`--check`及连接后验证步骤。每个非空操作行含注释。
- `python3 scripts/test_service.py` 3项通过：help/语法、操作行注释、提取生成的SSH配置并用本机OpenSSH语法及有效配置解析检查；仅临时生成测试主机密钥，无服务变更。macOS执行`--check`明确拒绝（退出1），未操作本机系统配置。
- 未覆盖Linux账号创建、systemd重载、OpenSSH7.4实际兼容、失败恢复全流程、真实Nginx及公网端到端。未连接/修改真实服务器。

### 紧凑目录及目录级LAN（2026-11-25）

- `bun run build` 通过，Rust 10项测试通过。新增旧配置LAN默认false、目录读取过滤隐藏/密钥/符号链接/越界；模拟真实连接来源验证未授权LAN目录404、允许LAN的编码文件200、密码401及健康端点404。此为后端测试，不是跨设备实测。
- Ego Lite `http://127.0.0.1:1420/`，TaskSpace 1 / p1，1200×707：新增目录默认LAN关闭；切换开关、折叠后行高54px且无横向溢出；浏览文件弹窗打开，预览环境明确报无原生后端，Escape关闭通过。
- 截图：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/mac-tunnel-compact-lan.png`。
- 未覆盖：真实目录树展开及文件复制、暗色弹窗、原生IPC、系统IP查询结果、跨设备防火墙及网页资源兼容性。本次未安装、未启动真实LAN共享、未修改服务器；原有TOCTOU限制保留。

### 取消旧版备份（2026-11-25）

- 按用户要求移除安装时ZIP压缩逻辑。旧包仅临时移入本次暂存目录，安装失败恢复、成功删除，不保留额外应用或压缩包。此前已存在的压缩文件未删除。
- 脚本语法、help和dry-run检查通过；本次未实际覆盖安装。

### 覆盖安装重复图标修正（2026-11-25）

- 定位4个同标识应用：固定安装、Applications中的旧备份、项目debug/release产物。
- 脚本改为ZIP备份，安装成功删除本次暂存旧包，失败可恢复；成功撤销开发产物注册、注册固定安装版。bash语法及dry-run通过；修改后的完整安装流程尚未实测。
- 实际将确认标识的一个旧备份.app压缩到install-backups，原备份移到废纸篓；撤销两份开发包注册、注册当前安装版成功。当前安装包未替换，应用数据与密钥未修改。未重置Launchpad、未重启Dock，启动台图标刷新仍待用户确认。

### 密钥选择、位置与全局Toast增量（2026-11-24）

- 前端 `bun run build` 通过；Rust 8项测试通过，新增空ID/非法ID/缺失文件错误区分，以及临时生成Ed25519密钥并读取后生成部署脚本的测试。不读取用户已有私钥。
- `./scripts/app_install.sh --keep-version --no-install` 通过，保持用户当前0.1.1版本，开发包约41.41MiB；没有覆盖真实安装或停止客户端。
- Ego Lite：`http://127.0.0.1:1420/`，TaskSpace 10 / p1，1200×706。通过：部署助手未选密钥显示可关闭错误Toast；预览保存失败走全局错误Toast，无顶部长条。
- 隔离组件（明确标注模拟数据）通过：暗色显示私钥/公钥完整路径，点击复制私钥路径显示成功Toast并自动消失，1200px无横向溢出。该测试不证明原生IPC及用户真实路径已验收。
- 截图：`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/mac-tunnel-key-selection-toast.png`；`/private/var/folders/gx/qmlmrzyn4kb33r1zm1bzkwbw0000gn/T/opencode/mac-tunnel-key-paths-dark-fixture.png`。
- 未覆盖：原生生成/导入后的自动选中与持久化、实际已安装客户端路径展示及复制、真实公网部署。后端测试与模拟页面不替代原生验收。

### 本机打包安装脚本（2026-11-24）

- `bash -n scripts/app_install.sh`、帮助及dry-run通过。
- 隔离临时目录配合模拟Tauri产物：patch递增、指定版本、非法版本不写入、dry-run不写入、带空格安装目录、旧包备份、运行中拒绝安装、冲突参数拒绝均通过；模拟测试不等于真实安装验收。
- 真实执行 `./scripts/app_install.sh --keep-version --no-install` 通过，含vue-tsc/Vite和Tauri debug打包；读取产物Info.plist核对版本0.1.0成功，产物约41.41MiB。
- 未修改实际版本号、未替换 `~/Applications` 下真实客户端、未自动启动应用；真实安装/启动、release构建尚未通过本脚本实测。
- 后续按用户要求改为：打包暂存成功后自动请求旧客户端退出，再覆盖安装；最多等待15秒，失败中止、不强杀。更新后语法检查及dry-run通过，停止逻辑隔离模拟覆盖未运行、退出成功、请求失败、进程检查失败、超时中止；未实际停止真实客户端，macOS应用退出及其托管服务回收仍待原生验证。此前“运行中拒绝安装”模拟结果对应旧行为。

可用于继续本地开发和原生试用，不应视为全部计划完成或可正式公网发布的安全验收。
# 2026-11-30 分享链接复制专项

修复非安全HTTP无Clipboard API时按钮不能直接复制的问题，增加兼容复制并保留手动回退。Ego空间3/p1生产脚本+模拟数据，实际非安全HTTP点击复制后Meta+V粘贴完整链接一致；不是公网生产管理验收。Bun72/648、build含typecheck、相关Rust12通过，未重跑Rust全套。空间finish/临时服务退出，未安装增版，用户当前0.1.11保留。详见docs/clipboard-copy-fix.md。
# 2026-11-30 紧凑浏览器工作台

已完成顶部功能区、分享列表分页、本地有效时间和文件页标题操作布局优化。Bun75/668、Rust138、build/typecheck、fmt/diff通过；Ego TaskSpace4/p1真实回环验证23条记录分页、筛选、删除夹页、编辑焦点及390px亮色/桌面亮暗无横溢出。未安装增版，公网/LAN/原生/Windows既有阻塞保持。详见 `docs/compact-browser-workspace-acceptance.md`。
