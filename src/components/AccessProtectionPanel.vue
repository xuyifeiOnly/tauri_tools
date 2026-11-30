<script setup lang="ts">
import { computed, onMounted, onUnmounted } from 'vue'
import { call } from '../api'
import { useAdminAccess } from '../composables/useAdminAccess'
import { useToast } from '../composables/useToast'

const {show}=useToast()
const access=useAdminAccess(call,message=>show(message),()=>show('管理员认证已更新，服务无需重启','success'))
const {status,username,password,loading,pending,error}=access
const disabled=computed(()=>loading.value||pending.value||!status.value||!!status.value.error)
const statusLabel=computed(()=>loading.value?'正在读取认证状态…':!status.value?'认证状态未读取':status.value.error?'权限存储不可用':status.value.configured?'管理员认证已就绪':'尚未配置管理员认证')
onMounted(access.refresh)
onUnmounted(access.dispose)
</script>

<template>
  <section class="workspace-panel">
    <div class="section-head workspace-heading"><div><h2>访问保护</h2><p class="muted">管理员账号用于普通内容入口和浏览器文件工作台。</p></div><button :disabled="loading||pending" @click="access.refresh">{{loading?'正在读取…':'刷新状态'}}</button></div>
    <div class="scroll-region" tabindex="0" role="region" aria-label="访问保护设置">
      <section class="panel admin-panel" aria-labelledby="admin-title" :aria-busy="loading||pending">
        <div class="row"><h3 id="admin-title">管理员认证</h3><span class="tag" role="status">{{statusLabel}}</span></div>
        <p v-if="status?.error" class="muted">请检查权限文件后重启；不会自动覆盖损坏记录。</p>
        <p v-else-if="status&&!status.configured" class="muted">设置前普通内容入口拒绝访问，不会匿名开放。</p>
        <form @submit.prevent="access.save">
          <div class="fields">
            <label>管理员用户名<input v-model="username" :disabled="disabled" autocomplete="username" required maxlength="120" aria-describedby="admin-error"></label>
            <label>新管理员密码<input v-model="password" :disabled="disabled" type="password" autocomplete="new-password" required minlength="8" aria-describedby="admin-error"></label>
          </div>
          <p v-if="error" id="admin-error" class="access-error" role="alert">{{error}}</p>
          <button class="primary" :disabled="disabled" type="submit">{{pending?'正在提交…':status?.configured?'更新管理员认证':'设置管理员认证'}}</button>
        </form>
        <p class="muted">认证独立保存，不保存配置草稿、不停止本地服务或 SSH。原每目录密码保留但不再叠加验证。</p>
      </section>
      <section class="panel access-guide" aria-labelledby="workspace-guide">
        <h3 id="workspace-guide">分享请使用浏览器文件工作台</h3>
        <p class="muted">启动本地服务后，从概览“打开本机入口”进入；远程使用已验证可达的公网入口。登录管理员账号后，在文件浏览中分享目录或文件，在“分享列表”统一管理。已有链接、密码和有效期保持不变。</p>
        <p class="muted">HTTP 不加密密码、分享链接和内容，远程访问建议 HTTPS。仅共享可信 HTML：同源页面脚本可借用已登录的管理员权限，包括创建或撤销分享；登录保护不提供脚本隔离。</p>
      </section>
    </div>
  </section>
</template>

<style scoped>
.admin-panel,.access-guide { padding:14px 16px; }
.admin-panel h3,.access-guide h3 { margin:0; font-size:14px; }
.admin-panel p,.access-guide p { font-size:12px; line-height:1.6; margin:10px 0 0; overflow-wrap:anywhere; }
.admin-panel .row { flex-wrap:wrap; gap:10px; }
.admin-panel .fields { margin:12px 0; gap:10px; }
.access-error { color:var(--danger); padding-bottom:10px; }
</style>
