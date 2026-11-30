import { describe, expect, test } from 'bun:test'
import { useShareManagement, shareUnavailableReason } from '../src/composables/useShareManagement'
import { useShareDraft, expiryForForm } from '../src/composables/useShareDraft'
import type { Command, ShareView } from '../src/accessTypes'

const share:ShareView={id:'one',token:'token',name:'资料',binding:{mappingId:'docs',rootPath:'/docs',relative:'report%2e.txt',kind:'file'},createdAt:1,expiresAt:null,revoked:false,passwordProtected:true}
function deferred<T>() { let resolve!:(value:T)=>void; const promise=new Promise<T>(r=>resolve=r); return {promise,resolve} }
const draftInput={mappingId:'docs',relative:'report%2e.txt',kind:'file' as const}

describe('share management request lifecycle',()=>{
  test('failed creation preserves draft, password and list; successful retry clears plaintext',async()=>{
    let fail=true
    const command:Command=async<T>()=>{if(fail)throw new Error('保存失败');return share as T}
    const management=useShareManagement(command)
    const form=useShareDraft(draftInput)
    form.draft.name='资料';form.draft.password='password8'
    expect(await form.submit(input=>management.create(input))).toBe(false)
    expect(form.draft.name).toBe('资料');expect(form.draft.password).toBe('password8')
    expect(management.shares.value).toEqual([])
    fail=false
    expect(await form.submit(input=>management.create(input))).toBe(true)
    expect(form.draft.password).toBe('')
    expect(management.shares.value).toEqual([share])
  })
  test('duplicate mutations and form submissions are blocked',async()=>{
    const pending=deferred<ShareView>();let calls=0
    const management=useShareManagement((async()=>{calls++;return pending.promise}) as Command)
    const form=useShareDraft(draftInput);form.draft.name='资料';form.draft.password='password8'
    const first=form.submit(input=>management.create(input))
    expect(await form.submit(input=>management.create(input))).toBe(false)
    expect(await management.revoke('one')).toBe(false)
    expect(calls).toBe(1);pending.resolve(share);await first
  })
  test('late refresh cannot overwrite a successful revoke; failed updates preserve list',async()=>{
    const pending=deferred<ShareView[]>()
    const command:Command=async<T>(name)=>{
      if(name==='access_status')return {configured:true,username:'admin',error:null} as T
      if(name==='list_shares')return pending.promise as Promise<T>
      if(name==='update_share')throw new Error('失败')
      return null as T
    }
    const management=useShareManagement(command)
    const old=management.refresh()
    expect(await management.revoke('one')).toBe(true)
    pending.resolve([share]);await old
    expect(management.shares.value).toEqual([])
    expect(await management.update('one',{name:'新名称',expiresAt:null,passwordChange:'keep'})).toBeNull()
  })
  test('failed update/revoke/delete retain existing record and edit plaintext',async()=>{
    const management=useShareManagement((async(name:string)=>{if(name==='create_share')return share;throw new Error('保存失败')}) as Command)
    await management.create({name:'资料',mappingId:'docs',relative:'',expiresAt:null,password:null})
    const form=useShareDraft(undefined,share);form.draft.passwordMode='set';form.draft.password='password8'
    expect(await management.update(share.id,form.updateInput())).toBeNull()
    expect(await management.revoke(share.id)).toBe(false)
    expect(management.shares.value).toEqual([share]);expect(management.error.value).toContain('保存失败')
    expect(await management.remove(share.id)).toBe(false)
    expect(management.error.value).toContain('保存失败')
    expect(management.shares.value).toEqual([share]);expect(form.draft.password).toBe('password8')
  })
  test('all IPC argument names match Rust and no config/save/stop commands are invoked',async()=>{
    const seen:Array<[string,unknown]>=[]
    const management=useShareManagement((async(name:string,args:unknown)=>{
      seen.push([name,args]);return name==='set_admin_access'?{configured:true,username:'admin',error:null}:name==='list_shares'?[]:name==='access_status'?{configured:false,username:null,error:null}:name==='create_share'||name==='update_share'?share:null
    }) as Command)
    await management.refresh();await management.setAdmin('admin','password8')
    const input={name:'资料',mappingId:'docs',relative:'report%2e.txt',expiresAt:null,password:'password8'}
    await management.create(input)
    const update={name:'改名',expiresAt:null,passwordChange:{set:'password9'}}
    await management.update('one',update);expect(await management.revoke('one')).toBe(true);expect(await management.remove('one')).toBe(true)
    expect(seen.map(s=>s[0])).toEqual(['access_status','list_shares','set_admin_access','create_share','update_share','revoke_share','delete_share'])
    expect(seen[3]?.[1]).toEqual({input});expect(seen[4]?.[1]).toEqual({id:'one',input:update})
    expect(JSON.stringify(management.status.value)).not.toContain('password8')
  })
  test('newest refresh wins and failures retain existing records',async()=>{
    const old=deferred<ShareView[]>();let count=0;let fail=false
    const management=useShareManagement((async(name:string)=>{
      if(name==='access_status')return {configured:false,username:null,error:null}
      if(fail)throw new Error('读取失败')
      return ++count===1?old.promise:[{...share,name:'新记录'}]
    }) as Command)
    const first=management.refresh();await management.refresh();old.resolve([share]);await first
    expect(management.shares.value[0]?.name).toBe('新记录')
    fail=true;await management.refresh();expect(management.shares.value[0]?.name).toBe('新记录')
  })
  test('revoke disables copying immediately; delete removes only the record',async()=>{
    const management=useShareManagement((async(name:string)=>name==='create_share'?share:null) as Command)
    await management.create({name:'资料',mappingId:'docs',relative:'',expiresAt:null,password:null})
    const revoked=await management.revoke('one')
    expect(management.shares.value).toEqual([{...share,revoked:true}])
    expect(shareUnavailableReason(management.shares.value[0]!,2)).toBe('已撤销，不可复制')
    expect(revoked).toBe(true)
    const removed=await management.remove('one');expect(management.shares.value).toEqual([])
    expect(removed).toBe(true);expect(management.error.value).toBe('')
  })
  test('delete with real Tauri null payload returns true and removes record',async()=>{
    const management=useShareManagement((async(name:string)=>name==='create_share'?share:null) as Command)
    await management.create({name:'资料',mappingId:'docs',relative:'',expiresAt:null,password:null})
    const removed=await management.remove('one')
    expect(management.shares.value).toEqual([]);expect(removed).toBe(true)
  })
  test('void mutation pending/disposed guards reject duplicate and late success',async()=>{
    const response=deferred<null>();let calls=0
    const management=useShareManagement((async(name:string)=>{calls++;return name==='create_share'?share:response.promise}) as Command)
    await management.create({name:'资料',mappingId:'docs',relative:'',expiresAt:null,password:null})
    const revoking=management.revoke('one')
    expect(management.pending.value).toBe(true)
    expect(await management.remove('one')).toBe(false);expect(calls).toBe(2)
    management.dispose();response.resolve(null)
    expect(await revoking).toBe(false);expect(management.shares.value).toEqual([])
    expect(await management.remove('one')).toBe(false);expect(calls).toBe(2)
  })
})

describe('share form conversion (Task6 minimum; full time/link rules belong to Task7)',()=>{
  test('default 7 days, explicit no password, literal target, and expiry validation',()=>{
    const form=useShareDraft(draftInput);form.draft.name='资料';form.draft.password='password8'
    expect(form.createInput(100)).toEqual({name:'资料',mappingId:'docs',relative:'report%2e.txt',expiresAt:604900,password:'password8'})
    form.draft.requirePassword=false;form.draft.expiry='never'
    expect(form.createInput(100).password).toBeNull();expect(form.createInput(100).expiresAt).toBeNull()
    expect(()=>expiryForForm('custom','',100)).toThrow()
    expect(()=>expiryForForm('custom','2000-01-01T00:00',Date.now()/1000)).toThrow()
  })
  test('editing keeps password unless explicitly changed; dispose clears secrets even during submission',async()=>{
    const form=useShareDraft(undefined,share)
    expect(form.updateInput(100).passwordChange).toBe('keep')
    form.draft.passwordMode='clear';expect(form.updateInput(100).passwordChange).toBe('clear')
    form.draft.passwordMode='set';form.draft.password='password8'
    expect(form.updateInput(100).passwordChange).toEqual({set:'password8'})
    const creating=useShareDraft(draftInput);creating.draft.name='资料';creating.draft.password='password8'
    const pending=deferred<ShareView|null>();const submitted=creating.submit(()=>pending.promise)
    form.dispose();creating.dispose();expect(form.draft.password).toBe('');expect(creating.draft.password).toBe('')
    pending.resolve(share);expect(await submitted).toBe(false)
  })
})
