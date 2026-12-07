import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

// Connectedness follows replacement of actual descendants, not a constant true.
function harness(count = 2) {
  let active: any = null
  class Element {
    value = ''; textContent = ''; hidden = false; disabled = false; type = ''; open = false; isConnected = false
    dataset: any = {}; options = [{ disabled: false }]; events: any = {}; children: Element[] = []; className = ''
    connect(connected: boolean) { this.isConnected = connected; this.children.forEach(e => e.connect(connected)) }
    addEventListener(n: string, f: any) { this.events[n] = f }
    setAttribute() {} append(e: Element) { this.children.push(e); e.connect(this.isConnected) }
    replaceChildren() { this.children.forEach(e => e.connect(false)); this.children = [] }
    focus() { if (this.isConnected && !this.disabled) active = this }
    select() {} showModal() { this.open = true } close() { this.open = false; active = null }
    querySelector() { return heading } querySelectorAll() { return [] } getClientRects() { return this.isConnected && !this.hidden ? [1] : [] }
  }
  const ids = ['suixiang-management', 'share-dialog', 'share-form', 'share-password', 'share-password-toggle', 'share-new-password', 'share-link', 'share-copy-note', 'share-receipt', 'share-receipt-password', 'share-submit', 'share-editor', 'share-cancel', 'share-dialog-title', 'share-target-label', 'share-name', 'share-expiry', 'share-custom', 'share-password-mode', 'share-custom-label', 'share-password-fields', 'share-time-note', 'share-form-error', 'share-scope-note', 'management-feedback', 'management-login', 'share-records', 'share-search', 'share-filter', 'share-refresh', 'share-copy-link', 'share-copy-password', 'file-view', 'share-list', 'transport-note', 'visit-log', 'visit-records', 'visit-search', 'visit-filter', 'visit-refresh', 'visit-note', 'visit-geo-note', 'visit-geo-toggle', 'visit-geo-refresh', 'visit-page-info', 'visit-page-prev', 'visit-page-next', 'visit-page-size']
  const elements: any = Object.fromEntries(ids.map(id => { const e = new Element(); e.connect(true); return [id, e] }))
  for (const id of ['share-page-info', 'share-page-prev', 'share-page-next', 'share-page-size']) { const e = new Element(); e.connect(true); elements[id] = e }
  const heading = new Element(); heading.connect(true)
  elements['suixiang-management'].dataset.endpoint = '/?__suixiang=management-v1'
  const target = new Element(); target.connect(true); target.dataset = { mapping: 'docs', relative: 'file.txt', name: 'file' }
  const descendants = (e: Element): Element[] => e.children.flatMap(c => [c, ...descendants(c)])
  const actions = () => descendants(elements['share-records']).filter(e => e.type === 'button')
  const row = { id: 'untrusted"]#id', name: 'Share', mappingName: 'Docs', mappingId: 'docs', relative: 'file.txt', kind: 'file', expiresAt: null, revoked: false, status: 'active', shareUrl: '/_share/abc/' }
  let records = [{ ...row, id: 'another-id', name: 'Other' }, row], deferList = false
  if (count !== 2) records = Array.from({length:count}, (_,i) => ({...row,id:'id-'+i,name:'Record '+i}))
  const pendingLists: Array<() => void> = []
  const events: any = {}
  const context: any = {
    Date, Intl, URL, JSON, Error,
    fetch: async (_: any, init: any) => {
      if (init.method === 'POST') {
        const command = JSON.parse(init.body).command
        if (command.operation === 'delete') records = records.filter(r => r.id !== command.id)
        return { ok: true, json: async () => ({ result: command.operation === 'delete' ? null : row }) }
      }
      if (init.headers['X-Suixiang-Command']) return { ok: true, json: async () => ({ challenge: 'one' }) }
      if (deferList) return new Promise(r => { pendingLists.push(() => r({ ok: true, json: async () => ({ shares: records }) })) })
      return { ok: true, json: async () => ({ shares: records }) }
    },
    document: { getElementById: (id: string) => elements[id], get activeElement() { return active },
      querySelectorAll: (s: string) => {
         if (s === '.share-target') return [target]
         if (s === '.management-nav a[data-view]') return []
        if (s === '.share-actions button') return actions()
        if (s === '[data-copy-id]') return actions().filter(e => e.dataset.copyId)
        if (s === '.share-target,.share-actions button,#share-submit,#share-refresh') return [target, ...actions(), elements['share-submit'], elements['share-refresh']]
        throw Error('Unexpected selector: ' + s)
      }, createElement: () => new Element() },
    window: { addEventListener: (n: string, f: any) => { events[n] = f } },
    navigator: {}, location: { hash: '#suixiang-shares', origin: 'http://127.0.0.1:123', protocol: 'http:', hostname: '127.0.0.1' },
    setInterval: () => 1, clearInterval() {},
  }
  const path = '../src-tauri/src/'
  runInNewContext(['web_management_core.js', 'web_management_page.js'].map(f => readFileSync(new URL(path + f, import.meta.url), 'utf8')).join('\n'), context)
  return { elements, target, actions, events, context, get active() { return active }, get pendingCount() { return pendingLists.length }, defer() { deferList = true }, resolve(index = 0) { pendingLists.splice(index, 1)[0]() } }
}
async function settle() { for (let i = 0; i < 40; i++) await Promise.resolve() }
const click = (button: any) => button.events.click({ currentTarget: button })
const escape = (h: ReturnType<typeof harness>) => h.elements['share-dialog'].events.cancel({ preventDefault() {} })

test('edit success rerender disconnects opener: Done and Escape restore same id/action, not another row action', async () => {
  for (const end of ['done', 'escape']) {
    const h = harness(); await settle()
    const original = h.actions().filter(b => b.textContent === '编辑')[1]!
    click(original)
    await h.elements['share-form'].events.submit({ preventDefault() {} }); await settle()
    expect(original.isConnected).toBe(false)
    const replacement = h.actions().filter(b => b.textContent === '编辑')[1]!
    expect(replacement).not.toBe(original)
    if (end === 'done') click(h.elements['share-cancel']); else escape(h)
    expect(h.active).toBe(replacement)
  }
})

test('filtered or deleted origin falls back to stable refresh button; cancel keeps connected origin', async () => {
  for (const missing of ['filtered', 'deleted', 'cancel']) {
    const h = harness(); await settle()
    const original = h.actions().find(b => b.textContent === (missing === 'deleted' ? '删除记录' : '编辑'))!
    click(original)
    if (missing === 'filtered') {
      await h.elements['share-form'].events.submit({ preventDefault() {} }); await settle()
      h.elements['share-search'].value = 'no match'; h.elements['share-search'].events.input()
      escape(h)
    } else if (missing === 'deleted') {
      // Refresh after a confirmed delete must not leave focus on the removed row.
      await h.elements['share-form'].events.submit({ preventDefault() {} }); await settle()
    } else escape(h)
    expect(h.active).toBe(missing === 'cancel' ? original : h.elements['share-refresh'])
  }
})

test('file create keeps connected trigger; late refresh after Escape never steals chosen focus', async () => {
  const h = harness(); await settle()
  click(h.target)
  await h.elements['share-form'].events.submit({ preventDefault() {} }); await settle()
  expect(h.target.isConnected).toBe(true)
  escape(h); expect(h.active).toBe(h.target)
  const edit = h.actions().find(b => b.textContent === '编辑')!
  click(edit); h.defer()
  await h.elements['share-form'].events.submit({ preventDefault() {} }); await settle()
  escape(h)
  h.elements['share-search'].focus()
  h.resolve(); await settle()
  expect(h.active).toBe(h.elements['share-search'])
})

test('pending success refresh after Done/Escape keeps restored edit button connected without moving focus elsewhere', async () => {
  for (const end of ['done', 'escape']) {
    const h = harness(); await settle()
    click(h.actions().filter(b => b.textContent === '编辑')[1])
    h.defer()
    await h.elements['share-form'].events.submit({ preventDefault() {} }); await settle()
    expect(h.pendingCount).toBe(1)
    if (end === 'done') click(h.elements['share-cancel']); else escape(h)
    const restored = h.active
    expect(restored.dataset.shareAction).toBe('update')
    expect(restored.isConnected).toBe(true)
    h.resolve(); await settle()
    expect(h.active).toBe(restored)
    expect(restored.isConnected).toBe(true)
    expect(h.elements['share-refresh'].disabled).toBe(false)
    click(h.elements['share-refresh']); await settle()
    expect(h.pendingCount).toBe(1)
    h.resolve(); await settle()
    expect(h.elements['share-refresh'].disabled).toBe(false)
  }
})

test('old refresh finally cannot clear ownership of a newer revision refresh', async () => {
  const h = harness(); await settle()
  click(h.actions().filter(b => b.textContent === '编辑')[1]); h.defer()
  await h.elements['share-form'].events.submit({ preventDefault() {} }); await settle()
  escape(h)
  click(h.elements['share-refresh']); await settle()
  expect(h.pendingCount).toBe(2)
  h.resolve(); await settle()
  click(h.elements['share-refresh']); await settle()
  expect(h.pendingCount).toBe(1)
  h.resolve(); await settle()
  click(h.elements['share-refresh']); await settle()
  expect(h.pendingCount).toBe(1)
  h.resolve(); await settle()
})

test('DOM pagination resets for search/filter/page size, keeps refresh page and clamps after delete', async () => {
  const h = harness(21); await settle()
  expect(h.actions().length).toBe(40)
  click(h.elements['share-page-next']); click(h.elements['share-page-next'])
  expect(h.elements['share-page-info'].textContent).toContain('3 / 3')
  expect(h.actions().length).toBe(4)
  click(h.elements['share-refresh']); await settle()
  expect(h.elements['share-page-info'].textContent).toContain('3 / 3')
  click(h.actions().find(b => b.textContent === '删除记录'))
  await h.elements['share-form'].events.submit({preventDefault(){}}); await settle()
  expect(h.elements['share-page-info'].textContent).toContain('2 / 2')
  h.elements['share-search'].value='Record 1';h.elements['share-search'].events.input()
  expect(h.elements['share-page-info'].textContent).toContain('1 / 2')
  click(h.elements['share-page-next'])
  h.elements['share-filter'].events.input()
  expect(h.elements['share-page-info'].textContent).toContain('1 / 2')
  h.elements['share-search'].value='';h.elements['share-search'].events.input()
  h.elements['share-page-size'].value='20';h.elements['share-page-size'].events.change()
  expect(h.actions().length).toBe(80)
  expect(h.elements['share-page-next'].disabled).toBe(true)
  h.elements['share-search'].value='not found';h.elements['share-search'].events.input()
  expect(h.elements['share-page-info'].textContent).toBe('共 0 条 · 1 / 1 页')
  expect(h.elements['share-page-prev'].disabled).toBe(true)
})
