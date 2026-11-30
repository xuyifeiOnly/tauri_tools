import { shallowRef } from 'vue'
import type { Command, ShareView } from '../accessTypes'
import type { Config } from '../types'
import { buildShareLink, chooseShareLink, privateIPv4, type LinkState } from '../utils/shareLinks'

// Owns asynchronous delivery/adapter selection, not management mutations or drafts.
export function useShareDelivery(options:{config:()=>Config;command:Command;copy:(text:string,message:string)=>Promise<unknown>;open:(url:string)=>Promise<unknown>;error:(message:string)=>void}){
  const busy=shallowRef(false),choosing=shallowRef<ShareView|null>(null),ips=shallowRef<string[]>([])
  let disposed=false,revision=0
  function cancel(){revision++;choosing.value=null;ips.value=[];busy.value=false}
  async function deliver(share:ShareView,local=false,address?:string){
    if(disposed||busy.value)return
    busy.value=true
    const current=++revision
    const active=()=>!disposed&&current===revision
    try{
      const state=await options.command<LinkState>('status')
      if(!active())return
      // Discover adapters from the initial channel only. Never loop if public
      // becomes unavailable later: fail closed and let the user retry for LAN.
      let addresses:string[]=[]
      if(!local){
        const initial=chooseShareLink(options.config(),share,state,[])
        if(initial.reason&&initial.reason!=='未检测到有效的局域网私网 IPv4 地址')throw new Error(initial.reason)
        if(initial.channel==='lan'&&!initial.link)addresses=await options.command<string[]>('lan_addresses')
        if(!active())return
      }
      // Every path (including direct public/local and a selected LAN IP) gets
      // a fresh status after discovery. Read config only AFTER this await and
      // rebuild immediately before the effect, with no intervening async work.
      const latest=await options.command<LinkState>('status')
      if(!active())return
      const config=options.config()
      let link='',label='本机'
      if(local){
        const mapping=config.mappings.find(m=>m.id===share.binding.mappingId)
        if(!mapping)throw new Error('原目录映射已移除')
        link=buildShareLink(config,mapping,share,'local','',latest)
      }else{
        const result=chooseShareLink(config,share,latest,addresses)
        if(result.reason)throw new Error(result.reason)
        if(result.channel==='lan'&&address){
          if(!privateIPv4(address)||!result.ips.includes(address))throw new Error('所选 IP 已不可用，请重新选择')
          link=buildShareLink(config,config.mappings.find(m=>m.id===share.binding.mappingId)!,share,'lan',address,latest)
        }else link=result.link
        if(!link){choosing.value=share;ips.value=result.ips;return}
        label=result.channel==='public'?'公网':'局域网'
      }
      if(!active())return
      if(local)await options.open(link)
      else await options.copy(link,`${label}分享链接已复制`)
      if(active()){choosing.value=null;ips.value=[]}
    }catch(e){if(active())options.error(String(e))}
    finally{if(active())busy.value=false}
  }
  function dispose(){disposed=true;cancel()}
  return {busy,choosing,ips,deliver,cancel,dispose}
}
