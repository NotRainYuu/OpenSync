import { createHash, randomBytes } from 'node:crypto'
import { localUrl, PUBLIC_URL } from '../config.ts'
import { getSecret, setSecret } from '../db.ts'
import { Friendly, hub } from '../hub.ts'
import { MIN } from '../util.ts'
import { L } from '../lang.ts'

export interface Token {
  access: string
  refresh?: string
  expires: number
  scope?: string
}

/** 等对方回话最多多久。测试时会改短 */
export const LIMITS = { google: 25_000, home: 12_000, mcp: 90_000 }

/** 登录页开着多久还算数 */
export const LOGIN_TIME = 15 * MIN

/** 等你在对方登录页上点同意 */
export interface Pending {
  id: string
  redirect: string
  granted: string[]
  /** 换回授权码以后要做的事，返回账号名 */
  complete(code: string): Promise<string | undefined>
  /** 从 iPhone 发起的，完成后跳回 App */
  app: boolean
  at: number
}
const pending = new Map<string, Pending>()

export function begin(p: Omit<Pending, 'at'>, state = randomBytes(24).toString('base64url')): string {
  for (const [k, v] of pending) if (Date.now() - v.at > LOGIN_TIME || v.id === p.id) pending.delete(k)
  pending.set(state, { ...p, at: Date.now() })
  return state
}
export function take(state: string): Pending | undefined {
  const p = pending.get(state)
  pending.delete(state)
  return p && Date.now() - p.at < LOGIN_TIME ? p : undefined
}
export const forget = (id: string) => {
  for (const [k, v] of pending) if (v.id === id) pending.delete(k)
}

/** 登录完跳回哪里：有公网地址就用它；否则由手机自己接；都没有就是这台电脑 */
export const redirectFor = (redirectBase?: string) => (PUBLIC_URL || redirectBase || localUrl) + '/oauth/callback'

export function pkce() {
  const verifier = randomBytes(48).toString('base64url')
  return { verifier, challenge: createHash('sha256').update(verifier).digest('base64url') }
}

export const tokenKey = (id: string) => `token:${hub.space}:${id}`

export async function requestToken(url: string, body: Record<string, string>): Promise<Token> {
  const r = await fetch(url, { method: 'POST', headers: { 'content-type': 'application/x-www-form-urlencoded' }, body: new URLSearchParams(body), signal: AbortSignal.timeout(20_000) }).catch(() => {
    throw new Friendly(L('连不上登录服务器，过一会儿再试。', 'The sign-in server cannot be reached. Try again in a moment.'), 'network')
  })
  const j = (await r.json().catch(() => ({}))) as Record<string, any>
  if (!r.ok) {
    const code = String(j.error ?? r.status)
    // Google 会自动删掉很久没用的客户端
    if (['invalid_client', 'unauthorized_client', 'deleted_client', 'disabled_client'].includes(code)) throw new Friendly(L('客户端 ID 或密钥不对。', 'The client ID or client secret is wrong.'), 'client')
    if (code === 'invalid_grant') throw new Friendly(L('登录过期了。', 'The sign-in has expired.'), 'expired')
    throw new Friendly(L(`对方没有接受：${j.error_description ?? code}`, `The service did not accept it: ${j.error_description ?? code}`), 'oauth')
  }
  return { access: j.access_token, refresh: j.refresh_token, expires: Date.now() + (j.expires_in ?? 3600) * 1000, scope: j.scope }
}

const refreshing = new Map<string, Promise<string>>()
/** 拿到还能用的令牌，快过期时自动换新 */
export async function access(id: string, renew: (refresh: string) => Promise<Token>): Promise<string> {
  const key = tokenKey(id)
  const t = getSecret<Token>(key)
  if (!t) throw new Friendly(L('还没连接。', 'Not connected yet.'), 'expired')
  if (t.expires > Date.now() + MIN) return t.access
  if (!t.refresh) throw new Friendly(L('登录过期了。', 'The sign-in has expired.'), 'expired')
  // 同时有几件事要用时只换一次，有的服务换过的旧令牌会立刻作废
  let p = refreshing.get(key)
  if (!p) {
    p = renew(t.refresh)
      .then((n) => {
        setSecret(key, { ...n, refresh: n.refresh ?? t.refresh, scope: n.scope ?? t.scope })
        return n.access
      })
      .finally(() => refreshing.delete(key))
    refreshing.set(key, p)
  }
  return p
}
