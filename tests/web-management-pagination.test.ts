import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'
const context: any = { Date, Intl, URL }
runInNewContext(readFileSync(new URL('../src-tauri/src/web_management_core.js', import.meta.url), 'utf8'), context)
const api = context.SuixiangManagement
test('pagination slices, clamps deleted last pages and handles empty results', () => {
  const rows = Array.from({length:23}, (_, i) => i)
  expect(api.paginate(rows,3,10)).toEqual({items:[20,21,22],page:3,pages:3,total:23})
  expect(api.paginate(rows.slice(0,20),3,10).page).toBe(2)
  expect(api.paginate([],8,10)).toEqual({items:[],page:1,pages:1,total:0})
  expect(api.paginate(rows,1,20).items.length).toBe(20)
  expect(api.paginate(rows,1,50).items.length).toBe(23)
})
test('compact local date keeps original timestamp precision untouched', () => {
  const seconds = Math.floor(new Date(2030,0,2,3,4,59).getTime()/1000)
  expect(api.displayTime(seconds)).toBe('2030-01-02 03:04')
  expect(api.displayTime(null)).toBe('永久有效')
  expect(api.expiry('keep','',1,seconds)).toBe(seconds)
  expect(api.format(seconds)).toContain('03:04:59')
})
