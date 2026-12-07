import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

const source = () => readFileSync(new URL('../src-tauri/src/web_management_core.js', import.meta.url), 'utf8')
function core(fetch: any = async () => ({ ok: true, json: async () => ({}) })) {
  const context: any = { fetch, Date, Intl, URL, JSON, Error }
  runInNewContext(source(), context)
  return context.SuixiangManagement
}
test('ASCII command headers, exact query, single challenge and no late POST after cancel', async () => {
  const calls: any[] = []; let complete: any
  const api = core((url: string, init: any) => { calls.push([url, init]); return new Promise(r => { complete = r }) })
  const client = api.client('/my_mac/?__suixiang=management-v1')
  const pending = client.mutate({ operation: 'create', mappingId: 'docs', relative: '报告%#?.txt' }, { new: {} })
  expect(calls[0][0]).toBe('/my_mac/?__suixiang=management-v1')
  expect(calls[0][1].headers['X-Suixiang-Management']).toBe('1')
  expect(calls[0][1].headers['X-Suixiang-Command']).toContain('\\u62a5')
  expect(JSON.parse(calls[0][1].headers['X-Suixiang-Command']).relative).toBe('报告%#?.txt')
  await expect(client.mutate({ operation: 'delete', id: 'x' })).rejects.toThrow()
  client.cancel(); complete({ ok: true, json: async () => ({ challenge: 'secret' }) })
  expect(await pending).toBeNull(); expect(calls.length).toBe(1)
})
test('fresh GET then POST per attempt and exact password enum/body, no automatic replay', async () => {
  const calls: any[] = []
  const api = core(async (url: string, init: any) => {
    calls.push(init)
    return { ok: init.method !== 'POST', status: 401, json: async () => ({ challenge: 'one-use' }) }
  })
  const c = api.client('/?__suixiang=management-v1')
  await expect(c.mutate({ operation: 'update', id: 'x' }, { update: { passwordChange: { set: 'password' } } })).rejects.toThrow('重新登录')
  expect(calls.length).toBe(2)
  expect(JSON.parse(calls[1].body)).toEqual({ challenge: 'one-use', command: { operation: 'update', id: 'x' }, input: { update: { passwordChange: { set: 'password' } } } })
  expect(calls[1].referrerPolicy).toBe('same-origin')
})
test('expiry keeps original seconds, rejects impossible local time and URL cannot escape origin', () => {
  const api = core()
  expect(api.expiry('keep', '', 100, 1700000123)).toBe(1700000123)
  expect(api.expiry('week', '', 100)).toBe(604900)
  expect(() => api.expiry('custom', '2030-02-30T12:00', 100)).toThrow()
  expect(api.link('/my_mac/_share/abc/', 'http://127.0.0.1:123')).toBe('http://127.0.0.1:123/my_mac/_share/abc/')
  expect(() => api.link('//evil.invalid/x', 'https://safe.invalid')).toThrow()
  expect(api.status({ status: 'active', expiresAt: 100 }, 100)).toBe('expired')
})

for (const clipboardMode of ['denied', 'missing', 'legacy-failed', 'modern'] as const) test(`DOM mock: cancellation and clipboard ${clipboardMode}`, async () => {
  class Element {
    value = ''; textContent = ''; hidden = false; disabled = false; type = ''; open = false; isConnected = true; selected = false
    dataset: any = {}; options = [{ disabled: false }]; events: any = {}; children: any[] = []
    addEventListener(n: string, f: any) { this.events[n] = f }
    setAttribute() {} append(e: any) { this.children.push(e) } replaceChildren() { this.children = [] }
    focus() {} select() { this.selected = true } showModal() { this.open = true } close() { this.open = false }
    querySelector() { return this } querySelectorAll() { return [] } getClientRects() { return [1] }
  }
  const ids = ['suixiang-management', 'share-dialog', 'share-form', 'share-password', 'share-password-toggle', 'share-new-password', 'share-link', 'share-copy-note', 'share-receipt', 'share-receipt-password', 'share-submit', 'share-editor', 'share-cancel', 'share-dialog-title', 'share-target-label', 'share-name', 'share-expiry', 'share-custom', 'share-password-mode', 'share-custom-label', 'share-password-fields', 'share-time-note', 'share-form-error', 'share-scope-note', 'management-feedback', 'management-login', 'share-records', 'share-search', 'share-filter', 'share-refresh', 'share-copy-link', 'share-copy-password', 'file-view', 'share-list', 'transport-note', 'visit-log', 'visit-records', 'visit-search', 'visit-filter', 'visit-refresh', 'visit-note', 'visit-geo-note', 'visit-geo-toggle', 'visit-geo-refresh', 'visit-page-info', 'visit-page-prev', 'visit-page-next', 'visit-page-size']
  const elements: any = Object.fromEntries(ids.map(id => [id, new Element()]))
  elements['suixiang-management'].dataset.endpoint = '/?__suixiang=management-v1'
  const target = new Element(); target.dataset = { mapping: 'docs', relative: '报告%#?.txt', name: '报告' }
  let resolvePost: any; const events: any = {}; let posted = false; let reloads = 0; let copied = ''; let legacyCalls = 0
  const context: any = {
    Date, Intl, URL, JSON, Error,
    fetch: async (_: any, init: any) => {
      if (init.method === 'POST') { posted = true; return new Promise(r => { resolvePost = r }) }
      return { ok: true, json: async () => init.headers['X-Suixiang-Command'] ? { challenge: 'one' } : { shares: [] } }
    },
    document: { getElementById: (id: string) => elements[id], querySelectorAll: (s: string) => s === '.share-target' ? [target] : [], createElement: () => new Element(), execCommand: (command: string) => {
      expect(command).toBe('copy'); legacyCalls++
      if (clipboardMode === 'legacy-failed') return false
      expect(elements['share-link'].selected).toBe(true)
      copied = elements['share-link'].value; return true
    } },
    window: { addEventListener: (n: string, f: any) => { events[n] = f } },
    navigator: clipboardMode === 'missing' ? {} : { clipboard: { writeText: async (value: string) => { if (clipboardMode !== 'modern') throw Error('denied'); copied = value } } },
    location: { hash: '', origin: 'http://127.0.0.1:123', protocol: 'http:', hostname: '127.0.0.1', reload: () => { reloads++ } },
    setInterval: () => 1, clearInterval: () => {},
  }
  runInNewContext(source() + '\n' + readFileSync(new URL('../src-tauri/src/web_management_page.js', import.meta.url), 'utf8'), context)
  target.events.click()
  elements['share-password-mode'].value = 'set'; elements['share-password'].value = 'secret123'
  const pending = elements['share-form'].events.submit({ preventDefault() {} })
  for (let i = 0; i < 20; i++) await Promise.resolve()
  expect(posted).toBe(true)
  elements['share-cancel'].events.click(); expect(elements['share-password'].value).toBe('')
  resolvePost({ ok: true, json: async () => ({ result: { shareUrl: '/_share/a/', expiresAt: null, status: 'active' } }) })
  await pending
  expect(elements['share-new-password'].value).toBe(''); expect(elements['share-dialog'].open).toBe(false)
  target.events.click(); elements['share-password-mode'].value = 'clear'
  const success = elements['share-form'].events.submit({ preventDefault() {} })
  for (let i = 0; i < 20; i++) await Promise.resolve()
  resolvePost({ ok: true, json: async () => ({ result: { shareUrl: '/my_mac/_share/abc/', expiresAt: null, status: 'active' } }) })
  await success
  elements['share-copy-link'].events.click(); for (let i = 0; i < 20; i++) await Promise.resolve()
  expect(elements['share-link'].value).toBe('http://127.0.0.1:123/my_mac/_share/abc/')
  if (clipboardMode === 'legacy-failed') {
    expect(elements['share-copy-note'].textContent).toContain('手动复制'); expect(copied).toBe('')
  } else {
    expect(elements['share-copy-note'].textContent).toBe('已复制')
    expect(copied).toBe(elements['share-link'].value)
  }
  expect(legacyCalls).toBe(clipboardMode === 'modern' ? 0 : 1)
  elements['management-login'].events.click({ preventDefault() {} })
  expect(reloads).toBe(1)
  events.pagehide(); expect(elements['share-link'].value).toBe('')
})

test('geo lookups only accept public IPs and never receive LAN addresses', async () => {
  const calls: any[] = []
  const api = core(async (_url: string, init: any) => {
    calls.push(init)
    return { ok: true, json: async () => ({ geo: { '8.8.8.8': { ip: '8.8.8.8', country: '美国', region: 'California', city: 'Mountain View', isp: 'Google', source: 'ip.sb' } }, failed: [] }) }
  })
  for (const s of ['127.0.0.1', '192.168.1.2', '10.0.0.1', '172.16.0.1', '169.254.1.1', '100.64.0.1', '::1', '::ffff:127.0.0.1', 'fc00::1', 'fe80::1', '0.0.0.0', '224.0.0.1']) expect(api.isPublic(s)).toBe(false)
  for (const s of ['8.8.8.8', '1.1.1.1', '172.32.0.1', '2001:4860:4860::8888']) expect(api.isPublic(s)).toBe(true)
  expect(api.isPublic('not-an-ip')).toBe(false)
  expect(api.geoText({ country: '中国', region: '广东', city: '深圳' })).toBe('中国 · 广东 · 深圳')
  expect(api.geoText(null)).toBe('')
  const c = api.client('/?__suixiang=management-v1')
  const r = await c.geo(['8.8.8.8'])
  expect(calls[0].headers['X-Suixiang-View']).toBe('geo')
  expect(calls[0].headers['X-Suixiang-Ips']).toBe('8.8.8.8')
  expect(r.geo['8.8.8.8'].country).toBe('美国')
})

test('DST gaps rejected and repeated time reports actual offset in controlled timezone', () => {
  const program = source() + `\ntry { SuixiangManagement.expiry('custom', '2030-03-10T02:30', 1); process.exit(2) } catch {} console.log(SuixiangManagement.format(SuixiangManagement.expiry('custom', '2030-11-03T01:30', 1)))`
  const result = Bun.spawnSync([process.execPath, '-e', program], { env: { ...process.env, TZ: 'America/New_York' } })
  expect(result.exitCode).toBe(0); expect(result.stdout.toString()).toContain('UTC-04:00 (America/New_York)')
})
