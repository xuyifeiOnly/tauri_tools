import { shallowRef } from 'vue'
import type { NewShare, ShareView, UpdateShare } from '../accessTypes'

// Only a completed create/update can produce this ephemeral, non-persisted receipt.
export function useShareReceipt(){
  const receipt=shallowRef<{share:ShareView;password:string}|null>(null)
  function clear(){receipt.value=null}
  function saved(share:ShareView,input:NewShare|UpdateShare){
    const password='password' in input?input.password:typeof input.passwordChange==='object'?input.passwordChange.set:null
    receipt.value={share,password:password||''}
  }
  return {receipt,clear,saved}
}
