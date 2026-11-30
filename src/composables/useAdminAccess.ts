import { readonly, shallowRef } from 'vue'
import type { AccessStatus, Command } from '../accessTypes'

const READ_FAILED='管理员认证状态读取失败，请刷新重试'
const SAVE_FAILED='管理员认证保存失败，请刷新状态并检查输入与权限后重试'
const STORE_FAILED='访问权限存储不可用，请检查权限文件后重启应用'
function validUsername(value:unknown):value is string {
  return typeof value==='string'&&!!value.trim()&&!value.includes(':')&&!/[\x00-\x1f\x7f]/.test(value)
}
// TypeScript generics do not validate IPC. Require every field and coherent state.
function accessStatus(value:unknown):AccessStatus|null {
  if(!value||typeof value!=='object'||Array.isArray(value))return null
  const input=value as Record<string,unknown>
  if(typeof input.configured!=='boolean'||!(input.error===null||typeof input.error==='string'))return null
  if(input.configured?!validUsername(input.username):input.username!==null)return null
  if(input.error!==null&&input.configured)return null
  // Never retain or display arbitrary IPC strings, even a structurally valid error.
  return {configured:input.configured,username:input.username as string|null,error:input.error===null?null:STORE_FAILED}
}

// Owns only the administrator draft and its request lifetime, never share records or Config.
export function useAdminAccess(command:Command,onError:(message:string)=>void=()=>{},onSaved:()=>void=()=>{}) {
  const status=shallowRef<AccessStatus|null>(null)
  const username=shallowRef(''),password=shallowRef('')
  const loading=shallowRef(false),pending=shallowRef(false),error=shallowRef('')
  let revision=0,disposed=false
  function fail(cause:unknown){error.value=String(cause);onError(error.value)}
  async function refresh(){
    if(disposed||loading.value||pending.value)return
    const current=++revision
    loading.value=true;error.value='';status.value=null
    try{
      const response=await command<unknown>('access_status')
      if(disposed||current!==revision)return
      const value=accessStatus(response)
      if(!value){fail(READ_FAILED);return}
      status.value=value;username.value=value.username??''
      if(value.error!==null)fail(value.error)
    }catch{if(!disposed&&current===revision)fail(READ_FAILED)}
    finally{if(!disposed&&current===revision)loading.value=false}
  }
  async function save():Promise<boolean>{
    if(disposed||loading.value||pending.value||!status.value)return false
    if(status.value.error!==null){fail(STORE_FAILED);return false}
    // Same validation as the former desktop administrator form; server remains authoritative.
    if(!validUsername(username.value)||[...password.value].length<8){
      fail('请输入有效用户名（不含冒号或控制字符）和至少 8 位密码');return false
    }
    const current=++revision
    pending.value=true;error.value=''
    try{
      // Unlike revoke/delete (Result<()> => null), this IPC returns AccessStatus.
      const response=await command<unknown>('set_admin_access',{username:username.value,password:password.value})
      if(disposed||current!==revision)return false
      const value=accessStatus(response)
      if(!value||value.error!==null||!value.configured){
        status.value=value&&value.error!==null?value:null
        fail(value?.error||SAVE_FAILED);return false
      }
      status.value=value;username.value=value.username!;password.value='';onSaved();return true
    }catch{if(!disposed&&current===revision)fail(SAVE_FAILED);return false}
    finally{if(!disposed&&current===revision)pending.value=false}
  }
  function dispose(){disposed=true;revision++;password.value='';username.value='';status.value=null;loading.value=false;pending.value=false}
  return {status:readonly(status),username,password,loading:readonly(loading),pending:readonly(pending),error:readonly(error),refresh,save,dispose}
}
