import type { Config, Mapping } from '../types'
import type { ShareView } from '../accessTypes'
import { shareBlockReason, type ShareChannel } from './fileLinks'
import { shareUnavailableReason } from '../composables/useShareManagement'
export type LinkState={local:boolean;public:string}

export function privateIPv4(ip:string):boolean {
  if(!/^(0|[1-9]\d{0,2})(\.(0|[1-9]\d{0,2})){3}$/.test(ip))return false
  const octets=ip.split('.').map(Number),a=octets[0]!,b=octets[1]!
  return octets.every(n=>n<=255)&&(a===10||a===172&&b>=16&&b<=31||a===192&&b===168)
}
export function shareLinkReason(channel:ShareChannel,config:Config,mapping:Mapping|undefined,share:ShareView,state:LinkState,now=Math.floor(Date.now()/1000)):string {
  const unavailable=shareUnavailableReason(share,now)
  if(unavailable)return unavailable
  if(!mapping||mapping.id!==share.binding.mappingId)return '原目录映射已移除，不可复制'
  if(mapping.localPath!==share.binding.rootPath)return '映射根目录已变更，请新建分享'
  return shareBlockReason(channel,config,mapping,state)
}
export function buildShareLink(config:Config,mapping:Mapping,share:ShareView,channel:ShareChannel,ip='',state:LinkState={local:false,public:'未检查'},now=Math.floor(Date.now()/1000)):string {
  const reason=shareLinkReason(channel,config,mapping,share,state,now)
  if(reason)throw new Error(reason)
  if(!/^[A-Za-z0-9_-]+$/.test(share.token))throw new Error('分享凭据格式无效')
  let base=`http://127.0.0.1:${config.localPort}`
  if(channel==='lan'){
    if(!privateIPv4(ip))throw new Error('未检测到有效的局域网私网 IPv4 地址')
    base=`http://${ip}:${config.localPort}`
  }
  if(channel==='public'){
    let origin:URL
    try{origin=new URL(config.publicOrigin)}catch{throw new Error('公网源站格式无效')}
    if(!['http:','https:'].includes(origin.protocol)||origin.username||origin.password||origin.pathname!=='/'||origin.search||origin.hash)throw new Error('公网源站须为不含凭据或路径的 HTTP/HTTPS 地址')
    // Config paths are literal, as with mapping.route in fileLinks. Encode once.
    const prefix=config.basePath.split('/').filter(Boolean).map(encodeURIComponent).join('/')
    base=origin.origin+(prefix?`/${prefix}`:'')
  }
  return `${base}/_share/${share.token}/`
}
export function chooseShareLink(config:Config,share:ShareView,state:LinkState,addresses:string[],now=Math.floor(Date.now()/1000)) {
  const mapping=config.mappings.find(m=>m.id===share.binding.mappingId)
  const result={channel:'public' as 'public'|'lan',link:'',reason:'',ips:[] as string[],warning:false}
  if(!shareLinkReason('public',config,mapping,share,state,now)){
    try{result.link=buildShareLink(config,mapping!,share,'public','',state,now);result.warning=result.link.startsWith('http:');return result}catch(e){result.reason=String(e);return result}
  }
  result.channel='lan'
  result.reason=shareLinkReason('lan',config,mapping,share,state,now)
  if(result.reason)return result
  result.ips=[...new Set(addresses.filter(privateIPv4))]
  if(!result.ips.length){result.reason='未检测到有效的局域网私网 IPv4 地址';return result}
  result.warning=true
  if(result.ips.length===1)result.link=buildShareLink(config,mapping!,share,'lan',result.ips[0],state,now)
  return result
}
