import { expect, test } from 'bun:test'
import { appBase, appIssues, appLocalUrl, appPath, appPublicUrl, appShareUrl, appsBlocked, newShareKey, nextPort, nextRoute, shareState, shareStateText } from '../src/utils/appLinks'
import { defaults } from '../src/types'
import type { PortMapping } from '../src/types'

const app: PortMapping = { id: 'web', name: '开发预览', localPort: 3000, route: 'web', enabled: true, allowLan: false, accessKey: '', expiresAt: null }
const KEY = 'a'.repeat(43)
const config = { ...defaults, publicOrigin: 'https://example.com/', localPort: 20005, apps: [app] }

test('builds prefixed paths from basePath, tolerating stray slashes', () => {
  expect(appBase(config)).toBe('/my_mac/_app')
  expect(appPath(config, app)).toBe('/my_mac/_app/web/')
  expect(appPath({ ...config, basePath: '/my_mac/' }, app)).toBe('/my_mac/_app/web/')
  expect(appPath({ ...config, basePath: '' }, app)).toBe('/_app/web/')
  expect(appPath(config, { ...app, route: ' /web/ ' })).toBe('/my_mac/_app/web/')
  expect(appPublicUrl(config, app)).toBe('https://example.com/my_mac/_app/web/')
  expect(appPublicUrl({ ...config, publicOrigin: '' }, app)).toBe('')
  expect(appLocalUrl(config, app)).toBe('http://127.0.0.1:20005/my_mac/_app/web/')
})

test('suggests unique defaults without clashing with the gateway ports', () => {
  expect(nextRoute({ apps: [] })).toBe('app-1')
  expect(nextRoute({ apps: [app, { ...app, id: 'b', route: 'app-1' }] })).toBe('app-2')
  expect(nextPort({ apps: [], localPort: 20005, remotePort: 18790 })).toBe(3000)
  expect(nextPort({ apps: [app], localPort: 20005, remotePort: 18790 })).toBe(3001)
  expect(nextPort({ apps: [app], localPort: 3000, remotePort: 3001 })).toBe(3002)
})

test('flags the conflicts the backend would only report generically', () => {
  expect(appIssues(config, app)).toEqual([])
  expect(appIssues(config, { ...app, name: '  ' })).toContain('请填写显示名称')
  expect(appIssues(config, { ...app, localPort: 20005 })).toContain('不能与本机共享入口端口相同')
  expect(appIssues(config, { ...app, localPort: 80 })).toContain('本地端口须为 1024–65535 的整数')
  expect(appIssues(config, { ...app, route: '_app' })).toContain('该访问地址为保留路径')
  expect(appIssues(config, { ...app, route: 'a/b' })).toContain('访问地址只能包含字母、数字、- 和 _')
  expect(appIssues({ ...config, apps: [app, { ...app, id: 'dup' }] }, { ...app, id: 'dup' })).toContain('访问地址与其他映射重复')
  expect(appIssues({ ...config, apps: [app, { ...app, id: 'dup', route: 'other' }] }, { ...app, id: 'dup', route: 'other' })).toContain('本地端口与其他映射重复')
  expect(appsBlocked(config)).toBe(false)
  expect(appsBlocked({ ...config, apps: [{ ...app, route: '_share' }] })).toBe(true)
})

test('generates url-safe share keys and rejects hand-edited ones', () => {
  const key = newShareKey()
  expect(key).toHaveLength(43)
  expect(key).toMatch(/^[A-Za-z0-9_-]+$/)
  expect(newShareKey()).not.toBe(key)
  expect(appIssues(config, { ...app, accessKey: 'too-short' })).toContain('分享密钥格式不合法，请重新生成')
  expect(appIssues(config, { ...app, accessKey: KEY })).toEqual([])
})

test('share url stays hidden until the key is saved and alive', () => {
  const now = 1_800_000_000
  expect(appShareUrl(config, { ...app, accessKey: KEY })).toBe(`https://example.com/my_mac/_app/web/?k=${KEY}`)
  // Falls back to the local gateway when no public origin is configured yet.
  expect(appShareUrl({ ...config, publicOrigin: '' }, { ...app, accessKey: KEY })).toBe(`http://127.0.0.1:20005/my_mac/_app/web/?k=${KEY}`)
  expect(appShareUrl(config, app)).toBe('')
  // An expired ticket must not produce a link that fails in the visitor's face.
  expect(appShareUrl(config, { ...app, accessKey: KEY, expiresAt: 1_700_000_000 })).toBe('')
  expect(shareState({ ...app, accessKey: KEY }, now)).toBe('active')
  expect(shareState({ ...app, accessKey: KEY, expiresAt: now }, now)).toBe('expired')
  expect(shareState(app, now)).toBe('off')
})

test('describes the share state in local time', () => {
  const end = new Date(2026, 0, 2, 9, 5, 0)
  const app2: PortMapping = { ...app, accessKey: KEY, expiresAt: Math.floor(end.getTime() / 1000) }
  expect(shareStateText(app2, Math.floor(end.getTime() / 1000) - 1)).toBe('2026-01-02 09:05 失效')
  expect(shareStateText(app2, Math.floor(end.getTime() / 1000))).toContain('已过期')
  expect(shareStateText({ ...app, accessKey: KEY })).toContain('永久有效')
  expect(shareStateText(app)).toContain('未开启')
})
