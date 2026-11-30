<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, shallowRef } from 'vue'
import type { Mapping } from '../types'
import type { NewShare, ShareTarget, ShareView, UpdateShare } from '../accessTypes'
import { useShareDraft } from '../composables/useShareDraft'
import ShareTargetPicker from './ShareTargetPicker.vue'
import { provideToast } from '../composables/useToast'
import AppToast from './AppToast.vue'
import { resolveExpiry, formatExpiry } from '../utils/shareExpiry'
const props=defineProps<{mappings:Mapping[];target?:ShareTarget;existing?:ShareView;busy:boolean;error:string}>()
const emit=defineEmits<{close:[];submit:[input:NewShare|UpdateShare]}>()
const form=useShareDraft(props.target,props.existing),{draft}=form
const {toast,show,dismiss}=provideToast()
const dialog=ref<HTMLDialogElement>()
const selected=ref(!!props.target||!!props.existing)
const validationError=shallowRef('')
const mapping=computed(()=>props.mappings.find(m=>m.id===(props.existing?.binding.mappingId||draft.mappingId)))
const customHint=computed(()=>{if(draft.expiry!=='custom')return '';try{return `实际采用：${formatExpiry(resolveExpiry('custom',draft.custom,0))}；重复时刻采用此偏移，请核对。`}catch(e){return String(e)}})
function select(target:ShareTarget){Object.assign(draft,target);selected.value=true;if(!draft.name)draft.name=target.relative.split('/').pop()||mapping.value?.name||'新分享'}
function submit(){if(props.busy)return;validationError.value='';try{emit('submit',props.existing?form.updateInput():form.createInput())}catch(e){validationError.value=String(e);show(validationError.value)}}
onMounted(()=>dialog.value?.showModal())
onUnmounted(form.dispose)
</script>
<template>
  <dialog ref="dialog" class="share-editor" aria-labelledby="share-editor-title" @cancel="busy&&$event.preventDefault()" @close="emit('close')">
    <AppToast :toast="toast" @dismiss="dismiss" />
    <form @submit.prevent="submit">
      <div class="section-head"><h2 id="share-editor-title">{{existing?'编辑分享':'创建分享'}}</h2><button type="button" :disabled="busy" @click="dialog?.close()">关闭</button></div>
      <fieldset :disabled="busy" class="editor-body">
        <ShareTargetPicker v-if="!existing&&!selected" :mappings="mappings" :disabled="busy" @select="select" />
        <template v-else><p class="target-summary">目标：{{mapping?.name||'原映射'}} / {{existing?.binding.relative||draft.relative||'根目录'}}<button v-if="!existing" type="button" @click="selected=false;form.clearPassword()">重新选择</button></p>
          <p v-if="(existing?.binding.kind||draft.kind)==='file'" class="muted">单文件分享不包含同级图片和样式；需要完整资源时，请分享所在文件夹。</p>
        </template>
        <label>分享名称<input v-model="draft.name" required maxlength="120" autocomplete="off"></label>
        <label>有效期<select v-model="draft.expiry"><option v-if="existing" value="keep">保持原到期时间</option><option value="hour">1 小时</option><option value="day">1 天</option><option value="week">7 天</option><option value="custom">自定义本地时间</option><option value="never">永不过期</option></select></label>
        <small v-if="existing&&draft.expiry==='keep'">原值：{{formatExpiry(existing.expiresAt)}}（精确保留秒；改期请显式选择其他有效期）</small>
        <label v-if="draft.expiry==='custom'">本地到期时间<input v-model="draft.custom" type="datetime-local" required aria-describedby="expiry-hint"><small id="expiry-hint">{{customHint}} 按本机时区转换为 UTC；到期后新请求将被拒绝。</small></label>
        <label v-if="existing">密码设置<select v-model="draft.passwordMode" @change="form.clearPassword"><option value="keep">保持原密码设置</option><option value="set">重设密码</option><option value="clear">明确取消密码</option></select></label>
        <label v-else class="inline"><input v-model="draft.requirePassword" type="checkbox" @change="form.clearPassword">设置分享密码（推荐）</label>
        <label v-if="existing?draft.passwordMode==='set':draft.requirePassword">{{existing?'新分享密码':'分享密码'}}<input v-model="draft.password" type="password" autocomplete="new-password" required minlength="8"><small>至少 8 位。保存后可在一次性结果区单独复制；下次操作或离开后清除，不持久化。</small></label>
        <p class="muted">接收者打开分享链接后只需输入分享密码，无需用户名；管理员密码不能代替分享密码。无密码链接可被持有人转发。</p>
        <p v-if="validationError||error" role="alert" class="editor-error">{{validationError||error}}</p>
      </fieldset>
      <div class="workspace-footer"><button class="primary" :disabled="busy||!selected" type="submit">{{busy?'正在保存…':existing?'保存修改':'创建分享'}}</button><span class="muted">独立提交，不保存配置草稿，不停止服务。</span></div>
    </form>
  </dialog>
</template>
<style scoped>
.share-editor { width:min(620px,calc(100vw - 48px)); max-height:85vh; padding:20px; color:var(--text); background:var(--surface); border:1px solid var(--border); border-radius:12px; }.share-editor::backdrop { background:#0006; }.share-editor[open],.share-editor form { display:flex; flex-direction:column; min-height:0; overflow:hidden; }.editor-body { border:0; padding:4px; margin:0; min-width:0; min-height:0; overflow:auto; display:grid; gap:12px; }.target-summary { overflow-wrap:anywhere; margin:0; }.target-summary button { margin-left:8px; }.editor-error { color:var(--danger); }.workspace-footer { font-size:12px; }.section-head h2 { margin:0; }
</style>
