// IPC views only. Match access.rs serde camelCase; no hashes or persisted plaintext.
export interface AccessStatus { configured:boolean; username:string|null; error:string|null }
export type TargetKind='file'|'directory'
export interface ShareTarget { mappingId:string; relative:string; kind?:TargetKind }
export interface TargetBinding { mappingId:string; rootPath:string; relative:string; kind:TargetKind }
export interface ShareView { id:string; token:string; name:string; binding:TargetBinding; createdAt:number; expiresAt:number|null; revoked:boolean; passwordProtected:boolean }
export interface NewShare { name:string; mappingId:string; relative:string; expiresAt:number|null; password:string|null }
export type PasswordChange='keep'|'clear'|{set:string}
export interface UpdateShare { name:string; expiresAt:number|null; passwordChange:PasswordChange }
export type Command=<T>(name:string,args?:Record<string,unknown>)=>Promise<T>
