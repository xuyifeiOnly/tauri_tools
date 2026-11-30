import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { useAdminAccess } from '../src/composables/useAdminAccess'
import type { AccessStatus, Command } from '../src/accessTypes'

const configured:AccessStatus={configured:true,username:'admin',error:null}
const deferred=()=>{let resolve!:(value:any)=>void;let reject!:(cause:unknown)=>void;const promise=new Promise<any>((yes,no)=>{resolve=yes;reject=no});return {promise,resolve,reject}}
function fixture(handler:(name:string,args?:Record<string,unknown>)=>Promise<unknown>=async()=>configured){
  const calls:string[]=[],errors:string[]=[],successes:string[]=[]
  const command=(async(name:string,args?:Record<string,unknown>)=>{calls.push(name);return handler(name,args)}) as Command
  return {access:useAdminAccess(command,message=>errors.push(message),()=>successes.push('saved')),calls,errors,successes}
}
test('admin status loads independently without share listing; unconfigured and damaged store remain explicit',async()=>{
  for(const status of [configured,{configured:false,username:null,error:null},{configured:false,username:null,error:'权限文件损坏'}]){
    const f=fixture(async()=>status);await f.access.refresh()
    expect(f.calls).toEqual(['access_status']);expect(f.access.status.value?.configured).toBe(status.configured)
    expect(f.access.username.value).toBe(status.username||'')
    f.access.password.value='12345678'
    if(status.error){expect(await f.access.save()).toBe(false);expect(f.calls).toEqual(['access_status']);expect(f.access.error.value).toContain('存储不可用')}
  }
})
test('success clears password; failure retains draft; commands never save config or stop services',async()=>{
  let fail=false
  const f=fixture(async(name,args)=>{if(name==='set_admin_access'){expect(args).toEqual({username:'owner',password:'12345678'});if(fail)throw Error('保存失败');return {...configured,username:'owner'}}return configured})
  await f.access.refresh();f.access.username.value='owner';f.access.password.value='12345678'
  fail=true;expect(await f.access.save()).toBe(false);expect(f.access.password.value).toBe('12345678');expect(f.errors).toEqual(['管理员认证保存失败，请刷新状态并检查输入与权限后重试'])
  fail=false;expect(await f.access.save()).toBe(true);expect(f.access.password.value).toBe('');expect(f.access.status.value?.username).toBe('owner');expect(f.successes).toEqual(['saved'])
  expect(f.calls).toEqual(['access_status','set_admin_access','set_admin_access'])
})
test('invalid usernames and short unicode passwords never submit',async()=>{
  const f=fixture();await f.access.refresh()
  for(const username of [' ', 'bad:name','bad\nname','bad\x7fname']){f.access.username.value=username;f.access.password.value='12345678';expect(await f.access.save()).toBe(false)}
  f.access.username.value='valid';f.access.password.value='😀😀😀😀';expect(await f.access.save()).toBe(false)
  expect(f.calls).toEqual(['access_status'])
})
test('status read failure blocks submission until a successful explicit retry',async()=>{
  let fail=false
  const f=fixture(async()=>{if(fail)throw Error('读取失败');return configured})
  await f.access.refresh();f.access.password.value='12345678'
  fail=true;await f.access.refresh()
  expect(f.access.status.value).toBeNull();expect(f.access.loading.value).toBe(false)
  expect(f.access.error.value).toContain('读取失败');expect(await f.access.save()).toBe(false)
  expect(f.access.password.value).toBe('12345678')
  fail=false;await f.access.refresh();expect(f.access.status.value).toEqual(configured);expect(f.access.error.value).toBe('')
})
const invalidStatuses:unknown[]=[null,{},[],{configured:'true',username:'admin',error:null},{configured:true,username:null,error:null},{configured:true,username:' ',error:null},{configured:true,username:'bad:name',error:null},{configured:true,username:'bad\nname',error:null},{configured:false,username:'admin',error:null},{configured:false,username:null},{configured:false,username:null,error:42}]
test('malformed load responses fail closed without creating submit capability; refresh can recover',async()=>{
  for(const value of invalidStatuses){
    let response=value;const f=fixture(async()=>response)
    f.access.password.value='12345678';await f.access.refresh()
    expect(f.access.status.value).toBeNull();expect(f.access.loading.value).toBe(false)
    expect(await f.access.save()).toBe(false);expect(f.calls).toEqual(['access_status'])
    expect(f.access.password.value).toBe('12345678');expect(f.errors.length).toBe(1)
    response=configured;await f.access.refresh();expect(f.access.status.value).toEqual(configured)
  }
})
test('save requires valid configured error-free status; invalid or error response retains password and never succeeds',async()=>{
  for(const value of [...invalidStatuses,{configured:false,username:null,error:null},{configured:false,username:null,error:'secret-password'},{...configured,error:'secret-password'}]){
    const f=fixture(async name=>name==='access_status'?configured:value);await f.access.refresh();f.access.password.value='12345678'
    expect(await f.access.save()).toBe(false);expect(f.access.password.value).toBe('12345678');expect(f.successes).toEqual([])
    expect(f.access.pending.value).toBe(false);expect(f.access.error.value).not.toContain('secret-password')
    expect(JSON.stringify(f.access.status.value)).not.toContain('secret-password')
    await f.access.refresh();expect(f.access.status.value).toEqual(configured)
  }
})
test('normal unconfigured status may be set; successful returned username synchronizes form',async()=>{
  const f=fixture(async name=>name==='access_status'?{configured:false,username:null,error:null}:{...configured,username:'returned-owner'})
  await f.access.refresh();f.access.username.value='requested-owner';f.access.password.value='12345678'
  expect(await f.access.save()).toBe(true);expect(f.access.username.value).toBe('returned-owner');expect(f.access.password.value).toBe('');expect(f.successes).toEqual(['saved'])
})
test('unknown status errors and rejected IPC errors never disclose arbitrary details',async()=>{
  for(const operation of ['load','save']){
    const f=fixture(async name=>{if(operation==='save'&&name==='access_status')return configured;throw Error('secret-password /Users/private')})
    if(operation==='save')await f.access.refresh()
    f.access.password.value='12345678'
    if(operation==='save')await f.access.save();else await f.access.refresh()
    expect(f.errors.length).toBe(1);expect(f.errors[0]).not.toContain('secret');expect(f.errors[0]).not.toContain('/Users')
    expect(f.access.password.value).toBe('12345678')
  }
  const f=fixture(async()=>({configured:false,username:null,error:'secret-password'}));await f.access.refresh()
  expect(f.access.status.value?.error).toContain('存储不可用');expect(f.errors.join()).not.toContain('secret');expect(await f.access.save()).toBe(false)
})
test('late malformed and error status responses after disposal do not notify or mutate',async()=>{
  for(const value of [null,{}, {configured:false,username:null,error:'secret'}])for(const operation of ['load','save']){
    const wait=deferred();const f=fixture(name=>operation==='save'&&name==='access_status'?Promise.resolve(configured):wait.promise)
    if(operation==='save')await f.access.refresh()
    f.access.password.value='12345678';const request=operation==='save'?f.access.save():f.access.refresh()
    f.access.dispose();wait.resolve(value);await request
    expect(f.access.status.value).toBeNull();expect(f.access.password.value).toBe('');expect(f.errors).toEqual([]);expect(f.successes).toEqual([])
  }
})
test('pending loading and saving prevent duplicate work and preserve failed input',async()=>{
  const load=deferred(),save=deferred();const f=fixture(name=>name==='access_status'?load.promise:save.promise)
  const loading=f.access.refresh();await f.access.refresh();expect(f.access.loading.value).toBe(true);expect(await f.access.save()).toBe(false)
  load.resolve(configured);await loading
  f.access.password.value='12345678';const saving=f.access.save();expect(f.access.pending.value).toBe(true)
  await f.access.refresh();expect(await f.access.save()).toBe(false);expect(f.calls).toEqual(['access_status','set_admin_access'])
  save.reject(Error('retry'));await saving;expect(f.access.pending.value).toBe(false);expect(f.access.password.value).toBe('12345678')
})
test('dispose clears plaintext and ignores late load, success and failure without toast or draft clearing',async()=>{
  for(const operation of ['load','success','failure']){
    const wait=deferred();const f=fixture(name=>name==='access_status'&&operation!=='load'?Promise.resolve(configured):wait.promise)
    if(operation!=='load')await f.access.refresh()
    f.access.password.value='12345678';const request=operation==='load'?f.access.refresh():f.access.save()
    f.access.dispose();expect(f.access.password.value).toBe('');expect(f.access.status.value).toBeNull()
    // A late completion must not mutate even a newly supplied value.
    f.access.password.value='new draft'
    if(operation==='failure')wait.reject(Error('late'));else wait.resolve(configured)
    await request;expect(f.access.password.value).toBe('new draft');expect(f.access.status.value).toBeNull();expect(f.errors).toEqual([]);expect(f.successes).toEqual([])
    await f.access.refresh();expect(await f.access.save()).toBe(false)
  }
})
test('desktop integrates only access protection; old share events and CRUD UI are disconnected',()=>{
  const read=(file:string)=>readFileSync(new URL('../'+file,import.meta.url),'utf8')
  const app=read('src/App.vue'),mappings=read('src/components/MappingsPanel.vue'),browser=read('src/components/DirectoryBrowser.vue'),panel=read('src/components/AccessProtectionPanel.vue')
  expect(app).toContain("['访问保护',ShieldCheck]");expect(app).toContain('<AccessProtectionPanel')
  for(const source of [app,mappings,browser,panel])expect(source).not.toMatch(/ShareManagementPanel|ShareEditor|createShare|create-share|shareTarget|ShareTarget|list_shares|创建分享/)
  expect(panel).toContain('onUnmounted(access.dispose)');expect(panel).toContain('useAdminAccess');expect(panel).toContain('autocomplete="new-password"')
  expect(mappings).toContain('fileLink(');expect(browser).toContain('copyFile(entry,');expect(app).toContain('openAddress(localUrl.value)')
})
