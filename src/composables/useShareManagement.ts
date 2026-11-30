import { readonly, shallowRef } from 'vue'
import type { AccessStatus, Command, NewShare, ShareView, UpdateShare } from '../accessTypes'

type MutationResult<T>={ok:true;value:T}|{ok:false}

export function shareUnavailableReason(share:ShareView,now=Math.floor(Date.now()/1000)):string {
  if(share.revoked)return '已撤销，不可复制'
  if(share.expiresAt!==null&&share.expiresAt<=now)return '已到期，不可复制'
  return ''
}

// Command injection keeps this workflow testable without Tauri or a DOM.
export function useShareManagement(command:Command,onError:(message:string)=>void=()=>{}) {
  const status=shallowRef<AccessStatus|null>(null),shares=shallowRef<ShareView[]>([])
  const loading=shallowRef(false),pending=shallowRef(false),error=shallowRef('')
  let revision=0,disposed=false
  function fail(cause:unknown){error.value=String(cause);onError(error.value)}
  async function refresh(){
    if(disposed||pending.value)return
    const current=++revision;loading.value=true
    // Status is independently useful when listing fails (e.g. damaged access.json).
    const [access,list]=await Promise.allSettled([command<AccessStatus>('access_status'),command<ShareView[]>('list_shares')])
    if(disposed||current!==revision)return
    loading.value=false;error.value=''
    if(access.status==='fulfilled')status.value=access.value
    if(list.status==='fulfilled')shares.value=list.value
    const reason=access.status==='rejected'?access.reason:list.status==='rejected'?list.reason:status.value?.error
    if(reason)fail(reason)
  }
  async function mutate<T>(name:string,args:Record<string,unknown>,apply:(value:T)=>void):Promise<MutationResult<T>>{
    if(disposed||pending.value)return {ok:false}
    const current=++revision;loading.value=false;pending.value=true;error.value=''
    try{
      const value=await command<T>(name,args)
      if(disposed||current!==revision)return {ok:false}
      apply(value);return {ok:true,value}
    }catch(cause){if(!disposed&&current===revision)fail(cause);return {ok:false}}
    finally{if(!disposed&&current===revision)pending.value=false}
  }
  function upsert(view:ShareView){shares.value=[...shares.value.filter(s=>s.id!==view.id),view]}
  // Preserve the existing nullable payload API for value-returning commands.
  async function setAdmin(username:string,password:string){const result=await mutate<AccessStatus>('set_admin_access',{username,password},value=>{status.value=value});return result.ok?result.value:null}
  async function create(input:NewShare){const result=await mutate<ShareView>('create_share',{input},upsert);return result.ok?result.value:null}
  async function update(id:string,input:UpdateShare){const result=await mutate<ShareView>('update_share',{id,input},upsert);return result.ok?result.value:null}
  // Rust Result<()> serializes as null. Success must never depend on its payload.
  async function revoke(id:string){return (await mutate<null>('revoke_share',{id},()=>{shares.value=shares.value.map(s=>s.id===id?{...s,revoked:true}:s)})).ok}
  async function remove(id:string){return (await mutate<null>('delete_share',{id},()=>{shares.value=shares.value.filter(s=>s.id!==id)})).ok}
  function dispose(){disposed=true;revision++;shares.value=[];status.value=null}
  return {status:readonly(status),shares:readonly(shares),loading:readonly(loading),pending:readonly(pending),error:readonly(error),refresh,setAdmin,create,update,revoke,remove,dispose}
}
