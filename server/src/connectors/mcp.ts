import { type OAuthClientProvider, UnauthorizedError } from '@modelcontextprotocol/sdk/client/auth.js'
import { Client } from '@modelcontextprotocol/sdk/client/index.js'
import { McpError } from '@modelcontextprotocol/sdk/types.js'
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js'
import type { OAuthClientInformationMixed, OAuthTokens } from '@modelcontextprotocol/sdk/shared/auth.js'
import { randomBytes } from 'node:crypto'
import type { Entry } from '../catalog.ts'
import { VERSION } from '../config.ts'
import { getSecret, setSecret } from '../db.ts'
import { Friendly, hub } from '../hub.ts'
import { MIN, noAnswer } from '../util.ts'
import { begin, LIMITS, redirectFor, tokenKey } from './oauth.ts'
import { L } from '../lang.ts'

interface Saved {
  /** 自动注册得到的客户端，和回调地址绑在一起 */
  client?: { redirect: string; info: OAuthClientInformationMixed }
  tokens?: OAuthTokens
  /** 自己填的令牌 */
  token?: string
}
const load = (id: string): Saved => getSecret<Saved>(tokenKey(id)) ?? {}
const store = (id: string, p: Partial<Saved>) => setSecret(tokenKey(id), { ...load(id), ...p })

class Login implements OAuthClientProvider {
  url?: URL
  private id: string
  private verifier = ''
  private st = randomBytes(24).toString('base64url')
  private redirect: string
  constructor(id: string, redirect: string) {
    this.id = id
    this.redirect = redirect
  }
  get redirectUrl() {
    return this.redirect
  }
  get clientMetadata() {
    return { client_name: 'OpenSync', redirect_uris: [this.redirect], grant_types: ['authorization_code', 'refresh_token'], response_types: ['code'], token_endpoint_auth_method: 'none' }
  }
  state = () => this.st
  clientInformation() {
    const c = load(this.id).client
    return c?.redirect === this.redirect ? c.info : undefined
  }
  saveClientInformation = (info: OAuthClientInformationMixed) => store(this.id, { client: { redirect: this.redirect, info } })
  tokens = () => load(this.id).tokens
  saveTokens = (tokens: OAuthTokens) => store(this.id, { tokens })
  redirectToAuthorization = (u: URL) => {
    this.url = u
  }
  saveCodeVerifier = (v: string) => {
    this.verifier = v
  }
  codeVerifier = () => this.verifier
  invalidateCredentials(scope: string) {
    if (scope === 'tokens' || scope === 'all') store(this.id, { tokens: undefined })
    if (scope === 'client' || scope === 'all') store(this.id, { client: undefined })
  }
}

const open = new Map<string, { client: Client; at: number }>()
/** 每条连接上有几件事正在做。换下来的连接等它们都做完才关，不然别的事也跟着断 */
const busy = new Map<Client, number>()
const cacheKey = (id: string) => hub.space + ':' + id

function transport(e: Entry, login?: Login) {
  const { token } = load(e.id)
  return new StreamableHTTPClientTransport(new URL(e.mcp!.url), token ? { requestInit: { headers: { authorization: `Bearer ${token}` } } } : { authProvider: login ?? new Login(e.id, load(e.id).client?.redirect ?? redirectFor()) })
}

/** 需要登录就返回登录页地址；不需要登录的直接连上 */
export async function mcpLogin(e: Entry, granted: string[], redirect: string, app: boolean, token?: string): Promise<string | undefined> {
  store(e.id, { token, tokens: undefined })
  const login = new Login(e.id, redirect)
  const t = transport(e, login)
  const client = newClient()
  try {
    await client.connect(t, { timeout: 25_000 })
    open.set(cacheKey(e.id), { client, at: Date.now() })
    return undefined
  } catch (err) {
    if (err instanceof UnauthorizedError && login.url) {
      begin(
        {
          id: e.id,
          redirect,
          granted,
          app,
          async complete(code) {
            await t.finishAuth(code)
            await tools(e)
            return undefined
          },
        },
        login.state(),
      )
      return login.url.href
    }
    throw readable(err, e, !!token)
  }
}

function readable(err: unknown, e: Entry, token: boolean): Friendly {
  const m = String((err as Error)?.message ?? err)
  if (err instanceof Friendly) return err
  const code = (err as { code?: unknown })?.code
  if (err instanceof UnauthorizedError || code === 401 || /\b401\b|unauthorized/i.test(m)) return token ? new Friendly(L('对方没有接受这个令牌。', 'The service did not accept this token.'), 'token') : new Friendly(L('登录过期了。', 'The sign-in has expired.'), 'expired')
  if (/fetch failed|ENOTFOUND|ECONNREFUSED|timed? ?out/i.test(m)) return new Friendly(L(`连不上 ${e.name}。`, `${e.name} cannot be reached.`), 'network')
  if (code === 403 || /\b(403|forbidden)\b/i.test(m)) return new Friendly(L(`${e.name} 拒绝了这次连接，可能要先在它的设置里允许。`, `${e.name} refused the connection. You may have to allow it in its settings first.`))
  return new Friendly(L(`${e.name} 返回：${m.slice(0, 300)}`, `${e.name} answered: ${m.slice(0, 300)}`))
}

const newClient = () => new Client({ name: 'opensync', version: VERSION })
async function session(e: Entry): Promise<Client> {
  const k = cacheKey(e.id)
  const had = open.get(k)
  if (had && Date.now() - had.at < 20 * MIN) {
    had.at = Date.now()
    return had.client
  }
  if (had && !busy.has(had.client)) had.client.close().catch(() => {})
  const client = newClient()
  client.onclose = () => {
    if (open.get(k)?.client === client) open.delete(k)
  }
  await client.connect(transport(e), { timeout: 25_000 })
  open.set(k, { client, at: Date.now() })
  return client
}
/** 对方有时会丢掉会话，这时重连一次 */
async function use<T>(e: Entry, f: (c: Client) => Promise<T>, again = true, first = true): Promise<T> {
  let c: Client | undefined
  try {
    c = await session(e)
    busy.set(c, (busy.get(c) ?? 0) + 1)
    return await f(c)
  } catch (err) {
    const m = String((err as Error)?.message)
    // 说「没有这个会话」时，这次请求根本没执行，写操作也可以放心重来
    const lost = (err as { code?: unknown }).code === 404 || /session.{0,20}(not found|expired|invalid|terminated)|(no valid|invalid|unknown) session/i.test(m)
    const cut = /connection closed|timed? ?out|fetch failed|terminated|socket|aborted/i.test(m)
    // 对方好好地回了一句「参数不对」，连接是好的，不用断
    if (c && (lost || cut || !(err instanceof McpError)) && open.get(cacheKey(e.id))?.client === c) open.delete(cacheKey(e.id))
    if (first && (lost || (again && /session|not connected|connection closed|\b404\b/i.test(m)))) return use(e, f, again, false)
    if (c && cut && !again) throw noAnswer(err, e.name)
    throw readable(err, e, !!load(e.id).token)
  } finally {
    if (c) {
      const n = (busy.get(c) ?? 1) - 1
      if (n) busy.set(c, n)
      else {
        busy.delete(c)
        if (open.get(cacheKey(e.id))?.client !== c) c.close().catch(() => {})
      }
    }
  }
}

export interface McpTool {
  name: string
  title?: string
  description?: string
  inputSchema: Record<string, any>
  readOnly: boolean
  /** 明确是写入的。没标、看名字也不像的，结果里可能有别人写的话 */
  writes: boolean
}
/** 名字拆成一个个词来看：get_address 里有 add，但不是在加东西 */
export function writing(name: string): boolean {
  const words = name.replace(/([a-z])([A-Z])/g, '$1 $2').toLowerCase().split(/[^a-z]+/)
  const has = (l: string) => words.some((w) => l.split('|').includes(w))
  return has('create|update|add|delete|remove|move|send|post|set|insert|append|archive|rename|edit') && !has('get|list|search|read|fetch|find|query|lookup|show|view|export')
}
const known = new Map<string, { list: McpTool[]; at: number }>()
export async function tools(e: Entry): Promise<McpTool[]> {
  const k = cacheKey(e.id)
  const c = known.get(k)
  if (c && Date.now() - c.at < 30 * MIN) return c.list
  const list: McpTool[] = []
  let cursor: string | undefined
  do {
    const r = await use(e, (c) => c.listTools(cursor ? { cursor } : {}, { timeout: 30_000 }))
    for (const t of r.tools) list.push({ name: t.name, title: t.title ?? t.annotations?.title, description: t.description, inputSchema: t.inputSchema, readOnly: t.annotations?.readOnlyHint === true, writes: t.annotations?.readOnlyHint === false || (t.annotations?.readOnlyHint === undefined && writing(t.name)) })
    cursor = r.nextCursor
  } while (cursor && list.length < 500)
  known.set(k, { list, at: Date.now() })
  return list
}

export async function callTool(e: Entry, name: string, args: Record<string, unknown>, signal?: AbortSignal): Promise<string> {
  // 写操作不能自动重试，否则可能做两遍
  const readOnly = (await tools(e)).find((t) => t.name === name)?.readOnly ?? false
  const r = await use(e, (c) => c.callTool({ name, arguments: args }, undefined, { timeout: LIMITS.mcp, signal }), readOnly)
  const text = ((r.content ?? []) as { type: string; text?: string; uri?: string; resource?: { text?: string; uri: string } }[])
    .map((c) => (c.type === 'text' ? c.text : c.type === 'resource' ? (c.resource?.text ?? c.resource?.uri) : c.type === 'resource_link' ? c.uri : `（${c.type}）`))
    .join('\n')
  const out = text || (r.structuredContent ? JSON.stringify(r.structuredContent) : '')
  if (r.isError) throw new Friendly(L(`${e.name} 说：${out.slice(0, 1500)}`, `${e.name} says: ${out.slice(0, 1500)}`), 'said')
  return out
}

export function mcpForget(id: string) {
  open.get(cacheKey(id))?.client.close().catch(() => {})
  open.delete(cacheKey(id))
  known.delete(cacheKey(id))
}
