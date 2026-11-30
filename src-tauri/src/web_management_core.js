/* Plain JS equivalent of shareExpiry.ts; kept dependency-free for embedded pages. */
var SuixiangManagement = (() => {
  function expiry(choice, custom, now, existing = null) {
    if (choice === 'keep') {
      if (existing !== null && existing <= now) throw Error('原到期时间已过去，请重新选择有效期');
      return existing;
    }
    if (choice === 'never') return null;
    if (['hour', 'day', 'week'].includes(choice)) return Math.floor(now) + { hour: 3600, day: 86400, week: 604800 }[choice];
    if (choice !== 'custom' || !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/.test(custom)) throw Error('请选择完整的本地到期时间');
    const p = custom.split(/[-T:]/).map(Number), d = new Date(custom);
    if (!Number.isFinite(d.getTime()) || d.getFullYear() !== p[0] || d.getMonth() + 1 !== p[1] || d.getDate() !== p[2] || d.getHours() !== p[3] || d.getMinutes() !== p[4]) throw Error('到期时间无效或该本地时刻不存在（夏令时跳时）');
    const seconds = Math.floor(d.getTime() / 1000);
    if (seconds <= now) throw Error('到期时间必须晚于当前时间');
    return seconds;
  }
  function format(seconds) {
    if (seconds === null) return '永不过期';
    const d = new Date(seconds * 1000), o = -d.getTimezoneOffset(), pad = n => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())} UTC${o < 0 ? '-' : '+'}${pad(Math.floor(Math.abs(o) / 60))}:${pad(Math.abs(o) % 60)} (${Intl.DateTimeFormat().resolvedOptions().timeZone})`;
  }
  function status(s, now) { return s.status === 'unavailable' ? 'unavailable' : s.revoked || s.status === 'revoked' ? 'revoked' : s.status === 'expired' || s.expiresAt !== null && s.expiresAt <= now ? 'expired' : 'active'; }
  function displayTime(seconds) {
    if (seconds === null) return '永久有效';
    const d = new Date(seconds * 1000), pad = n => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }
  function paginate(items, page, pageSize) {
    const size = [10, 20, 50, 100].includes(pageSize) ? pageSize : 10;
    const pages = Math.max(1, Math.ceil(items.length / size));
    page = Math.min(pages, Math.max(1, Math.floor(page) || 1));
    return { items: items.slice((page - 1) * size, page * size), page, pages, total: items.length };
  }
  function link(relative, origin) {
    if (typeof relative !== 'string' || !relative.startsWith('/') || relative.startsWith('//') || relative.includes('\\')) throw Error('链接格式无效');
    const u = new URL(relative, origin);
    if (u.origin !== origin || u.username || u.password || u.search || u.hash) throw Error('链接格式无效');
    return u.href;
  }
  /* 把 UA 压成「主浏览器 + 主版本」，完整串留作 title；命令行工具单独点名。 */
  function browser(ua) {
    if (!ua) return '未知客户端';
    var s = String(ua), m;
    if (/^curl\//i.test(s)) return 'curl';
    if (/^Wget\//i.test(s)) return 'Wget';
    if (/python-requests|python-urllib|aiohttp|httpx/i.test(s)) return 'Python 脚本';
    if (/Go-http-client/i.test(s)) return 'Go 客户端';
    if (/sqlmap|nikto|nmap|masscan|zgrab/i.test(s)) return '扫描工具';
    if (/bot|crawler|spider/i.test(s)) return '爬虫';
    if ((m = s.match(/Edg\/(\d+)/))) return 'Edge ' + m[1];
    if ((m = s.match(/OPR\/(\d+)/))) return 'Opera ' + m[1];
    if ((m = s.match(/Firefox\/(\d+)/))) return 'Firefox ' + m[1];
    if ((m = s.match(/Chrome\/(\d+)/))) return 'Chrome ' + m[1];
    if ((m = s.match(/Version\/(\d+)[\d.]* Safari/))) return 'Safari ' + m[1];
    if (/Safari\//.test(s)) return 'Safari';
    return s.slice(0, 40);
  }
  function client(endpoint) {
    let revision = 0, busy = false, disposed = false;
    async function request(init) {
      const r = await fetch(endpoint, { ...init, credentials: 'same-origin', cache: 'no-store', referrerPolicy: 'same-origin', headers: { 'X-Suixiang-Management': '1', ...init.headers } });
      if (!r.ok) { const e = Error(r.status === 401 ? '管理员会话已失效，请重新登录；未自动重试操作' : `操作失败（${r.status}），请检查输入和记录状态后重试`); e.status = r.status; throw e; }
      return r.json();
    }
    return {
      async list() { const rev = revision; const r = await request({ method: 'GET' }); return !disposed && rev === revision ? r.shares : null; },
      /* 访问日志是只读视图，与分享列表共用同一会话；kind 为空表示全部。 */
      async visits(kind) {
        const rev = revision;
        const headers = { 'X-Suixiang-View': 'visits' };
        if (kind) headers['X-Suixiang-Kind'] = kind;
        const r = await request({ method: 'GET', headers });
        return !disposed && rev === revision ? r : null;
      },
      async mutate(command, input) {
        if (busy || disposed) throw Error('请等待当前操作完成');
        busy = true; const rev = ++revision;
        // JSON header must be ASCII (including UTF-16 surrogate pairs).
        const ascii = JSON.stringify(command).replace(/[\u007f-\uffff]/g, c => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0'));
        try {
          const c = await request({ method: 'GET', headers: { 'X-Suixiang-Command': ascii } });
          if (disposed || rev !== revision) return null;
          const result = await request({ method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ challenge: c.challenge, command, input }) });
          return !disposed && rev === revision ? result : null;
        } finally { busy = false; }
      },
      cancel() { revision++; },
      dispose() { disposed = true; revision++; },
      get busy() { return busy; }
    };
  }
  return { expiry, format, displayTime, paginate, status, link, browser, client };
})();
