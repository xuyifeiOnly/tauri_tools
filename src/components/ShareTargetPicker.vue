<script setup lang="ts">
import { computed, shallowRef, watch, onUnmounted } from 'vue'
import { call } from '../api'
import type { Mapping } from '../types'
import type { ShareTarget } from '../accessTypes'
import { useToast } from '../composables/useToast'
const props=defineProps<{mappings:Mapping[];disabled:boolean}>()
const emit=defineEmits<{select:[target:ShareTarget]}>()
interface Entry {name:string;path:string;directory:boolean}
const {show}=useToast()
const id=shallowRef(props.mappings[0]?.id||''),relative=shallowRef(''),entries=shallowRef<Entry[]>([]),loading=shallowRef(false),error=shallowRef('')
const mapping=computed(()=>props.mappings.find(m=>m.id===id.value))
let revision=0
async function browse(path:string){
  const current=++revision;loading.value=true;error.value=''
  try{const result=await call<Entry[]>('list_directory',{id:id.value,relative:path});if(current===revision){relative.value=path;entries.value=result}}
  catch(e){if(current===revision){entries.value=[];error.value=String(e);show(error.value)}}
  finally{if(current===revision)loading.value=false}
}
watch(id,()=>{relative.value='';void browse('')},{immediate:true})
onUnmounted(()=>revision++)
</script>
<template>
  <fieldset :disabled="disabled||loading" class="target-picker">
    <legend>选择目标（仅已保存、启用的映射）</legend>
    <label>目录映射<select v-model="id"><option v-for="m in mappings" :key="m.id" :value="m.id">{{m.name}}</option></select></label>
    <div v-if="mapping" class="row"><span class="target-path">{{mapping.name}} / {{relative||'根目录'}}</span><button v-if="relative" type="button" @click="browse(relative.split('/').slice(0,-1).join('/'))">返回上级</button><button type="button" :disabled="!!error" @click="emit('select',{mappingId:id,relative,kind:'directory'})">选择当前目录</button></div>
    <p v-if="error" role="alert" class="muted">{{error}}</p><p v-if="loading" role="status">正在读取目录…</p>
    <div class="target-entries"><div v-for="entry in entries" :key="entry.path" class="target-entry"><span>{{entry.directory?'文件夹':'文件'}} · {{entry.name}}</span><button v-if="entry.directory" type="button" @click="browse(entry.path)">进入</button><button type="button" @click="emit('select',{mappingId:id,relative:entry.path,kind:entry.directory?'directory':'file'})">选择</button></div><p v-if="!loading&&!error&&!entries.length" class="muted">目录为空</p></div>
  </fieldset>
</template>
<style scoped>
.target-picker { border:1px solid var(--border); border-radius:7px; padding:12px; min-width:0; }.target-path,.target-entry span { flex:1; min-width:0; overflow-wrap:anywhere; }.target-entries { max-height:180px; overflow:auto; margin-top:8px; }.target-entry { display:flex; align-items:center; gap:8px; border-top:1px solid var(--border); padding:6px 0; font-size:12px; }
</style>
