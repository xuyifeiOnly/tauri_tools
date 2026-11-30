(() => {
  'use strict';
  const $ = id => document.getElementById(id), shell = $('suixiang-management');
  if (!shell) return;
  const api = SuixiangManagement, client = api.client(shell.dataset.endpoint);
  const dialog = $('share-dialog'), form = $('share-form'), password = $('share-password');
  const listHeading = $('share-list').querySelector('h1');
  listHeading.tabIndex = -1;
  const visitHeading = $('visit-log').querySelector('h1');
  if (visitHeading) visitHeading.tabIndex = -1;
  let shares = [], selected = null, operation = '', opener = null, revision = 0, disposed = false, loading = null, authFailed = false;
  let receiptSecret = '';
  let openerIdentity = null;
  let page = 1, pageSize = 10;
  let visits = [], visitsAt = 0, visitMeta = { total: 0, dropped: 0, retentionDays: 30 };
  let visitPage = 1, visitPageSize = 20, visitBusy = false;
  const now = () => Math.floor(Date.now() / 1000);
  const names = { active: '有效', expired: '过期', revoked: '撤销', unavailable: '映射失效' };
  function feedback(message) { $('management-feedback').textContent = message; }
  function clearSecret() {
    receiptSecret = '';
    password.value = ''; password.type = 'password';
    $('share-password-toggle').textContent = '显示密码'; $('share-password-toggle').setAttribute('aria-pressed', 'false');
    $('share-new-password').value = ''; $('share-link').value = ''; $('share-copy-note').textContent = '';
    $('share-receipt').hidden = true; $('share-receipt-password').hidden = true;
  }
  function failure(error) {
    if (disposed) return;
    if (error.status === 401) {
      authFailed = true; shares = []; clearSecret(); close(); render();
      $('management-login').hidden = false;
    }
    feedback(error.message || '操作失败，请重新尝试');
  }
  function lock() {
    if ($('share-page-size')) {
      $('share-page-size').disabled = client.busy || authFailed;
      const filtered = shares.filter(s => (!$('share-filter').value || api.status(s, now()) === $('share-filter').value) && `${s.name} ${s.mappingName} ${s.relative}`.toLocaleLowerCase().includes($('share-search').value.toLocaleLowerCase()));
      const pagination = api.paginate(filtered, page, pageSize);
      $('share-page-prev').disabled = client.busy || authFailed || pagination.page === 1;
      $('share-page-next').disabled = client.busy || authFailed || pagination.page === pagination.pages;
    }
    document.querySelectorAll('.share-target,.share-actions button,#share-submit,#share-refresh').forEach(b => { b.disabled = client.busy || authFailed || b.dataset.unavailable === 'true'; });
    // Apply validity after the global busy flag, never re-enable expired copies.
    document.querySelectorAll('[data-copy-id]').forEach(b => {
      const s = shares.find(s => s.id === b.dataset.copyId);
      b.disabled = client.busy || authFailed || !s || api.status(s, now()) !== 'active';
    });
  }
  function close() {
    const restore = dialog.open && !disposed;
    revision++; client.cancel(); clearSecret(); selected = null;
    if (dialog.open) dialog.close();
    if (restore) {
      // IDs are untrusted data: compare dataset values, never interpolate CSS.
      const replacement = openerIdentity && [...document.querySelectorAll('.share-actions button')].find(b =>
        b.dataset.shareId === openerIdentity.id && b.dataset.shareAction === openerIdentity.action && !b.disabled);
      const fallback = $('share-refresh').disabled ? listHeading : $('share-refresh');
      const target = opener?.isConnected && !opener.disabled ? opener : replacement || fallback;
      target.focus();
    }
    opener = null; openerIdentity = null;
  }
  function button(label, action, parent, dangerous = false) {
    const b = document.createElement('button'); b.type = 'button'; b.textContent = label;
    if (dangerous) b.className = 'danger';
    b.addEventListener('click', action); parent.append(b); return b;
  }
  function text(tag, value, parent) { const e = document.createElement(tag); e.textContent = value; parent.append(e); return e; }
  function render() {
    const focused = document.activeElement;
    const identity = focused?.dataset?.shareId ? { id: focused.dataset.shareId, action: focused.dataset.shareAction } : null;
    const host = $('share-records'), search = $('share-search').value.toLocaleLowerCase(), filter = $('share-filter').value;
    host.replaceChildren();
    const visible = shares.filter(s => (!filter || api.status(s, now()) === filter) && `${s.name} ${s.mappingName} ${s.relative}`.toLocaleLowerCase().includes(search));
    if (!visible.length) text('p', loading ? '正在读取分享记录…' : '没有符合条件的分享记录', host);
    const pagination = api.paginate(visible, page, pageSize); page = pagination.page;
    if ($('share-page-info')) {
      $('share-page-info').textContent = `共 ${pagination.total} 条 · ${page} / ${pagination.pages} 页`;
      $('share-page-prev').disabled = page === 1 || client.busy || authFailed;
      $('share-page-next').disabled = page === pagination.pages || client.busy || authFailed;
    }
    pagination.items.forEach(s => {
      const card = document.createElement('article'); card.className = 'share-record';
      const info = document.createElement('div'); info.className = 'share-info'; card.append(info);
      text('h2', s.name, info);
      text('p', `${s.mappingName || '映射已移除'} / ${s.relative || '目录根'} · ${s.kind === 'directory' ? '目录' : '单文件'} · ${s.passwordProtected ? '密码保护' : '无需密码'}`, info);
      const state = api.status(s, now());
      const badge = text('span', names[state], card); badge.className = `share-status status-${state}`;
      const time = text('time', api.displayTime(s.expiresAt), card); time.title = api.format(s.expiresAt);
      if (s.expiresAt !== null) time.setAttribute('datetime', new Date(s.expiresAt * 1000).toISOString());
      const actions = document.createElement('div'); actions.className = 'share-actions'; card.append(actions);
      const copy = button('复制链接', () => showLink(s, copy), actions); copy.dataset.copyId = s.id;
      button('编辑', e => edit(s, 'update', e.currentTarget), actions).dataset.unavailable = String(s.revoked);
      if (!s.revoked) button('撤销', e => edit(s, 'revoke', e.currentTarget), actions, true);
      button('删除记录', e => edit(s, 'delete', e.currentTarget), actions, true);
      [...actions.children].forEach((b, i) => {
        b.dataset.shareId = s.id;
        b.dataset.shareAction = ['copy', 'update', ...(s.revoked ? [] : ['revoke']), 'delete'][i];
      });
      host.append(card);
    });
    lock();
    if (identity && !dialog.open) {
      const replacement = [...document.querySelectorAll('.share-actions button')].find(b => b.dataset.shareId === identity.id && b.dataset.shareAction === identity.action && !b.disabled);
      (replacement || listHeading).focus();
    }
  }
  /* ---------- 访问日志 ---------- */
  const severity = code => (code >= 500 ? 'err' : code >= 400 ? 'warn' : 'ok');
  function visitClock(ts) {
    const d = new Date(ts * 1000), pad = n => String(n).padStart(2, '0');
    return `${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
  }
  function renderVisits() {
    const host = $('visit-records');
    if (!host) return;
    host.textContent = '';
    const q = $('visit-search').value.trim().toLocaleLowerCase();
    const visible = visits.filter(v => !q || `${v.ip} ${v.path} ${v.ua}`.toLocaleLowerCase().includes(q));
    const paged = api.paginate(visible, visitPage, visitPageSize);
    visitPage = paged.page;
    if (!visible.length) {
      const empty = document.createElement('p');
      empty.className = 'visit-empty';
      empty.textContent = visits.length ? '没有匹配的记录。' : '还没有访问记录。有人打开公网入口或分享链接后，这里会出现。';
      host.append(empty);
    }
    paged.items.forEach(v => {
      const row = document.createElement('article');
      row.className = 'visit-record';
      const time = document.createElement('time');
      time.textContent = visitClock(v.ts); time.title = api.format(v.ts);
      const ip = document.createElement('span'); ip.className = 'visit-ip'; ip.textContent = v.ip || '未知';
      const req = document.createElement('span'); req.className = 'visit-path'; req.textContent = v.method + ' ' + v.path; req.title = req.textContent;
      const code = document.createElement('span'); code.className = 'visit-status ' + severity(v.status); code.textContent = String(v.status);
      const ua = document.createElement('span'); ua.className = 'visit-ua'; ua.textContent = api.browser(v.ua); ua.title = v.ua || '';
      row.append(time, ip, req, code, ua);
      host.append(row);
    });
    $('visit-page-info').textContent = visible.length ? `第 ${paged.page} / ${paged.pages} 页，共 ${paged.total} 条` : '';
    $('visit-page-prev').disabled = paged.page <= 1;
    $('visit-page-next').disabled = paged.page >= paged.pages;
    const notes = [];
    if (visitMeta.total) notes.push(`保留 ${visitMeta.retentionDays} 天，当前 ${visitMeta.total} 条`);
    if (visitMeta.dropped) notes.push(`更早的 ${visitMeta.dropped} 条已按容量上限清理`);
    if (visitsAt) notes.push(`更新于 ${new Date(visitsAt * 1000).toLocaleTimeString()}`);
    $('visit-note').textContent = notes.join(' · ');
  }
  async function loadVisits() {
    if (visitBusy || authFailed || disposed) return;
    visitBusy = true; $('visit-refresh').disabled = true;
    try {
      const result = await client.visits($('visit-filter').value || null);
      if (disposed || !result) return;
      visits = result.visits || [];
      visitMeta = { total: result.total || 0, dropped: result.dropped || 0, retentionDays: result.retentionDays || 30 };
      visitsAt = now();
      renderVisits();
    } catch (e) {
      if (e.status === 401) { authFailed = true; lock(); }
      feedback(e.message || String(e));
    } finally {
      visitBusy = false; $('visit-refresh').disabled = false;
    }
  }
  async function refresh() {
    if (loading?.revision === revision || disposed || authFailed || client.busy) return;
    const request = { revision }; loading = request;
    const rev = revision; render();
    try { const result = await client.list(); if (!disposed && rev === revision && result) { shares = result; render(); } }
    catch (e) { if (rev === revision) failure(e); }
    finally {
      // Only this request owns its loading state. A closed modal advances the
      // revision: release loading without destroying its restored focus target.
      // A newer revision may already have started another GET; never clear it.
      if (loading === request) {
        loading = null;
        if (!disposed && rev === revision) render();
      }
    }
  }
  function open(trigger) {
    close(); opener = trigger; clearSecret(); $('share-form-error').textContent = '';
    openerIdentity = trigger.dataset.shareId === undefined ? null : { id: trigger.dataset.shareId, action: trigger.dataset.shareAction };
    $('share-submit').hidden = false; $('share-editor').hidden = false; $('share-cancel').textContent = '取消';
    dialog.showModal();
  }
  function previewTime() {
    $('share-custom-label').hidden = $('share-expiry').value !== 'custom';
    $('share-password-fields').hidden = $('share-password-mode').value !== 'set';
    if ($('share-password-mode').value !== 'set') password.value = '';
    try { const value = api.expiry($('share-expiry').value, $('share-custom').value, now(), selected?.expiresAt ?? null); $('share-time-note').textContent = api.displayTime(value); $('share-time-note').title = api.format(value); }
    catch (e) { $('share-time-note').textContent = e.message; }
  }
  function create(target, trigger) {
    if (client.busy || authFailed) return;
    open(trigger); operation = 'create'; selected = { mappingId: target.mapping, relative: target.relative, name: target.name };
    $('share-dialog-title').textContent = '创建分享'; $('share-submit').textContent = '创建分享';
    $('share-target-label').textContent = `${target.name} / ${target.relative || '目录根'}`;
    $('share-name').value = target.name; $('share-expiry').value = 'week'; $('share-custom').value = '';
    $('share-expiry').options[0].disabled = true; $('share-password-mode').options[0].disabled = true;
    $('share-password-mode').value = 'clear'; previewTime(); $('share-name').focus();
  }
  function edit(s, op, trigger) {
    if (client.busy || authFailed) return;
    open(trigger); selected = s; operation = op;
    $('share-dialog-title').textContent = op === 'update' ? '编辑分享' : op === 'delete' ? '删除分享记录？' : '撤销分享？';
    $('share-submit').textContent = op === 'update' ? '保存修改' : '确认' + (op === 'delete' ? '删除记录' : '撤销');
    $('share-target-label').textContent = `${s.name} · ${s.mappingName} / ${s.relative || '目录根'}`;
    $('share-scope-note').textContent = op === 'delete' ? '仅删除分享记录，不删除磁盘文件；该链接会失效。' : op === 'revoke' ? '撤销后该链接立即失效，不能恢复。' : '分享范围和原链接保持不变；不会读取旧密码。';
    $('share-editor').hidden = op !== 'update'; $('share-name').value = s.name;
    $('share-expiry').options[0].disabled = false; $('share-password-mode').options[0].disabled = false;
    $('share-expiry').value = 'keep'; $('share-password-mode').value = 'keep'; previewTime();
    (op === 'update' ? $('share-name') : $('share-cancel')).focus();
  }
  function receipt(s, secret = '') {
    operation = '';
    $('share-editor').hidden = true; $('share-submit').hidden = true; $('share-receipt').hidden = false;
    $('share-link').value = api.link(s.shareUrl, location.origin);
    $('share-new-password').value = secret; $('share-receipt-password').hidden = !secret;
    $('share-cancel').textContent = '完成'; $('share-link').focus(); $('share-link').select();
    $('share-copy-note').textContent = '可复制链接，或选中文字后手动复制。';
  }
  async function copy(value, field) {
    const rev = revision;
    let fallbackAttempted = false;
    const current = () => !disposed && rev === revision;
    function legacyCopy() {
      if (fallbackAttempted) return false;
      fallbackAttempted = true;
      if (!current()) return false;
      // HTTP origins may not expose Clipboard API. Keep the selected control
      // inside the open modal so the browser permits the user-gesture fallback.
      field.focus(); field.select();
      const type = field.type;
      try {
        if (type === 'password') field.type = 'text';
        field.select();
        return document.execCommand?.('copy') === true;
      } catch { return false; }
      finally { field.type = type; }
    }
    try {
      if (navigator.clipboard?.writeText) await navigator.clipboard.writeText(value);
      else if (!legacyCopy()) throw Error('clipboard unavailable');
      if (current()) $('share-copy-note').textContent = '已复制';
    } catch {
      if (current()) {
        if (legacyCopy()) $('share-copy-note').textContent = '已复制';
        else { $('share-copy-note').textContent = '无法自动复制，请选中文字后手动复制（⌘C / Ctrl+C）'; field.focus(); field.select(); }
      }
    }
  }
  function showLink(s, trigger) {
    if (client.busy || authFailed || api.status(s, now()) !== 'active') return;
    open(trigger); selected = s; $('share-dialog-title').textContent = '分享链接';
    $('share-target-label').textContent = s.name; receipt(s); void copy($('share-link').value, $('share-link'));
  }
  form.addEventListener('submit', async e => {
    e.preventDefault(); if (client.busy || authFailed || !selected || !['create', 'update', 'revoke', 'delete'].includes(operation)) return;
    const rev = revision, s = selected, op = operation;
    let secret = '', input, command;
    try {
      $('share-form-error').textContent = '';
      if (op === 'create' || op === 'update') {
        if (!$('share-name').value.trim()) throw Error('请输入分享名称');
        secret = $('share-password-mode').value === 'set' ? password.value : '';
        if ($('share-password-mode').value === 'set' && [...secret].length < 8) throw Error('新密码至少需要 8 位');
        const expiresAt = api.expiry($('share-expiry').value, $('share-custom').value, now(), s.expiresAt ?? null);
        input = op === 'create' ? { new: { mappingId: s.mappingId, relative: s.relative, name: $('share-name').value, password: secret || null, expiresAt } } : { update: { name: $('share-name').value, expiresAt, passwordChange: secret ? { set: secret } : $('share-password-mode').value } };
      }
      command = op === 'create' ? { operation: op, mappingId: s.mappingId, relative: s.relative } : { operation: op, id: s.id };
      receiptSecret = secret;
      const pending = client.mutate(command, input); secret = ''; input = null; lock();
      const result = await pending;
      if (!disposed && rev === revision && result) {
        const savedPassword = receiptSecret;
        clearSecret();
        if (result.result) { selected = result.result; receipt(result.result, savedPassword); }
        else {
          // Destructive operations remove/rebuild the source row. Restore only
          // after that refresh, and never after the user has already closed it.
          await refresh();
          if (disposed || rev !== revision) return;
          close();
        }
        feedback('分享' + (op === 'create' ? '已创建' : op === 'update' ? '已更新' : op === 'revoke' ? '已撤销' : '记录已删除'));
        if (result.result) void refresh();
      }
    } catch (error) {
      if (!disposed && rev === revision) {
        if (error.status === 401) failure(error);
        else { $('share-form-error').textContent = error.message; $('share-form-error').focus(); }
      }
    } finally { secret = ''; input = null; receiptSecret = ''; lock(); }
  });
  $('share-cancel').addEventListener('click', close);
  dialog.addEventListener('cancel', e => { e.preventDefault(); close(); });
  dialog.addEventListener('keydown', e => {
    if (e.key !== 'Tab') return;
    const controls = [...dialog.querySelectorAll('button,input,select,[tabindex="0"]')].filter(e => !e.disabled && e.getClientRects().length);
    const first = controls[0], last = controls[controls.length - 1];
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  });
  $('share-password-toggle').addEventListener('click', () => {
    const show = password.type === 'password'; password.type = show ? 'text' : 'password';
    $('share-password-toggle').textContent = show ? '隐藏密码' : '显示密码'; $('share-password-toggle').setAttribute('aria-pressed', String(show));
  });
  ['share-expiry', 'share-custom', 'share-password-mode'].forEach(id => $(id).addEventListener('change', previewTime));
  $('share-copy-link').addEventListener('click', () => {
    if (selected && api.status(selected, now()) === 'active') void copy($('share-link').value, $('share-link'));
    else $('share-copy-note').textContent = '分享已失效，不能复制链接';
  });
  $('share-copy-password').addEventListener('click', () => { if ($('share-new-password').value) void copy($('share-new-password').value, $('share-new-password')); });
  document.querySelectorAll('.share-target').forEach(b => { b.hidden = false; b.addEventListener('click', () => { $('share-scope-note').textContent = '分享范围由服务器安全校验；单文件分享不包含同级资源。'; create(b.dataset, b); }); });
  ['share-search', 'share-filter'].forEach(id => $(id).addEventListener('input', () => { page = 1; render(); }));
  if ($('share-page-size')) {
    $('share-page-size').value = '10';
    $('share-page-size').addEventListener('change', () => { pageSize = Number($('share-page-size').value); page = 1; render(); });
    ['prev', 'next'].forEach(direction => $('share-page-' + direction).addEventListener('click', () => {
      if (client.busy || authFailed) return;
      page += direction === 'next' ? 1 : -1; render(); listHeading.focus();
    }));
  }
  $('share-refresh').addEventListener('click', refresh);
  if ($('visit-refresh')) {
    $('visit-page-size').value = '20';
    $('visit-refresh').addEventListener('click', loadVisits);
    $('visit-filter').addEventListener('change', () => { visitPage = 1; void loadVisits(); });
    $('visit-search').addEventListener('input', () => { visitPage = 1; renderVisits(); });
    $('visit-page-size').addEventListener('change', () => { visitPageSize = Number($('visit-page-size').value); visitPage = 1; renderVisits(); });
    ['prev', 'next'].forEach(direction => $('visit-page-' + direction).addEventListener('click', () => {
      if (visitBusy) return;
      visitPage += direction === 'next' ? 1 : -1; renderVisits();
      if (visitHeading) visitHeading.focus();
    }));
  }

  // A same-URL hash link does not request the protected root again. Explicit
  // re-login reloads this root document, preserving its exact workspace hash;
  // it never repeats the failed management POST.
  $('management-login').addEventListener('click', e => { e.preventDefault(); location.reload(); });
  function view() {
    close();
    const sharesView = location.hash === '#suixiang-shares', visitsView = location.hash === '#suixiang-visits';
    $('file-view').hidden = sharesView || visitsView;
    $('share-list').hidden = !sharesView;
    $('visit-log').hidden = !visitsView;
    document.querySelectorAll('.management-nav a[data-view]').forEach(a => {
      const v = a.dataset.view;
      const on = (v === 'shares' && sharesView) || (v === 'visits' && visitsView) || (v === 'files' && !sharesView && !visitsView);
      if (on) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current');
    });
    if (sharesView) void refresh();
    if (visitsView) void loadVisits();
  }
  window.addEventListener('hashchange', view);
  window.addEventListener('pagehide', () => { disposed = true; close(); shares = []; visits = []; client.dispose(); clearInterval(clock); });
  // BFCache must reauthenticate/rebuild instead of restoring credentials or stale DTOs.
  window.addEventListener('pageshow', e => { if (e.persisted) location.reload(); });
  let statusStamp = '';
  const clock = setInterval(() => {
    const stamp = shares.map(s => api.status(s, now())).join(',');
    if (stamp !== statusStamp && !disposed && !$('share-list').hidden && !dialog.open && !client.busy) { statusStamp = stamp; render(); }
  }, 1000);
  $('transport-note').textContent = (location.protocol === 'http:' ? ' HTTP 不加密，建议使用 HTTPS。' : '') + (['127.0.0.1', 'localhost', '[::1]'].includes(location.hostname) ? ' 当前回环链接仅本机可用。' : '');
  view();
})();
