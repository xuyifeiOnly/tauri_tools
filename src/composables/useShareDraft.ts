import { reactive, shallowRef } from 'vue'
import type { NewShare, ShareTarget, ShareView, UpdateShare } from '../accessTypes'
import { expiryForForm, type FormExpiry } from '../utils/shareExpiry'
export { expiryForForm } from '../utils/shareExpiry'

export function useShareDraft(target?:ShareTarget,existing?:ShareView){
  const draft=reactive({name:existing?.name||'',mappingId:target?.mappingId||'',relative:target?.relative||'',kind:target?.kind,
    expiry:(existing?'keep':'week') as FormExpiry,custom:'',requirePassword:true,password:'',passwordMode:'keep' as 'keep'|'set'|'clear'})
  const submitting=shallowRef(false)
  let disposed=false
  function common(now:number){
    if(!draft.name.trim()||[...draft.name].length>120||/[\x00-\x1f\x7f]/.test(draft.name))throw new Error('分享名称须为 1 至 120 个字符，不能包含控制字符')
    return {name:draft.name,expiresAt:expiryForForm(draft.expiry,draft.custom,now,existing?.expiresAt??null)}
  }
  function password(){if([...draft.password].length<8)throw new Error('密码至少 8 位');return draft.password}
  function createInput(now=Math.floor(Date.now()/1000)):NewShare {
    if(!draft.mappingId)throw new Error('请选择已保存且启用的目录')
    return {...common(now),mappingId:draft.mappingId,relative:draft.relative,password:draft.requirePassword?password():null}
  }
  function updateInput(now=Math.floor(Date.now()/1000)):UpdateShare {
    return {...common(now),passwordChange:draft.passwordMode==='set'?{set:password()}:draft.passwordMode}
  }
  async function submit(send:(input:NewShare)=>Promise<ShareView|null>):Promise<boolean>{
    if(submitting.value||disposed)return false
    submitting.value=true
    try{const result=await send(createInput());if(disposed)return false;if(result){draft.password='';return true}return false}
    finally{submitting.value=false}
  }
  function clearPassword(){draft.password=''}
  function dispose(){disposed=true;clearPassword()}
  return {draft,submitting,createInput,updateInput,submit,clearPassword,dispose}
}
