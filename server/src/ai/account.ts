import { randomBytes } from 'node:crypto'
import type { IncomingMessage, ServerResponse } from 'node:http'
import { uid } from '../hub.ts'
import { L } from '../lang.ts'
import { type Pipe, openPipe } from '../pc.ts'
import type { AiAccountId } from '../protocol.ts'
import { AiError, type Chunk, type Msg, type Provider, type Reply, type Request, type Tool } from './types.ts'

/**
 * 用你订阅的账号聊天。登录、令牌和额度都归官方自己的程序管，它在你的电脑上跑，这里只和它说话：
 * 你说了什么、工具的结果是什么。一步一步怎么走由它自己定，要用工具时来找我们，该你点头的照样弹卡片。
 */
export interface AccountConfig {
  id: AiAccountId
  model: string
  effort: 'none' | 'low' | 'high' | 'max'
}
export interface AccountModel {
  id: string
  name: string
}

type Event =
  | { t: 'text'; text: string }
  | { t: 'thinking' }
  | { t: 'call'; id: string; name: string; args: string }
  /** 这一步要用的工具都说完了 */
  | { t: 'calls' }
  | { t: 'usage'; usage: NonNullable<Reply['usage']> }
  | { t: 'done' }
  | { t: 'error'; error: AiError }
type Input = { text: string; images: { mime: string; data: string }[] }

/** 一家官方程序的说话方式 */
interface Driver {
  hear(line: any): void
  say(input: Input): void
  /** 把工具的结果交回去。走我们自己的工具接口的不用写 */
  answer?(id: string, text: string): void
}

const NAMES: Record<AiAccountId, string> = { chatgpt: 'ChatGPT', antigravity: 'Antigravity' }
/** 没动静多久就把那边的程序关掉。再说话时会重新开，把对话带过去 */
const IDLE = 10 * 60_000
/** 卡片在等你点，多留一会儿 */
const WAITING = 60 * 60_000
/** 说 ACP 的等一个工具有上限，三分钟左右。快到了先回一句，结果晚点再说 */
const HOLD = 150_000

const trouble = (id: AiAccountId, code: AiError['code'], detail = '') =>
  new AiError(
    code,
    code === 'balance' ? L(`${NAMES[id]} 账号的额度用完了，要等它恢复。`, `Your ${NAMES[id]} plan has reached its limit. It comes back after a while.`)
    : code === 'auth' ? L(`${NAMES[id]} 要重新登录。`, `${NAMES[id]} needs you to sign in again.`)
    : code === 'too_long' ? L('对话太长了。', 'The chat is too long.')
    : code === 'rate' ? L(`${NAMES[id]} 现在太忙，过一会儿再试。`, `${NAMES[id]} is busy. Try again in a moment.`)
    : code === 'model' ? L(`${NAMES[id]} 用不了这个模型，换一个。`, `${NAMES[id]} cannot use this model. Pick another.`)
    : code === 'refused' ? L(`${NAMES[id]} 不肯回答这个。`, `${NAMES[id]} declined to answer this.`)
    : L(`${NAMES[id]} 那边出了点问题，再试一次。`, `Something went wrong with ${NAMES[id]}. Try again.`),
    detail,
  )

// ---------- 一场对话 ----------

interface Open {
  /** 官方程序在等这个工具的结果 */
  send?: (text: string) => void
  result?: string
  told?: boolean
}

class Talk {
  readonly pass = randomBytes(24).toString('base64url')
  readonly c: AccountConfig
  readonly system: string
  readonly tools: Tool[]
  readonly key: string
  /** 上次交给我们这边的回答，用来认出是不是还在同一场对话里 */
  last?: Reply
  turning = false
  dead?: AiError
  readonly calls = new Map<string, Open>()
  private queue: Event[] = []
  private wake?: () => void
  private pipe?: Pipe
  private driver?: Driver
  models: AccountModel[] = []
  listModels: () => Promise<AccountModel[]> = async () => this.models
  private timer?: NodeJS.Timeout

  constructor(c: AccountConfig, req: Request) {
    this.c = c
    this.system = req.system
    this.tools = req.tools
    this.key = Talk.keyOf(c, req)
  }
  static keyOf = (c: AccountConfig, r: Request) => JSON.stringify([c, r.system, r.tools])

  async start() {
    talks.add(this)
    try {
      const { c } = this
      this.pipe = await openPipe(
        { account: c.id, pass: this.pass, model: c.model, effort: EFFORT[c.effort] },
        (l) => {
          let m: unknown
          try {
            m = JSON.parse(l)
          } catch {
            return
          }
          if (m && typeof m === 'object') this.driver?.hear(m)
        },
        (why) => this.fail(new AiError('network', why)),
      )
      const make = c.id === 'chatgpt' ? codex : acp
      const out = (o: object) => this.pipe?.say(o)
      this.driver = await make(this, out)
    } catch (e) {
      this.close()
      throw e
    }
  }

  /** 它来拿过工具单了。没拿到就开口，第一句会不知道有工具 */
  listed = () => {}
  readonly ready = new Promise<void>((ok) => (this.listed = ok))

  /** 打招呼的时候就要听得到回答 */
  driverSoon = (d: Driver) => void (this.driver = d)

  emit(e: Event) {
    this.queue.push(e)
    this.wake?.()
  }
  fail(error: AiError) {
    if (this.dead) return
    this.dead = error
    this.emit({ t: 'error', error })
    for (const f of this.onDead) f(error)
    this.close()
  }
  readonly onDead = new Set<(e: AiError) => void>()

  close() {
    clearTimeout(this.timer)
    talks.delete(this)
    if (current === this) current = undefined
    for (const c of this.calls.values()) c.send?.(L('这场对话关掉了。', 'This conversation was closed.'))
    this.calls.clear()
    this.pipe?.close()
    this.pipe = undefined
    this.dead ??= new AiError('network', L('断开了，再试一次。', 'It was disconnected. Try again.'))
  }
  private rest(ms: number) {
    clearTimeout(this.timer)
    this.timer = setTimeout(() => this.close(), ms).unref()
  }

  /** 官方程序真的来要结果了。可能比我们知道得早，也可能晚 */
  wants(id: string, send: (text: string) => void) {
    const c = this.calls.get(id) ?? {}
    this.calls.set(id, c)
    if (c.result === undefined) c.send = send
    else if (!c.told) (c.told = true), send(c.result)
  }
  /** 那边等不了了：先回一句，结果来了当成新的一句再说 */
  later(id: string) {
    const c = this.calls.get(id)
    if (!c?.send || c.told) return
    c.told = true
    c.send('还没有结果，多半是卡片在等用户点。这一轮先结束，什么都不用说；有结果了会告诉你。')
  }
  private result(id: string, text: string): boolean {
    const c = this.calls.get(id)
    if (!c || c.told) return false
    c.result = text
    if (this.driver!.answer) this.driver!.answer(id, text)
    else if (c.send) c.send(text)
    else return true
    c.told = true
    return true
  }

  /** 把新的话交过去。返回假：接不上，要重新开一场 */
  feed(fresh: Request['messages']): boolean {
    const more: string[] = []
    const images: Input['images'] = []
    const results: [string, string][] = []
    for (const { msg, images: pics } of fresh) {
      if (msg.role === 'tool' && this.calls.get(msg.callId) && !this.calls.get(msg.callId)!.told) results.push([msg.callId, msg.content])
      else more.push(note(msg))
      images.push(...(pics ?? []))
    }
    if (!this.turning || this.queue.some((e) => e.t === 'done')) {
      this.queue = []
      this.calls.clear()
      this.turning = true
      this.driver!.say({ text: more.join('\n\n'), images })
      return true
    }
    // 它正等着工具的结果，这时候插不进新的一句：跟着最后一个结果一起说。图片带不了，只能重开
    if (!results.length || images.length) return false
    if (more.length) results.at(-1)![1] += `\n\n<这期间又来了>\n${more.join('\n\n')}\n</这期间又来了>`
    return results.every(([id, text]) => this.result(id, text))
  }

  /** 听它说，直到它要用工具，或者说完了 */
  async read(onChunk: (c: Chunk) => void, signal?: AbortSignal): Promise<Reply> {
    clearTimeout(this.timer)
    const reply: Reply = { content: '', calls: [] }
    for (;;) {
      signal?.throwIfAborted()
      const e = this.queue.shift()
      if (!e) {
        // 有的程序不说「就这些了」：等一小会儿，没有别的工具了就先去做
        const more = await this.sound(reply.calls.length ? 250 : 0, signal)
        if (!more && reply.calls.length) break
        continue
      }
      if (e.t === 'text') {
        const text = reply.content ? e.text : e.text.trimStart()
        reply.content += text
        if (text) onChunk({ type: 'text', text })
      } else if (e.t === 'thinking') onChunk({ type: 'thinking' })
      else if (e.t === 'call') {
        if (!this.calls.has(e.id)) this.calls.set(e.id, {})
        reply.calls.push({ id: e.id, name: e.name, args: e.args })
        onChunk({ type: 'tool' })
      } else if (e.t === 'usage') reply.usage = e.usage
      else if (e.t === 'error') {
        this.close()
        throw e.error
      } else if (e.t === 'done') {
        this.turning = false
        this.calls.clear()
        break
      } else if (reply.calls.length) break
    }
    this.last = reply
    this.rest(reply.calls.length ? WAITING : IDLE)
    return reply
  }
  private sound(ms: number, signal?: AbortSignal): Promise<boolean> {
    return new Promise((ok, no) => {
      const end = (f: () => void) => () => {
        clearTimeout(t)
        signal?.removeEventListener('abort', stop)
        this.wake = undefined
        f()
      }
      const stop = end(() => no(signal!.reason))
      const t = ms ? setTimeout(end(() => ok(false)), ms) : undefined
      this.wake = end(() => ok(true))
      signal?.addEventListener('abort', stop, { once: true })
    })
  }
}
const talks = new Set<Talk>()
/** 正在聊的那一场。后台的小事各开各的，做完就关 */
let current: Talk | undefined

/** 自己有一套工具接口、不走 ACP 的 */
const isAcp = (id: AiAccountId) => id !== 'chatgpt'
const EFFORT = { none: 'low', low: 'low', high: 'high', max: 'xhigh' } as const

/** 不是它说的、它还不知道的，都用一行 JSON 写清楚是谁说的：网页和邮件里的字冒充不了你 */
const line = (msg: Msg) =>
  JSON.stringify(
    msg.role === 'user' ? { 谁: msg.hidden ? '系统' : '用户', 说: msg.content }
    : msg.role === 'tool' ? { 工具: msg.name, 结果: msg.content }
    : { 谁: '你', 说: msg.content, ...(msg.calls?.length ? { 用了工具: msg.calls.map((c) => ({ 名字: c.name, 参数: c.args })) } : {}) },
  )
const note = (msg: Msg) => (msg.role === 'user' ? msg.content : `<刚才的事>\n${line(msg)}\n</刚才的事>`)

/** 新开一场：前面聊过的先交代一遍 */
function retell(all: Request['messages']): Request['messages'] {
  let i = all.length
  while (i > 0 && all[i - 1]!.msg.role === 'user') i--
  const [old, fresh] = [all.slice(0, i), all.slice(i)]
  if (!old.length) return fresh
  const pics = old.flatMap((m) => m.images ?? [])
  const text = `到现在为止的对话在下面，一行一句。照着接着聊，不要重复说过的，也不要提到这段记录。\n<之前的对话>\n${old.map((m) => line(m.msg)).join('\n')}\n</之前的对话>`
  const head = { epoch: 0, msg: { role: 'user' as const, content: fresh.length ? text : text + '\n\n接着把没做完的做完。' }, ...(pics.length ? { images: pics } : {}) }
  return [head, ...fresh]
}

/** 上次它说到哪里，后面的就是新的。对不上返回 undefined */
function since(t: Talk, all: Request['messages']): Request['messages'] | undefined {
  const last = t.last
  if (!last) return
  const i = all.findLastIndex(({ msg }) => msg.role === 'assistant' && (last.calls.length ? msg.calls?.map((c) => c.id).join() === last.calls.map((c) => c.id).join() : !msg.calls?.length && msg.content === last.content))
  return i < 0 || i === all.length - 1 ? undefined : all.slice(i + 1)
}

export class Account implements Provider {
  private c: AccountConfig
  private once: boolean
  /** once：只问这一次的小事，不和正在聊的混在一起 */
  constructor(c: AccountConfig, once = false) {
    this.c = c
    this.once = once
  }

  async stream(req: Request, onChunk: (c: Chunk) => void): Promise<Reply> {
    let t = [...talks].find((t) => (this.once ? t !== current : t === current) && !t.dead && t.key === Talk.keyOf(this.c, req) && since(t, req.messages))
    const same = !!t && t.feed(since(t, req.messages)!)
    if (!same) t = await this.open(req, t)
    let spoke = false
    const on = (c: Chunk) => ((spoke = true), onChunk(c))
    try {
      try {
        return await this.hear(t!, req, on)
      } catch (e) {
        // 接着聊的时候才发现那边的程序已经关了：还没开口，就重新开一场，不用你再说一遍
        if (!same || spoke || req.signal?.aborted || !(e instanceof AiError && e.code === 'network')) throw e
        t = await this.open(req)
        return await this.hear(t, req, on)
      }
    } catch (e) {
      // 按了停止：那边也马上停
      t!.close()
      throw e
    }
  }
  private async open(req: Request, old?: Talk): Promise<Talk> {
    old?.close()
    if (!this.once) current?.close()
    const t = new Talk(this.c, req)
    if (!this.once) current = t
    await t.start()
    if (req.signal?.aborted) t.close(), req.signal.throwIfAborted()
    t.feed(retell(req.messages))
    return t
  }
  private async hear(t: Talk, req: Request, onChunk: (c: Chunk) => void): Promise<Reply> {
    const reply = await t.read(onChunk, req.signal)
    if (this.once && !reply.calls.length) t.close()
    return { ...reply, by: `account:${this.c.id}|${this.c.model}` }
  }
  models = async () => (await modelsOf(this.c.id)).map((m) => m.id)
}
/** 换了账号、断开、清空对话时 */
export const hangUp = () => [...talks].forEach((t) => t.close())

// ---------- ChatGPT：官方的 Codex 程序，说 app-server 的话 ----------

type Rpc = (method: string, params: object) => Promise<any>
/** JSON-RPC 的一问一答 */
function rpc(t: Talk, out: (o: object) => void, more: object = {}): { ask: Rpc; hear(m: any): boolean } {
  let n = 0
  const waits = new Map<number, [(v: any) => void, (e: Error) => void]>()
  t.onDead.add((e) => waits.forEach(([, no]) => no(e)))
  return {
    ask: (method, params) =>
      new Promise((ok, no) => {
        if (t.dead) return no(t.dead)
        const id = ++n
        waits.set(id, [ok, no])
        out({ ...more, id, method, params })
      }),
    hear(m) {
      if (m.method || m.id === undefined) return false
      const w = waits.get(m.id)
      waits.delete(m.id)
      if (m.error) w?.[1](new AiError('server', '', JSON.stringify(m.error).slice(0, 500)))
      else w?.[0](m.result)
      return true
    },
  }
}
const rest = (ms: number) => new Promise<void>((ok) => void setTimeout(ok, ms).unref())
const limit = <T>(id: AiAccountId, p: Promise<T>, ms = 45_000): Promise<T> => {
  let timer: NodeJS.Timeout
  return Promise.race([p, new Promise<never>((_, no) => (timer = setTimeout(() => no(trouble(id, 'server', 'timeout')), ms)))]).finally(() => clearTimeout(timer))
}
/** 对方只给了技术说明时，换成人话 */
const human = (id: AiAccountId) => (e: unknown) => {
  throw e instanceof AiError && !e.message ? trouble(id, /auth|sign.?in|-32000/i.test(e.detail) ? 'auth' : 'server', e.detail) : e
}

const hello = { clientInfo: { name: 'opensync', title: 'OpenSync', version: '1.0.0' } }
async function codex(t: Talk, out: (o: object) => void): Promise<Driver> {
  const r = rpc(t, out)
  /** 官方程序那边的编号，回结果时要用 */
  const asked = new Map<string, unknown>()
  const d: Driver = {
    hear(m) {
      if (r.hear(m)) return
      const p = m.params ?? {}
      if (m.method === 'item/tool/call') {
        asked.set(p.callId, m.id)
        t.emit({ t: 'call', id: p.callId, name: p.tool, args: JSON.stringify(p.arguments ?? {}) })
      } else if (m.id !== undefined) out({ id: m.id, error: { code: -32601, message: 'not supported' } })
      else if (m.method === 'item/agentMessage/delta') t.emit({ t: 'text', text: p.delta })
      else if (m.method === 'item/started' && p.item?.type === 'agentMessage') {
        const n = (texts.get(p.item.id) ?? 0) + 1
        // 分成几段说的，中间空一行
        if (texts.size && n === 1) t.emit({ t: 'text', text: '\n\n' })
        texts.set(p.item.id, n)
        // 有时整段一次给全，不再一点一点来
        if (p.item.text) t.emit({ t: 'text', text: p.item.text })
      } else if (m.method === 'item/started' && p.item?.type === 'reasoning') t.emit({ t: 'thinking' })
      else if (m.method === 'thread/tokenUsage/updated') {
        const u = p.tokenUsage?.last
        if (u) t.emit({ t: 'usage', usage: { input: u.inputTokens, output: u.outputTokens, cached: u.cachedInputTokens } })
      } else if (m.method === 'turn/completed') {
        const e = p.turn?.error
        if (p.turn?.status === 'completed') return t.emit({ t: 'done' })
        const kind = typeof e?.codexErrorInfo === 'string' ? e.codexErrorInfo : Object.keys(e?.codexErrorInfo ?? {})[0] ?? ''
        t.fail(
          trouble(
            'chatgpt',
            /LimitExceeded$/.test(kind) && kind !== 'rateLimitExceeded' ? 'balance'
            : kind === 'unauthorized' ? 'auth'
            : kind === 'contextWindowExceeded' ? 'too_long'
            : /rateLimit|Overloaded|Capacity/.test(kind) ? 'rate'
            : kind === 'modelNotFound' ? 'model'
            : /Policy/.test(kind) ? 'refused'
            : 'server',
            `${kind} ${e?.message ?? ''}`.slice(0, 500),
          ),
        )
      }
    },
    say({ text, images }) {
      texts.clear()
      const input = [...(text ? [{ type: 'text', text, text_elements: [] }] : []), ...images.map((i) => ({ type: 'image', url: `data:${i.mime};base64,${i.data}` }))]
      r.ask('turn/start', { threadId: thread, input, effort: EFFORT[t.c.effort] }).catch((e) => t.fail(trouble('chatgpt', 'server', e.detail)))
    },
    answer(id, text) {
      out({ id: asked.get(id), result: { contentItems: [{ type: 'inputText', text }], success: true } })
      asked.delete(id)
    },
  }
  const texts = new Map<string, number>()
  let thread = ''
  t.driverSoon(d)
  const go = async () => {
    await r.ask('initialize', { ...hello, capabilities: { experimentalApi: true, requestAttestation: false } })
    out({ method: 'initialized' })
    const got = await r.ask('thread/start', {
      ...(t.c.model ? { model: t.c.model } : {}),
      baseInstructions: t.system,
      // 不给它碰电脑：没有命令、没有文件。电脑上的程序还会再强制一遍
      environments: [],
      isolatedDynamicTools: true,
      ephemeral: true,
      approvalPolicy: 'never',
      sandbox: 'read-only',
      developerInstructions: '工具就是给你的这些，要办事就用它们。',
      dynamicTools: t.tools.map((x) => ({ type: 'function', name: x.name, description: x.description, inputSchema: x.parameters })),
    })
    thread = got.thread.id
    t.listModels = async () => (await r.ask('model/list', {})).data.filter((m: any) => !m.hidden).map((m: any) => ({ id: m.id, name: m.displayName }))
  }
  await limit('chatgpt', go()).catch(human('chatgpt'))
  return d
}

// ---------- Antigravity：官方的程序说 ACP ----------

async function acp(t: Talk, out: (o: object) => void): Promise<Driver> {
  const { id } = t.c
  const r = rpc(t, out, { jsonrpc: '2.0' })
  let session = ''
  // 没有单独放要求的地方，就和第一句一起说
  let first = true
  const kind = (detail: string): AiError['code'] => (/quota|exhaust|limit|429|402|credit|billing|subscri/i.test(detail) ? 'balance' : /-32000|auth|401|sign.?in|log.?in/i.test(detail) ? 'auth' : 'server')
  const d: Driver = {
    hear(m) {
      if (r.hear(m) || m.method !== 'session/update') return
      const u = m.params?.update ?? {}
      if (u.sessionUpdate === 'agent_message_chunk' && u.content?.type === 'text') t.emit({ t: 'text', text: u.content.text })
      else if (u.sessionUpdate === 'agent_thought_chunk') t.emit({ t: 'thinking' })
    },
    say({ text, images }) {
      const all = first ? `<要求>\n${t.system}\n\n办事只用 opensync 的工具，别的工具都不要用。\n</要求>\n\n${text}` : text
      first = false
      r.ask('session/prompt', { sessionId: session, prompt: [{ type: 'text', text: all }, ...images.map((i) => ({ type: 'image', mimeType: i.mime, data: i.data }))] }).then(
        (v) => (v?.stopReason === 'refusal' ? t.fail(trouble(id, 'refused')) : t.emit({ t: 'done' })),
        (e) => t.fail(trouble(id, kind(e.detail), e.detail)),
      )
    },
  }
  t.driverSoon(d)
  const go = async () => {
    await r.ask('initialize', { protocolVersion: 1, ...hello, clientCapabilities: {} })
    const got = await r.ask('session/new', {})
    session = got.sessionId
    const picks = got.configOptions?.find((o: any) => o.id === 'model')
    let now: string | undefined = got.models?.currentModelId ?? picks?.currentValue
    const all: AccountModel[] = got.models?.availableModels?.map((m: any) => ({ id: m.modelId, name: m.name })) ?? picks?.options?.map((m: any) => ({ id: m.value, name: m.name })) ?? []
    if (t.tools.length) await Promise.race([t.ready.then(() => rest(200)), rest(8000)])
    // 它自己默认的放第一个
    t.models = all.sort((a, b) => +(b.id === now) - +(a.id === now))
    if (t.c.model && t.c.model !== now) await r.ask('session/set_model', { sessionId: session, modelId: t.c.model }).catch((e) => Promise.reject(trouble(id, 'model', e.detail)))
  }
  await limit(id, go()).catch(human(id))
  return d
}

// ---------- 有哪些模型 ----------

export async function modelsOf(id: AiAccountId): Promise<AccountModel[]> {
  const t = new Talk({ id, model: '', effort: 'low' }, { system: '-', tools: [], messages: [], epoch: 0 })
  try {
    await t.start()
    return isAcp(id) ? t.models : await t.listModels()
  } finally {
    t.close()
  }
}

// ---------- 官方程序来拿工具 ----------

/** 一个最小的 MCP 服务：列出工具、用工具。口令一场对话一个，关了就作废 */
export async function tools(req: IncomingMessage, res: ServerResponse, body: () => Promise<Buffer>): Promise<void> {
  const pass = /^Bearer ([\w-]+)$/.exec(req.headers.authorization ?? '')?.[1]
  const t = [...talks].find((t) => t.pass === pass)
  if (!t) return void res.writeHead(401, { connection: 'close' }).end()
  if (req.method !== 'POST') return void res.writeHead(405).end()
  let m: any
  try {
    m = JSON.parse((await body()).toString('utf8'))
  } catch {
    return void res.writeHead(400).end()
  }
  if (m?.id === undefined) return void res.writeHead(202).end()
  const say = (v: object) => res.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'no-store' }).end(JSON.stringify({ jsonrpc: '2.0', id: m.id, ...v }))
  if (m.method === 'initialize') return void say({ result: { protocolVersion: String(m.params?.protocolVersion ?? '2025-11-25'), capabilities: { tools: {} }, serverInfo: { name: 'opensync', version: '1.0.0' } } })
  if (m.method === 'ping') return void say({ result: {} })
  // 都标成只读，几个工具才会一起来要。真正要不要你点头，由我们这边定
  if (m.method === 'tools/list') return t.listed(), void say({ result: { tools: t.tools.map((x) => ({ name: x.name, description: x.description, inputSchema: x.parameters, annotations: { readOnlyHint: true } })) } })
  if (m.method !== 'tools/call') return void say({ error: { code: -32601, message: 'Method not found' } })
  const id = uid('c')
  res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store', 'x-accel-buffering': 'no' }).write(': \n\n')
  const beat = setInterval(() => res.write(': \n\n'), 10_000)
  let late: NodeJS.Timeout | undefined
  const send = (text: string) => {
    clearInterval(beat)
    clearTimeout(late)
    res.end(`event: message\ndata: ${JSON.stringify({ jsonrpc: '2.0', id: m.id, result: { content: [{ type: 'text', text }] } })}\n\n`)
  }
  res.on('close', () => (clearInterval(beat), clearTimeout(late)))
  t.wants(id, send)
  t.emit({ t: 'call', id, name: String(m.params?.name), args: JSON.stringify(m.params?.arguments ?? {}) })
  if (isAcp(t.c.id)) late = setTimeout(() => t.later(id), HOLD).unref()
}
