import { expect, test } from 'bun:test'
import { defaults, type Mapping } from '../src/types'
import type { ShareView } from '../src/accessTypes'
import { buildShareLink, chooseShareLink, shareLinkReason, privateIPv4 } from '../src/utils/shareLinks'
import { useShareDelivery } from '../src/composables/useShareDelivery'
import { useShareReceipt } from '../src/composables/useShareReceipt'
const mapping:Mapping={id:'m',name:'中文',localPath:'/资料',route:'中文 %2e',enabled:true,allowLan:true,username:'admin-secret',passwordHash:'secret-hash'}
const config={...defaults,publicOrigin:'http://example.com',basePath:'/中文 /100%',mappings:[mapping]}
const share:ShareView={id:'s',token:'abc_DEF-123',name:'资料',binding:{mappingId:'m',rootPath:'/资料',relative:'中文 #/%2e.txt',kind:'file'},createdAt:1,expiresAt:null,revoked:false,passwordProtected:true}
const state={local:true,public:'可访问'}
test('token root works for files, prefix once encoded, HTTP allowed without credentials',()=>{
  const link=buildShareLink(config,mapping,share,'public','',state,100)
  expect(link).toBe('http://example.com/%E4%B8%AD%E6%96%87%20/100%25/_share/abc_DEF-123/')
  expect(link).not.toContain('admin-secret');expect(link).not.toContain('secret-hash');expect(link).not.toContain('%2525')
  expect(chooseShareLink(config,share,state,[],100)).toMatchObject({channel:'public',link,warning:true,reason:''})
  expect(buildShareLink({...config,basePath:'/_share'},mapping,share,'local','',state,100)).toBe('http://127.0.0.1:20005/_share/abc_DEF-123/')
})
test('private IPv4 only and multiple LAN requires explicit choice; unreachable public falls back',()=>{
  for(const ip of ['127.0.0.1','8.8.8.8','169.254.1.1','192.168.1.999','192.168.01.2','10.0.0.1:80','::1'])expect(privateIPv4(ip)).toBe(false)
  for(const ip of ['10.0.0.1','172.16.0.1','172.31.255.1','192.168.1.2'])expect(privateIPv4(ip)).toBe(true)
  const offline={local:true,public:'未检查'}
  expect(chooseShareLink(config,share,offline,['127.0.0.1'],100).reason).toContain('IPv4')
  expect(chooseShareLink(config,share,offline,['192.168.1.2','10.0.0.2'],100)).toMatchObject({channel:'lan',link:'',ips:['192.168.1.2','10.0.0.2']})
  expect(chooseShareLink(config,share,offline,['10.0.0.2'],100).link).toBe('http://10.0.0.2:20005/_share/abc_DEF-123/')
  expect(()=>buildShareLink(config,mapping,share,'lan','127.0.0.1',state,100)).toThrow()
})
test('fail closed for expiry, revoke, binding changes, disabled, missing and stopped',()=>{
  for(const invalid of [{...share,revoked:true},{...share,expiresAt:100},{...share,binding:{...share.binding,rootPath:'/new'}},{...share,binding:{...share.binding,mappingId:'gone'}}]){
    expect(chooseShareLink(config,invalid,state,['10.0.0.2'],100).reason).not.toBe('')
    expect(()=>buildShareLink(config,mapping,invalid,'local','',state,100)).toThrow()
  }
  expect(chooseShareLink({...config,mappings:[{...mapping,enabled:false}]},share,state,[],100).reason).toContain('未启用')
  expect(shareLinkReason('local',config,mapping,share,{...state,local:false},100)).toContain('启动')
  expect(chooseShareLink({...config,mappings:[{...mapping,allowLan:false}]},share,{...state,public:'失败'},['10.0.0.2'],100).reason).toContain('局域网')
})
test('malformed origin credentials and token cannot leak credentials or escape route',()=>{
  for(const publicOrigin of ['https://admin:password@example.com','javascript:alert(1)','https://example.com/path','https://example.com?password=secret'])expect(()=>buildShareLink({...config,publicOrigin},mapping,share,'public','',state,100)).toThrow()
  expect(()=>buildShareLink(config,mapping,{...share,token:'a/b'},'local','',state,100)).toThrow()
})
test('delivery queries real adapters, revalidates selection and opens loopback only explicitly',async()=>{
  let addresses=['10.0.0.2','192.168.1.2'],current={...state,public:'失败'}
  const copied:string[]=[],opened:string[]=[],errors:string[]=[],calls:string[]=[]
  const delivery=useShareDelivery({config:()=>config,command:async<T>(name:string)=>{calls.push(name);return (name==='status'?current:addresses) as T},copy:async text=>{copied.push(text)},open:async url=>{opened.push(url)},error:message=>errors.push(message)})
  await delivery.deliver(share);expect(delivery.ips.value).toEqual(addresses);expect(copied).toEqual([])
  addresses=['10.0.0.2'];await delivery.deliver(share,false,'192.168.1.2');expect(copied).toEqual([]);expect(errors[0]).toContain('不可用')
  await delivery.deliver(share,false,'10.0.0.2');expect(copied[0]).toContain('http://10.0.0.2:')
  await delivery.deliver(share,true);expect(opened[0]).toContain('127.0.0.1');expect(copied.join()).not.toContain('127.0.0.1')
  current=state;calls.length=0;await delivery.deliver(share);expect(calls).toEqual(['status','status']);expect(copied[1]).toContain('example.com')
  delivery.dispose();await delivery.deliver(share);expect(copied.length).toBe(2)
})
function deferred<T>(){let resolve!:(value:T)=>void;const promise=new Promise<T>(r=>{resolve=r});return {promise,resolve}}
test('deferred LAN query must not copy after local service stops',async()=>{
  const lan=deferred<string[]>(),started=deferred<void>()
  let current={local:true,public:'失败'}
  const copied:string[]=[],errors:string[]=[],calls:string[]=[]
  const delivery=useShareDelivery({config:()=>config,command:async<T>(name:string)=>{calls.push(name);if(name==='status')return {...current} as T;started.resolve();return lan.promise as Promise<T>},copy:async text=>{copied.push(text)},open:async()=>{},error:message=>errors.push(message)})
  const pending=delivery.deliver(share);await started.promise
  current={local:false,public:'失败'};lan.resolve(['192.168.1.2']);await pending
  expect(copied).toEqual([]);expect(errors[0]).toContain('启动')
  expect(calls).toEqual(['status','lan_addresses','status'])
})
test('deferred LAN query uses latest public availability and saved config',async()=>{
  for(const change of ['public','root','disabled','lan','origin'] as const){
    const lan=deferred<string[]>(),started=deferred<void>()
    let current={local:true,public:'失败'},saved={...config,mappings:[{...mapping}]}
    const copied:string[]=[],errors:string[]=[]
    const delivery=useShareDelivery({config:()=>saved,command:async<T>(name:string)=>{if(name==='status')return {...current} as T;started.resolve();return lan.promise as Promise<T>},copy:async text=>{copied.push(text)},open:async()=>{},error:message=>errors.push(message)})
    const pending=delivery.deliver(share);await started.promise
    if(change==='public')current={...state}
    if(change==='origin'){current={...state};saved={...saved,publicOrigin:'https://new.example.com',basePath:'/new'}}
    if(change==='root')saved.mappings=[{...mapping,localPath:'/changed'}]
    if(change==='disabled')saved.mappings=[{...mapping,enabled:false}]
    if(change==='lan')saved.mappings=[{...mapping,allowLan:false}]
    lan.resolve(['192.168.1.2']);await pending
    if(change==='public'||change==='origin'){
      expect(copied).toEqual([change==='public'?buildShareLink(config,mapping,share,'public','',state):'https://new.example.com/new/_share/abc_DEF-123/']);expect(errors).toEqual([])
    }else{expect(copied).toEqual([]);expect(errors.length).toBe(1)}
  }
})
test('final status recheck blocks failed public, stopped local open and IPC failure',async()=>{
  for(const mode of ['public','local','ipc'] as const){
    const last=deferred<typeof state>(),started=deferred<void>()
    let count=0
    const effects:string[]=[],errors:string[]=[],calls:string[]=[]
    const delivery=useShareDelivery({config:()=>config,command:async<T>(name:string)=>{calls.push(name);if(++count===1)return {...state} as T;started.resolve();if(mode==='ipc')throw new Error('status failed');return last.promise as Promise<T>},copy:async text=>{effects.push(text)},open:async text=>{effects.push(text)},error:message=>errors.push(message)})
    const pending=delivery.deliver(share,mode==='local');await started.promise
    last.resolve({local:mode!=='local',public:'失败'});await pending
    expect(effects).toEqual([]);expect(errors.length).toBe(1);expect(calls).toEqual(['status','status'])
  }
})
test('multi-IP selection rechecks status; cancellation/disposal blocks final status reply',async()=>{
  for(const mode of ['stop','cancel','dispose'] as const){
    const last=deferred<typeof state>(),started=deferred<void>()
    let statuses=0
    const effects:string[]=[],errors:string[]=[]
    const delivery=useShareDelivery({config:()=>config,command:async<T>(name:string)=>{
      if(name==='lan_addresses')return ['192.168.1.2','10.0.0.2'] as T
      if(++statuses===4){started.resolve();return last.promise as Promise<T>}
      return {local:true,public:'失败'} as T
    },copy:async text=>{effects.push(text)},open:async()=>{},error:message=>errors.push(message)})
    await delivery.deliver(share);expect(delivery.ips.value.length).toBe(2)
    const pending=delivery.deliver(share,false,'192.168.1.2');await started.promise
    if(mode==='cancel')delivery.cancel()
    if(mode==='dispose')delivery.dispose()
    last.resolve({local:false,public:'失败'});await pending
    expect(effects).toEqual([]);expect(errors.length).toBe(mode==='stop'?1:0)
  }
})
test('final status await rechecks config binding and share invalidation without stale side effects',async()=>{
  for(const mode of ['root','origin','revoked','expired'] as const){
    const last=deferred<typeof state>(),started=deferred<void>()
    let count=0,saved={...config},target={...share}
    const effects:string[]=[],errors:string[]=[]
    const delivery=useShareDelivery({config:()=>saved,command:async<T>()=>{if(++count===1)return {...state} as T;started.resolve();return last.promise as Promise<T>},copy:async text=>{effects.push(text)},open:async()=>{},error:message=>errors.push(message)})
    const pending=delivery.deliver(target);await started.promise
    if(mode==='root')saved={...saved,mappings:[{...mapping,localPath:'/new-root'}]}
    if(mode==='origin')saved={...saved,publicOrigin:'https://latest.example.com',basePath:'/latest'}
    if(mode==='revoked')target.revoked=true
    if(mode==='expired')target.expiresAt=Math.floor(Date.now()/1000)
    last.resolve({...state});await pending
    if(mode==='origin'){expect(effects).toEqual(['https://latest.example.com/latest/_share/abc_DEF-123/']);expect(errors).toEqual([])}
    else{expect(effects).toEqual([]);expect(errors.length).toBe(1)}
    expect(count).toBe(2)
  }
})
test('delivery cancels late IPC and reports clipboard failure, no success',async()=>{
  let resolve!:(value:unknown)=>void
  const errors:string[]=[],copied:string[]=[]
  const delivery=useShareDelivery({config:()=>config,command:()=>new Promise(r=>{resolve=r}) as never,copy:async text=>{copied.push(text)},open:async()=>{},error:message=>errors.push(message)})
  const pending=delivery.deliver(share);delivery.dispose();resolve(state);await pending
  expect(copied).toEqual([]);expect(delivery.choosing.value).toBeNull()
  const failing=useShareDelivery({config:()=>config,command:async<T>()=>state as T,copy:async()=>{throw new Error('clipboard failed')},open:async()=>{},error:message=>errors.push(message)})
  await failing.deliver(share);expect(errors).toEqual(['Error: clipboard failed']);expect(failing.busy.value).toBe(false)
})
test('one-time receipt has only successful create/set plaintext, never keep or clear',()=>{
  const result=useShareReceipt()
  expect(result.receipt.value).toBeNull()
  result.saved(share,{name:'资料',mappingId:'m',relative:'',expiresAt:null,password:'password8'})
  expect(result.receipt.value?.password).toBe('password8')
  result.clear();expect(result.receipt.value).toBeNull()
  for(const passwordChange of ['keep','clear'] as const){result.saved(share,{name:'资料',expiresAt:null,passwordChange});expect(result.receipt.value?.password).toBe('')}
  result.saved(share,{name:'资料',expiresAt:null,passwordChange:{set:'password9'}});expect(result.receipt.value?.password).toBe('password9')
  result.clear();expect(result.receipt.value).toBeNull()
})
