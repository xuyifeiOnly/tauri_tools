export type ExpiryChoice='hour'|'day'|'week'|'custom'|'never'
export type FormExpiry=ExpiryChoice|'keep'

export function resolveExpiry(choice:ExpiryChoice,custom:string,now:number):number|null {
  if(!Number.isFinite(now)||now<0)throw new Error('当前时间无效')
  if(choice==='never')return null
  if(choice==='hour'||choice==='day'||choice==='week')return Math.floor(now)+{hour:3600,day:86400,week:604800}[choice]
  if(choice!=='custom'||!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}$/.test(custom))throw new Error('请选择完整的本地到期时间')
  const parts=custom.split(/[-T:]/).map(Number),date=new Date(custom)
  if(!Number.isFinite(date.getTime())||date.getFullYear()!==parts[0]||date.getMonth()+1!==parts[1]||date.getDate()!==parts[2]||date.getHours()!==parts[3]||date.getMinutes()!==parts[4])throw new Error('到期时间无效或该本地时刻不存在（夏令时跳时）')
  const seconds=Math.floor(date.getTime()/1000)
  if(seconds<=now)throw new Error('到期时间必须晚于当前时间')
  return seconds
}

export function expiryForForm(choice:FormExpiry,custom:string,now:number,existing:number|null=null):number|null {
  if(choice!=='keep')return resolveExpiry(choice,custom,now)
  if(existing!==null&&existing<=now)throw new Error('原到期时间已过去，请重新选择有效期')
  return existing
}

// Include the offset of this instant, not today's offset (DST may differ).
export function formatExpiry(seconds:number|null):string {
  if(seconds===null)return '永不过期'
  const date=new Date(seconds*1000),offset=-date.getTimezoneOffset()
  const pad=(n:number)=>String(n).padStart(2,'0')
  return `${date.getFullYear()}-${pad(date.getMonth()+1)}-${pad(date.getDate())} ${pad(date.getHours())}:${pad(date.getMinutes())}:${pad(date.getSeconds())} UTC${offset<0?'-':'+'}${pad(Math.floor(Math.abs(offset)/60))}:${pad(Math.abs(offset)%60)} (${Intl.DateTimeFormat().resolvedOptions().timeZone})`
}
