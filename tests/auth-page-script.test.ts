import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

const script = readFileSync(new URL('../src-tauri/src/auth_page.js', import.meta.url), 'utf8')
describe('auth page progressive enhancement (DOM mock, not browser acceptance)', () => {
  test('toggle, native submit feedback, retry and history cleanup', () => {
    const events: Record<string, (event?: any) => void> = {}
    const windowEvents: Record<string, (event?: any) => void> = {}
    const attrs: Record<string, string> = {}
    const password = { type: 'password', value: 'manager-autofill' }
    const submit = { textContent: '访问分享' }
    const status = { textContent: '' }
    const toggle = { hidden: true, textContent: '显示', setAttribute: (key: string, value: string) => { attrs[key] = value }, addEventListener: (_: string, fn: () => void) => { events.toggle = fn } }
    const form = { querySelector: () => submit, setAttribute: (key: string, value: string) => { attrs[key] = value }, removeAttribute: (key: string) => { delete attrs[key] }, addEventListener: (name: string, fn: () => void) => { events[name] = fn } }
    runInNewContext(script, {
      document: { querySelector: () => form, getElementById: (id: string) => ({ password, 'toggle-password': toggle, 'submit-status': status })[id] },
      window: { addEventListener: (name: string, fn: () => void) => { windowEvents[name] = fn } },
    })
    windowEvents.pageshow({ persisted: false })
    expect(password.value).toBe('manager-autofill')
    expect(toggle.hidden).toBe(false)
    events.toggle()
    expect(password.type).toBe('text')
    expect(attrs['aria-pressed']).toBe('true')
    events.input()
    expect(password.type).toBe('text')
    events.submit()
    expect(password.type).toBe('password')
    expect(password.value).toBe('manager-autofill')
    expect(attrs['aria-busy']).toBe('true')
    expect(submit.textContent).toBe('正在验证…')
    expect('disabled' in submit).toBe(false)
    events.input()
    expect(attrs['aria-busy']).toBeUndefined()
    expect(submit.textContent).toBe('访问分享')
    windowEvents.pagehide()
    expect(password.value).toBe('')
    password.value = 'restored'
    windowEvents.pageshow({ persisted: true })
    expect(password.value).toBe('')
    expect(attrs['aria-pressed']).toBe('false')
  })
  test('unavailable page has no enhancement dependency', () => {
    expect(() => runInNewContext(script, { document: { querySelector: () => null } })).not.toThrow()
  })
  test('only administrator workspace hash survives native action without changing path/query', () => {
    for (const [admin, hash, expected] of [[true, '#suixiang-shares', '#suixiang-shares'], [false, '#suixiang-shares', ''], [true, '#evil', '']] as const) {
      const events: any = {}, input = { value: '', type: 'password' }
      const button = { textContent: '登录', setAttribute() {}, addEventListener() {} }
      const form: any = { action: 'https://safe.invalid/my_mac/?q=1', querySelector: () => button, addEventListener: (n: string, f: any) => { events[n] = f }, setAttribute() {} }
      runInNewContext(script, {
        URL, location: { hash, href: 'https://safe.invalid/my_mac/' + hash, origin: 'https://safe.invalid' },
        document: { querySelector: () => form, getElementById: (id: string) => id === 'username' ? admin : id === 'password' ? input : button },
        window: { addEventListener() {} },
      })
      events.submit()
      expect(form.action).toBe('https://safe.invalid/my_mac/?q=1' + expected)
    }
  })
})
