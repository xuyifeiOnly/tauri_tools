import type { Config, PortMapping } from '../types'

/** 与后端 config::APP_PREFIX 保持一致：端口映射统一挂在访问前缀下的 /_app/<route>/。 */
export const APP_PREFIX = '_app'
export const RESERVED_APP_ROUTES = ['_health', '_share', APP_PREFIX] as const
export const MAX_APPS = 20
const SEGMENT = /^[A-Za-z0-9_-]+$/

export function segmentValid(value: string): boolean {
  return SEGMENT.test(value)
}

export function normalizeRoute(value: string): string {
  return value.trim().replace(/^\/+|\/+$/g, '')
}

function trimBase(basePath: string): string {
  const trimmed = basePath.trim().replace(/\/+$/, '')
  if (!trimmed) return ''
  return trimmed.startsWith('/') ? trimmed : `/${trimmed}`
}

/** 端口映射所在的固定前缀，例如 /my_mac/_app */
export function appBase(config: Pick<Config, 'basePath'>): string {
  return `${trimBase(config.basePath)}/${APP_PREFIX}`
}

/** 公网/本机共用的路径前缀，例如 /my_mac/_app/web/ */
export function appPath(config: Pick<Config, 'basePath'>, app: PortMapping): string {
  return `${appBase(config)}/${normalizeRoute(app.route)}/`
}

export function appPublicUrl(config: Pick<Config, 'basePath' | 'publicOrigin'>, app: PortMapping): string {
  if (!config.publicOrigin) return ''
  return `${config.publicOrigin.replace(/\/+$/, '')}${appPath(config, app)}`
}

export function appLocalUrl(config: Pick<Config, 'basePath' | 'localPort'>, app: PortMapping): string {
  return `http://127.0.0.1:${config.localPort}${appPath(config, app)}`
}

/** 新增映射时的默认地址，避开已有映射。 */
export function nextRoute(config: Pick<Config, 'apps'>): string {
  let n = 1
  while (config.apps.some(app => normalizeRoute(app.route) === `app-${n}`)) n++
  return `app-${n}`
}

/** 新增映射时的默认端口，避开网关自身端口与已有映射。 */
export function nextPort(config: Pick<Config, 'apps' | 'localPort' | 'remotePort'>): number {
  const taken = new Set([config.localPort, config.remotePort, ...config.apps.map(app => app.localPort)])
  let port = 3000
  while (taken.has(port)) port++
  return port
}

/**
 * 前端先算一遍规则，能当场指出「端口和本地服务相同」「地址重复」这类后端只会给通用报错的场景。
 * 后端 validate() 仍是最终裁决，这里只负责把话说清楚。
 */
export function appIssues(config: Config, app: PortMapping): string[] {
  const issues: string[] = []
  const route = normalizeRoute(app.route)
  const name = app.name.trim()

  if (!name) issues.push('请填写显示名称')
  else if (name.length > 120) issues.push('显示名称最多 120 个字符')

  const port = Number(app.localPort)
  if (!Number.isInteger(port) || port < 1024 || port > 65535) issues.push('本地端口须为 1024–65535 的整数')
  else if (port === config.localPort) issues.push('不能与本机共享入口端口相同')
  else if (config.apps.some(other => other.id !== app.id && Number(other.localPort) === port)) issues.push('本地端口与其他映射重复')

  if (!route) issues.push('请填写访问地址')
  else if (!segmentValid(route)) issues.push('访问地址只能包含字母、数字、- 和 _')
  else if ((RESERVED_APP_ROUTES as readonly string[]).includes(route)) issues.push('该访问地址为保留路径')
  else if (config.apps.some(other => other.id !== app.id && normalizeRoute(other.route) === route)) issues.push('访问地址与其他映射重复')

  if (app.accessKey && !shareKeyValid(app.accessKey)) issues.push('分享密钥格式不合法，请重新生成')

  return issues
}

export function appsBlocked(config: Config): boolean {
  return config.apps.some(app => appIssues(config, app).length > 0)
}

/* ---------- 分享链接 ---------- */

/** 与后端 config::validate 一致：24–128 位 URL 安全字符。 */
const SHARE_KEY = /^[A-Za-z0-9_-]{24,128}$/

/** 32 字节随机密钥，base64url 无填充（43 字符）。 */
export function newShareKey(): string {
  const bytes = new Uint8Array(32)
  crypto.getRandomValues(bytes)
  return btoa(String.fromCharCode(...bytes))
    .replace(/\+/g, '-')
    .replace(/\//g, '_')
    .replace(/=+$/, '')
}

export function shareKeyValid(value: string): boolean {
  return SHARE_KEY.test(value)
}

export type ShareState = 'off' | 'active' | 'expired'

/** 密钥清空即视为关闭分享；过期后链接和已发出的 Cookie 一起失效。 */
export function shareState(app: PortMapping, nowSeconds = Math.floor(Date.now() / 1000)): ShareState {
  if (!shareKeyValid(app.accessKey)) return 'off'
  if (app.expiresAt != null && nowSeconds >= app.expiresAt) return 'expired'
  return 'active'
}

/** 分享链接：只带密钥这一项参数，首次访问后由网关换成 Cookie。 */
export function appShareUrl(
  config: Pick<Config, 'basePath' | 'publicOrigin' | 'localPort'>,
  app: PortMapping,
): string {
  if (shareState(app) !== 'active') return ''
  const origin = config.publicOrigin
    ? appPublicUrl(config as Pick<Config, 'basePath' | 'publicOrigin'>, app)
    : appLocalUrl(config, app)
  return origin ? `${origin}?k=${encodeURIComponent(app.accessKey)}` : ''
}

/** 把秒级时间戳写成 YYYY-MM-DD HH:mm，与界面其他时间一致。 */
function stamp(seconds: number): string {
  const d = new Date(seconds * 1000)
  const p = (n: number) => String(n).padStart(2, '0')
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`
}

export function shareStateText(app: PortMapping, nowSeconds = Math.floor(Date.now() / 1000)): string {
  switch (shareState(app, nowSeconds)) {
    case 'off':
      return '未开启 · 目前只有管理员能打开'
    case 'expired':
      return '链接已过期，重新生成后才能继续访问'
    default:
      return app.expiresAt == null ? '永久有效 · 拿到链接的人无需账号' : `${stamp(app.expiresAt)} 失效`
  }
}
