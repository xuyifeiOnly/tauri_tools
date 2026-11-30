import { expect, test } from 'bun:test'
import { resolveExpiry, expiryForForm, formatExpiry } from '../src/utils/shareExpiry'
import { useShareDraft } from '../src/composables/useShareDraft'

test('Unix seconds, explicit never, default week and keep exact seconds',()=>{
  expect(resolveExpiry('hour','',100)).toBe(3700)
  expect(resolveExpiry('day','',100)).toBe(86500)
  expect(resolveExpiry('week','',100)).toBe(604900)
  expect(resolveExpiry('never','',100)).toBeNull()
  expect(useShareDraft().draft.expiry).toBe('week')
  expect(expiryForForm('keep','',100,1234567891)).toBe(1234567891)
  expect(()=>expiryForForm('keep','',100,100)).toThrow()
})
test('invalid custom never becomes permanent',()=>{
  for(const value of ['', '2027-02-30T12:00','2027-13-01T00:00','2027-01-01','2027-01-01T24:00','2027-01-01T00:00Z','2027-01-01T00:00:00'])expect(()=>resolveExpiry('custom',value,0)).toThrow()
  expect(()=>resolveExpiry('custom','2000-01-01T00:00',Date.now()/1000)).toThrow()
  expect(()=>resolveExpiry('wrong' as never,'',0)).toThrow()
  expect(()=>resolveExpiry('hour','',NaN)).toThrow()
  expect(formatExpiry(null)).toBe('永不过期')
})
test('controlled TZ subprocess covers UTC, DST gap and repeated offset independently of host',()=>{
  const url=new URL('../src/utils/shareExpiry.ts',import.meta.url).href
  const run=(tz:string,body:string)=>{
    const result=Bun.spawnSync([process.execPath,'--eval',`import {resolveExpiry,formatExpiry} from ${JSON.stringify(url)};${body}`],{env:{...process.env,TZ:tz}})
    expect(result.exitCode).toBe(0)
    return result.stdout.toString().trim()
  }
  expect(run('UTC',`console.log(resolveExpiry('custom','2027-01-01T00:00',0))`)).toBe(String(Date.UTC(2027,0,1)/1000))
  expect(run('America/New_York',`try{resolveExpiry('custom','2027-03-14T02:30',0);process.exit(1)}catch{console.log('rejected')}`)).toBe('rejected')
  const repeated=run('America/New_York',`const n=resolveExpiry('custom','2027-11-07T01:30',0);console.log(JSON.stringify({n,label:formatExpiry(n)}))`)
  const value=JSON.parse(repeated)
  expect(value.n).toBe(Date.UTC(2027,10,7,5,30)/1000)
  expect(value.label).toContain('UTC-04:00')
  expect(value.label).toContain('America/New_York')
})
