<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, shallowRef } from 'vue'
import type { Config } from '../types'
import type { NewShare, ShareTarget, ShareView, UpdateShare } from '../accessTypes'
import { call } from '../api'
import { useShareManagement, shareUnavailableReason } from '../composables/useShareManagement'
import { useToast } from '../composables/useToast'
import ShareEditor from './ShareEditor.vue'
import { useCopyFeedback } from '../composables/useCopyFeedback'
import { useShareDelivery } from '../composables/useShareDelivery'
import { useShareReceipt } from '../composables/useShareReceipt'
import { chooseShareLink, shareLinkReason, type LinkState } from '../utils/shareLinks'
import { formatExpiry } from '../utils/shareExpiry'
import { openAddress } from '../api'
const props=defineProps<{saved:Config;state:LinkState;target?:ShareTarget}>()
const emit=defineEmits<{consumed:[]}>()
const {show}=useToast()
const {copy}=useCopyFeedback(()=>show('复制失败，请检查剪贴板权限'))
const delivery=useShareDelivery({config:()=>props.saved,command:call,copy,open:openAddress,error:message=>show(message)})
const {busy:delivering,choosing,ips}=delivery
const {receipt,clear:clearReceipt,saved:saveReceipt}=useShareReceipt()
const now=shallowRef(Math.floor(Date.now()/1000))
const receiptLink=computed(()=>receipt.value?chooseShareLink(props.saved,receipt.value.share,props.state,[],now.value).link:'')
let clock:ReturnType<typeof setInterval>|undefined
function nextOperation(){clearReceipt();delivery.cancel()}
const management=useShareManagement(call,message=>show(message))
const {status,shares,loading,pending,error}=management
const admin=reactive({username:'',password:''})
const editor=shallowRef<{target?:ShareTarget;existing?:ShareView}|null>(props.target?{target:props.target}:null)
const mappings=computed(()=>props.saved.mappings.filter(m=>m.enabled))
function newShare(){nextOperation();editor.value={}}
function editShare(share:ShareView){nextOperation();editor.value={existing:share}}
async function refresh(){nextOperation();await management.refresh()}
async function setAdmin(){
  if(pending.value)return
  nextOperation()
  if(!admin.username.trim()||admin.username.includes(':')||/[\x00-\x1f\x7f]/.test(admin.username)||[...admin.password].length<8){show('请输入有效用户名（不含冒号或控制字符）和至少 8 位密码');return}
  if(await management.setAdmin(admin.username,admin.password)){admin.password='';show('管理员认证已更新，服务无需重启','success')}
}
async function saveShare(input:NewShare|UpdateShare){
  clearReceipt()
  const result=editor.value?.existing?await management.update(editor.value.existing.id,input as UpdateShare):await management.create(input as NewShare)
  if(result){saveReceipt(result,input);editor.value=null;show('分享已保存，可复制独立链接','success')}
}
async function revoke(share:ShareView){nextOperation();if(!confirm(`撤销“${share.name}”？此操作不可恢复，已有下载无法追回。`))return;if(await management.revoke(share.id))show('分享已撤销','success')}
async function remove(share:ShareView){nextOperation();if(!confirm(`删除“${share.name}”的分享记录？不会删除磁盘文件。`))return;if(await management.remove(share.id))show('分享记录已删除','success')}
function stateLabel(share:ShareView){
  const blocked=shareUnavailableReason(share,now.value)
  if(blocked)return blocked.replace('，不可复制','')
  const mapping=props.saved.mappings.find(m=>m.id===share.binding.mappingId)
  return !mapping?.enabled||mapping.localPath!==share.binding.rootPath?'映射失效':'有效（目标存在性以访问时为准）'
}
function localReason(share:ShareView){return shareLinkReason('local',props.saved,props.saved.mappings.find(m=>m.id===share.binding.mappingId),share,props.state,now.value)}
function copyReason(share:ShareView){
  const mapping=props.saved.mappings.find(m=>m.id===share.binding.mappingId)
  const publicReason=shareLinkReason('public',props.saved,mapping,share,props.state,now.value)
  // Adapter availability is discovered on demand, never fabricated for preview.
  return publicReason?shareLinkReason('lan',props.saved,mapping,share,props.state,now.value):chooseShareLink(props.saved,share,props.state,[],now.value).reason
}
function warning(share:ShareView){return chooseShareLink(props.saved,share,props.state,[],now.value).warning||(!copyReason(share)&&props.state.public!=='可访问')}
onMounted(async()=>{clock=setInterval(()=>{now.value=Math.floor(Date.now()/1000)},1000);emit('consumed');await management.refresh();admin.username=status.value?.username||''})
onUnmounted(()=>{if(clock)clearInterval(clock);clearReceipt();delivery.dispose();admin.password='';management.dispose()})
</script>
<template>
  <section class="workspace-panel">
    <div class="section-head workspace-heading"><div><h2>分享管理</h2><p class="muted">普通入口统一保护，独立分享仅开放选定范围。</p></div><button :disabled="loading||pending" @click="refresh">刷新</button></div>
    <section class="panel admin-panel workspace-heading" aria-labelledby="admin-title">
      <div class="row"><h3 id="admin-title">普通入口保护</h3><span class="tag">{{status?.configured?'管理员认证已就绪':status?'尚未配置管理员认证':'认证状态未读取'}}</span></div>
      <p v-if="status?.error" role="alert" class="access-error">{{status.error}}。请检查权限文件后重启；不会自动覆盖损坏记录。</p>
      <p v-else-if="status&&!status.configured" class="muted">请先设置管理员账号。设置前普通内容入口拒绝访问，不会匿名开放。</p>
      <form @submit.prevent="setAdmin"><div class="fields"><label>管理员用户名<input v-model="admin.username" :disabled="pending||!!status?.error" autocomplete="username" required maxlength="120"></label><label>新管理员密码<input v-model="admin.password" :disabled="pending||!!status?.error" type="password" autocomplete="new-password" required minlength="8"></label></div><button :disabled="pending||!status||!!status.error" type="submit">{{pending?'正在提交…':status?.configured?'更新管理员认证':'设置管理员认证'}}</button></form>
      <p class="muted">所有原链接均需管理员认证；原每目录密码保留但不再叠加。权限变更不保存配置草稿、不停止本地服务或 SSH。</p>
      <p class="risk-note">HTTP（含本机、LAN 和公网）不提供传输加密，密码、分享 token 和内容可能被截获。建议使用 HTTPS；SSH 不加密访问者到公网服务器这一段。</p>
    </section>
    <div class="section-head workspace-heading"><h3>独立分享 · {{shares.length}}</h3><button class="primary" :disabled="pending||!mappings.length||!status||!!status.error" @click="newShare">创建分享</button></div>
    <p v-if="!mappings.length" class="muted">请先保存并启用一个目录映射。此处不会隐式保存目录草稿。</p>
    <section v-if="receipt" class="panel workspace-heading receipt" aria-label="本次分享保存结果">
      <strong>已保存：{{receipt.share.name}}</strong><p class="muted">链接与密码分开复制。接收者只需输入分享密码，无需用户名；密码仅本次可用，下次操作或离开清除。</p>
      <p v-if="receiptLink" class="muted">{{receiptLink}}</p><p v-else class="muted">{{copyReason(receipt.share)||'复制时查询真实局域网地址；多网卡需选择，不提供回环分发地址。'}}</p>
      <div class="row"><button :disabled="delivering||!!copyReason(receipt.share)" :title="copyReason(receipt.share)" @click="delivery.deliver(receipt.share)">复制链接</button><button v-if="receipt.password" @click="copy(receipt.password,'本次分享密码已复制')">复制本次密码</button><button @click="nextOperation">清除结果</button></div>
    </section>
    <div class="scroll-region" tabindex="0" role="region" aria-label="独立分享列表" :aria-busy="loading">
      <p v-if="loading" role="status" class="muted">正在读取分享…</p><p v-if="error" class="access-error" role="alert">{{error}}</p><p v-if="!loading&&!shares.length" class="muted">暂无分享。创建后可独立改密、改期或撤销。</p>
      <article v-for="share in shares" :key="share.id" class="panel share-row"><div class="share-details"><strong>{{share.name}}</strong><p>{{share.binding.kind==='file'?'单文件':'文件夹'}} · {{saved.mappings.find(m=>m.id===share.binding.mappingId)?.name||'已移除映射'}} / {{share.binding.relative||'根目录'}}</p><small>{{stateLabel(share)}} · {{share.passwordProtected?'有密码（仅需密码）':'无密码'}} · {{formatExpiry(share.expiresAt)}}</small><p v-if="copyReason(share)" class="muted">{{copyReason(share)}}</p><p v-else-if="warning(share)" class="risk-note">HTTP 明文传输，token、密码和内容可能被截获；建议 HTTPS。</p></div><div class="row"><button :disabled="pending||delivering||!!copyReason(share)" :title="copyReason(share)||'优先已验证公网，否则选择可用局域网地址'" @click="delivery.deliver(share)">复制链接</button><button :disabled="pending||delivering||!!localReason(share)" :title="localReason(share)||'本机测试，不用于分发'" @click="delivery.deliver(share,true)">本机打开</button><button :disabled="pending||share.revoked" @click="editShare(share)">编辑</button><button :disabled="pending||share.revoked" @click="revoke(share)">撤销</button><button class="danger" :disabled="pending" @click="remove(share)">删除记录</button></div>
      <div v-if="choosing?.id===share.id" class="row ip-picker" role="group" aria-label="选择局域网地址"><span>选择接收设备可达的 IP（HTTP 不加密）</span><button v-for="ip in ips" :key="ip" :disabled="delivering||!!copyReason(share)" @click="delivery.deliver(share,false,ip)">{{ip}}</button><button @click="nextOperation">取消</button></div></article>
    </div>
    <ShareEditor v-if="editor" :mappings="mappings" :target="editor.target" :existing="editor.existing" :busy="pending" :error="error" @close="editor=null" @submit="saveShare" />
  </section>
</template>
<style scoped>
.ip-picker { flex-basis:100%; flex-wrap:wrap; font-size:12px; }.receipt { padding:10px 12px; overflow-wrap:anywhere; }.receipt p { margin:6px 0; font-size:12px; }.receipt .row { flex-wrap:wrap; gap:8px; }
.admin-panel { padding:14px 16px; }.admin-panel h3 { margin:0; }.admin-panel p { font-size:12px; margin:10px 0 0; }.admin-panel .fields { margin:12px 0; gap:10px; }.risk-note,.access-error { color:var(--danger); }.share-row { display:flex; flex-wrap:wrap; align-items:center; gap:12px; padding:12px; margin-bottom:8px; }.share-details { flex:1; min-width:160px; overflow-wrap:anywhere; }.share-details p { margin:4px 0; font-size:12px; }.share-details small { color:var(--secondary); }.share-row .row { gap:8px; }.share-row button { font-size:12px; }
</style>
