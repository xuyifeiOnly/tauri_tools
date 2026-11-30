<script setup lang="ts">
import { computed, ref } from 'vue'
import { ChevronRight } from 'lucide-vue-next'
import SettingsFooter from './SettingsFooter.vue'
import { call, openAddress } from '../api'
import { useCopyFeedback } from '../composables/useCopyFeedback'
import type { Config, PortMapping } from '../types'
import {
  APP_PREFIX,
  MAX_APPS,
  appBase,
  appIssues,
  appLocalUrl,
  appPath,
  appPublicUrl,
  appShareUrl,
  appsBlocked,
  newShareKey,
  nextPort,
  nextRoute,
  normalizeRoute,
  shareState,
  shareStateText,
} from '../utils/appLinks'

const props = defineProps<{
  config: Config
  saved: Config
  state: { local: boolean; public: string }
  dirty: boolean
  busy: boolean
  restart: boolean
  saveLabel: string
}>()
const emit = defineEmits<{ save: []; start: []; error: [message: string] }>()

const expanded = ref(new Set<string>())
const probes = ref(new Map<string, { ok: boolean; text: string }>())
const probing = ref('')
/** 每条映射的分享有效期选择，0 表示永久；只影响下次生成，不直接改配置。 */
const shareDays = ref(new Map<string, number>())
const savedApps = computed(() => new Map(props.saved.apps.map(app => [app.id, app])))
const blocked = computed(() => appsBlocked(props.config))
const basePrefix = computed(() => appBase(props.config))
const { copy } = useCopyFeedback(message => emit('error', message))

function toggle(id: string) {
  if (expanded.value.has(id)) expanded.value.delete(id)
  else expanded.value.add(id)
}

function add() {
  if (props.config.apps.length >= MAX_APPS || props.busy) return
  const id = crypto.randomUUID()
  props.config.apps.push({
    id,
    name: '本地服务',
    localPort: nextPort(props.config),
    route: nextRoute(props.config),
    enabled: true,
    allowLan: false,
    accessKey: '',
    expiresAt: null,
  })
  expanded.value.add(id)
}

function stateLabel(app: PortMapping): string {
  const saved = savedApps.value.get(app.id)
  if (!saved) return '未保存'
  if (!saved.enabled) return '已停用'
  const access = shareState(saved) === 'active' ? '链接或管理员' : '需管理员认证'
  return `${saved.allowLan ? '允许局域网' : '仅本机'} · ${access}`
}

/* ---------- 分享 ---------- */

function daysOf(id: string): number {
  return shareDays.value.get(id) ?? 7
}

function setDays(id: string, days: number) {
  shareDays.value.set(id, days)
}

/** 只在本地改配置：密钥先落草稿，保存并重启后才真正生效。 */
function enableShare(app: PortMapping) {
  const days = daysOf(app.id)
  app.accessKey = newShareKey()
  app.expiresAt = days > 0 ? Math.floor(Date.now() / 1000) + days * 86400 : null
}

function regenerateShare(app: PortMapping) {
  enableShare(app)
}

function disableShare(app: PortMapping) {
  app.accessKey = ''
  app.expiresAt = null
}

/** 链接只对「已保存且密钥未被改动」的映射展示，避免复制出一条打不开的地址。 */
function shareUrlFor(app: PortMapping): string {
  const saved = savedApps.value.get(app.id)
  if (!saved || saved.accessKey !== app.accessKey) return ''
  return appShareUrl(props.saved, saved)
}

function shareBlockReason(app: PortMapping): string {
  if (shareUrlFor(app)) return ''
  if (app.accessKey !== (savedApps.value.get(app.id)?.accessKey ?? '')) return '保存并重启本地服务后生效'
  if (shareState(app) === 'expired') return '链接已过期，重新生成后才能使用'
  return blockReason(app, props.saved.publicOrigin ? 'public' : 'local')
}

/** 链接区在生成前/过期后没有可复制的地址，这里说明原因而不是留空。 */
function shareHint(app: PortMapping): string {
  if (shareState(app) === 'expired') return '链接已过期，重新生成后才能使用'
  return '保存并重启本地服务后生成链接'
}

async function openShare(app: PortMapping) {
  const url = shareUrlFor(app)
  if (!url) return emit('error', shareBlockReason(app) || '请先保存此映射')
  try {
    await openAddress(url)
  } catch (error) {
    emit('error', String(error))
  }
}

function issueText(app: PortMapping): string {
  return appIssues(props.config, app).join('；')
}

function routeHint(app: PortMapping): string {
  const route = normalizeRoute(app.route)
  return route ? `生效路径：${APP_PREFIX}/${route}/` : `路径不能为空，位于 ${APP_PREFIX}/ 之后`
}

/** 打开地址只走已保存的配置，避免用未保存草稿拼出打不开的链接。 */
function blockReason(app: PortMapping, channel: 'local' | 'public'): string {
  const saved = savedApps.value.get(app.id)
  if (!saved) return '请先保存此映射'
  if (!saved.enabled) return '此映射未启用'
  if (!props.state.local) return '请先启动本地服务'
  if (channel === 'public' && !props.saved.publicOrigin) return '请先设置并保存公网源站'
  if (channel === 'public' && props.state.public !== '可访问') return '公网尚未确认可达'
  return ''
}

function resolved(app: PortMapping): PortMapping {
  return savedApps.value.get(app.id) ?? app
}

function urlOf(app: PortMapping, channel: 'local' | 'public'): string {
  const target = resolved(app)
  return channel === 'local' ? appLocalUrl(props.saved, target) : appPublicUrl(props.saved, target)
}

async function open(app: PortMapping, channel: 'local' | 'public') {
  const reason = blockReason(app, channel)
  if (reason) return emit('error', reason)
  try {
    await openAddress(urlOf(app, channel))
  } catch (error) {
    emit('error', String(error))
  }
}

async function probe(app: PortMapping) {
  if (probing.value || props.busy) return
  probing.value = app.id
  try {
    const port = Number(app.localPort)
    const ok = await call<boolean>('check_port', { port })
    probes.value.set(app.id, ok
      ? { ok: true, text: `127.0.0.1:${port} 可连接` }
      : { ok: false, text: `127.0.0.1:${port} 无响应，请确认服务已启动` })
  } catch (error) {
    probes.value.delete(app.id)
    emit('error', String(error))
  } finally {
    probing.value = ''
  }
}
</script>

<template>
  <section class="workspace-panel">
    <div class="section-head workspace-heading">
      <div>
        <h2>端口映射</h2>
        <p class="muted">把本机正在运行的服务接进同一个入口，默认与目录共用管理员认证和局域网开关；需要给外部的人看时，再生成一条分享链接。</p>
      </div>
      <button class="primary" :disabled="busy || config.apps.length >= MAX_APPS" @click="add">添加端口</button>
    </div>
    <div class="scroll-region" tabindex="0" role="region" aria-label="端口映射列表">
      <div v-if="!config.apps.length" class="empty panel">
        尚未添加端口映射。适合把本机开发中的网页或接口临时开放出去，例如 3000 端口的预览页。
      </div>
      <article v-for="app in config.apps" :key="app.id" class="panel app-item">
        <div class="app-head">
          <button class="app-toggle" :aria-expanded="expanded.has(app.id)" :aria-controls="`app-${app.id}`" @click="toggle(app.id)">
            <ChevronRight :size="18" class="app-chevron" :class="{ expanded: expanded.has(app.id) }" aria-hidden="true" />
            <span class="app-summary">
              <strong>{{ app.name.trim() || '未命名服务' }}</strong>
              <span class="app-target">127.0.0.1:{{ app.localPort || '—' }} → {{ appPath(config, app) }}</span>
            </span>
            <span class="app-toggle-text">{{ expanded.has(app.id) ? '收起' : '展开' }}</span>
          </button>
          <span class="app-state" :class="{ 'app-state-new': !savedApps.has(app.id) }">{{ stateLabel(app) }}</span>
          <label class="inline app-enabled"><input v-model="app.enabled" :disabled="busy" type="checkbox" :aria-label="`${app.name || '未命名服务'}启用`">启用</label>
        </div>
        <div v-show="expanded.has(app.id)" :id="`app-${app.id}`" class="app-body">
          <div class="fields">
            <label>显示名称<input v-model="app.name" :disabled="busy" maxlength="120" placeholder="例如 开发预览"></label>
            <label>本地端口<input v-model.number="app.localPort" :disabled="busy" type="number" min="1024" max="65535" placeholder="3000"><small>本机正在监听的端口，不会自动启动该服务</small></label>
            <div class="wide">
              <label :for="`route-${app.id}`">访问地址</label>
              <div class="row route-row">
                <span class="route-fixed">{{ basePrefix }}/</span>
                <input :id="`route-${app.id}`" v-model="app.route" :disabled="busy" placeholder="app-1" aria-describedby="route-hint">
                <span class="route-fixed">/</span>
                <button :disabled="busy || probing === app.id" @click="probe(app)">{{ probing === app.id ? '检测中…' : '检测本机服务' }}</button>
              </div>
              <small id="route-hint" class="route-hint">
                {{ routeHint(app) }}
                <span v-if="probes.get(app.id)" class="probe" :class="probes.get(app.id)!.ok ? 'probe-ok' : 'probe-fail'">{{ probes.get(app.id)!.text }}</span>
              </small>
            </div>
            <div class="wide lan-setting">
              <label class="lan-toggle"><input v-model="app.allowLan" :disabled="busy" type="checkbox"><span>允许局域网访问</span></label>
              <span class="lan-hint">保存并重启服务后生效</span>
            </div>
          </div>
          <p v-if="issueText(app)" class="app-issue" role="alert">{{ issueText(app) }}</p>
          <details class="app-links">
            <summary>访问地址 · 需管理员认证 <small>使用已保存的配置</small></summary>
            <div class="link-row">
              <div><strong>本机</strong><small class="link-url">{{ urlOf(app, 'local') }}</small></div>
              <button :disabled="busy || !!blockReason(app, 'local')" @click="open(app, 'local')">打开 ↗</button>
              <button :disabled="busy || !!blockReason(app, 'local')" @click="copy(urlOf(app, 'local'), '本机地址已复制')">复制</button>
            </div>
            <div class="link-row">
              <div><strong>公网</strong><small class="link-url">{{ urlOf(app, 'public') || '需先配置并保存公网源站' }}</small></div>
              <button :disabled="busy || !!blockReason(app, 'public')" @click="open(app, 'public')">打开 ↗</button>
              <button :disabled="busy || !!blockReason(app, 'public')" @click="copy(urlOf(app, 'public'), '公网地址已复制')">复制</button>
            </div>
            <p class="muted app-link-note">{{ blockReason(app, 'public') || '公网入口需隧道已连接且验证可达。' }}</p>
          </details>
          <div class="app-share">
            <div class="share-head">
              <strong>分享</strong>
              <span class="share-state" :class="{ 'share-state-off': shareState(app) === 'off', 'share-state-bad': shareState(app) === 'expired' }">{{ shareStateText(app) }}</span>
            </div>
            <div v-if="!app.accessKey" class="share-setup">
              <label class="share-days">有效期
                <select :value="daysOf(app.id)" :disabled="busy" @change="setDays(app.id, Number(($event.target as HTMLSelectElement).value))">
                  <option :value="0">永久</option>
                  <option :value="1">1 天</option>
                  <option :value="7">7 天</option>
                  <option :value="30">30 天</option>
                </select>
              </label>
              <button :disabled="busy" @click="enableShare(app)">生成分享链接</button>
            </div>
            <template v-else>
              <div class="link-row share-link">
                <div><small class="link-url">{{ shareUrlFor(app) || shareHint(app) }}</small></div>
                <button :disabled="busy || !shareUrlFor(app)" @click="openShare(app)">打开 ↗</button>
                <button :disabled="busy || !shareUrlFor(app)" @click="copy(shareUrlFor(app), '分享链接已复制')">复制</button>
              </div>
              <div class="row share-actions">
                <button :disabled="busy" @click="regenerateShare(app)">重新生成</button>
                <button class="danger" :disabled="busy" @click="disableShare(app)">关闭分享</button>
                <span class="muted share-note">{{ shareBlockReason(app) || '链接只带密钥，首次打开后由网关换成仅对本应用生效的 Cookie。' }}</span>
              </div>
            </template>
          </div>
          <button class="danger" :disabled="busy" @click="config.apps = config.apps.filter(item => item.id !== app.id)">移除映射</button>
        </div>
      </article>
      <details class="panel app-tips">
        <summary>使用前提与限制</summary>
        <p class="muted">只代理 HTTP。应用需支持子路径部署，例如 Vite 设置 <code>base: '{{ basePrefix }}/'</code>、Next 设置 <code>basePath</code>，否则页面里的静态资源会 404。</p>
        <p class="muted">暂不支持 WebSocket，Vite HMR、socket.io 这类实时连接会失败，但页面本身可以正常访问。目标端口只从这里的配置读取，不接受 URL 参数。</p>
        <p class="muted">分享链接等同于一把钥匙：拿到链接的人无需账号即可访问该服务，只作用于这一条映射。关闭分享或重新生成会立即让旧链接和已发出的 Cookie 失效；过期后同样失效。</p>
      </details>
    </div>
    <SettingsFooter
      :label="saveLabel"
      :dirty="dirty"
      :busy="busy"
      :running="state.local"
      :restart="restart"
      :blocked="blocked"
      :blocked-reason="blocked ? '端口映射有未解决的问题，修正后才能保存。' : ''"
      @save="emit('save')"
      @start="emit('start')"
    />
  </section>
</template>

<style scoped>
.app-item.panel { padding: 4px 12px; margin-bottom: 8px; }
.app-head { display: flex; align-items: center; gap: 16px; }
.app-toggle { display: flex; align-items: center; gap: 10px; flex: 1; min-width: 0; padding: 4px 0; border: 0; background: transparent; text-align: left; min-height: 44px; }
.app-toggle:hover { background: var(--muted); }
.app-summary { display: flex; align-items: baseline; gap: 14px; flex: 1; min-width: 0; }
.app-summary strong, .app-target { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.app-target { color: var(--secondary); font-size: 12px; }
.app-toggle-text { color: var(--secondary); font-size: 12px; flex-shrink: 0; }
.app-chevron { flex-shrink: 0; color: var(--secondary); }
.app-chevron.expanded { transform: rotate(90deg); }
.app-state { color: var(--secondary); font-size: 12px; flex-shrink: 0; }
.app-state.app-state-new { color: var(--accent); }
.app-enabled { flex-shrink: 0; }
.app-body { padding: 12px 0; margin-top: 4px; border-top: 1px solid var(--border); }
.app-body .fields { gap: 12px 16px; margin: 0 0 12px; }
.route-row { margin-top: 7px; }.route-fixed { color: var(--secondary); font-size: 12px; white-space: nowrap; }
.route-hint { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; margin-top: 7px; }
.probe { font-weight: 400; }
.probe-ok { color: #187348; }
.probe-fail { color: var(--danger); }
.dark .probe-ok { color: #6dcea8; }
.app-issue { color: var(--danger); font-size: 12px; margin: 0 0 12px; overflow-wrap: anywhere; }
.app-links { border-top: 1px solid var(--border); padding: 12px 0; }
.app-share { border-top: 1px solid var(--border); padding: 12px 0; }
.share-head { display: flex; align-items: baseline; flex-wrap: wrap; gap: 10px; }
.share-state { color: var(--secondary); font-size: 12px; }
.share-state-bad { color: var(--danger); }
.share-setup { display: flex; align-items: center; flex-wrap: wrap; gap: 12px; margin-top: 10px; }
.share-days { display: flex; align-items: center; gap: 8px; }
.share-days select { width: auto; min-width: 96px; }
.share-link { margin-top: 10px; }
.share-actions { margin-top: 10px; }
.share-note { font-size: 12px; margin: 0; }
.app-links summary { cursor: pointer; }
.app-links summary small { display: inline; margin-left: 8px; }
.link-row { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; align-items: center; gap: 8px; margin-top: 10px; }
.link-url { overflow-wrap: anywhere; }
.app-link-note { font-size: 12px; margin: 10px 0 0; }
.app-tips { padding: 14px 16px; margin-bottom: 0; }.app-tips summary { cursor: pointer; font-weight: 600; }
.app-tips p { font-size: 12px; line-height: 1.6; margin: 10px 0 0; overflow-wrap: anywhere; }
.app-tips code { font-size: 11px; padding: 1px 4px; border-radius: 4px; background: var(--muted); }
.app-body .danger { margin-top: 4px; }
</style>
