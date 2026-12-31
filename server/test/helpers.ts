import { spawn } from 'node:child_process'
import { mkdtempSync, readdirSync, rmSync, statSync } from 'node:fs'
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http'
import type { AddressInfo } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { deflateRawSync } from 'node:zlib'
import type { Card, Item, State } from '../src/protocol.ts'

export const read = async (req: IncomingMessage) => {
  const parts: Buffer[] = []
  for await (const c of req as AsyncIterable<Buffer>) parts.push(c)
  return Buffer.concat(parts).toString('utf8')
}
/** 有的电脑临时端口从 1024 开始分，会碰上 fetch 不肯连的那几个。碰上就换一个 */
const BLOCKED = [1719, 1720, 1723, 2049, 3659, 4045, 4190, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668, 6669, 6679, 6697, 10080]
export async function start(server: Server): Promise<string> {
  for (;;) {
    await new Promise<void>((ok) => server.listen(0, '127.0.0.1', ok))
    const { port } = server.address() as AddressInfo
    if (!BLOCKED.includes(port)) return server.unref(), `http://127.0.0.1:${port}`
    await new Promise((ok) => server.close(ok))
  }
}
export async function listen(f: (req: IncomingMessage, res: ServerResponse) => unknown): Promise<{ url: string; server: Server }> {
  const server = createServer((req, res) => void Promise.resolve(f(req, res)).catch((e) => (console.error(e), res.destroy())))
  return { url: await start(server), server }
}
export const reply = (res: ServerResponse, v: unknown, status = 200) => res.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(v))

export interface Turn {
  text?: string
  reasoning?: string
  calls?: [name: string, args: object | string][]
  status?: number
  error?: string
  /** 每段之间停多久，用来测试中途停止 */
  slow?: number
  /** 先想多久才开口 */
  wait?: number
  finish?: string
}
/** 假的 OpenAI 格式服务。按顺序回答，并记下收到的请求 */
export async function fakeAI() {
  const got: any[] = []
  const queue: (Turn | ((body: any) => Turn))[] = []
  const { url, server } = await listen(async (req, res) => {
    if (req.url === '/v1/models') return reply(res, { data: [{ id: 'fake-1' }] })
    const body = JSON.parse(await read(req))
    got.push(body)
    const next = queue.shift()
    const t = typeof next === 'function' ? next(body) : next
    if (!t) return reply(res, { error: { message: '测试没有准备这一步的回答' } }, 418)
    if (t.status) return reply(res, { error: { message: t.error ?? 'x' } }, t.status)
    res.writeHead(200, { 'content-type': 'text/event-stream' })
    const send = (delta: object, finish: string | null = null) => res.write(`data: ${JSON.stringify({ choices: [{ index: 0, delta, finish_reason: finish }] })}\n\n`)
    res.write(': keep-alive\n\n')
    if (t.wait) await new Promise((r) => setTimeout(r, t.wait))
    if (t.reasoning) send({ reasoning_content: t.reasoning })
    for (const p of (t.text ?? '').match(/[\s\S]{1,2}/g) ?? []) {
      send({ content: p })
      if (t.slow) await new Promise((r) => setTimeout(r, t.slow))
    }
    for (const [i, [name, args]] of (t.calls ?? []).entries()) {
      const s = typeof args === 'string' ? args : JSON.stringify(args)
      send({ tool_calls: [{ index: i, id: `call_${i}`, type: 'function', function: { name, arguments: '' } }] })
      for (const p of s.match(/[\s\S]{1,5}/g) ?? []) send({ tool_calls: [{ index: i, function: { arguments: p } }] })
    }
    send({}, t.finish ?? (t.calls?.length ? 'tool_calls' : 'stop'))
    res.write(`data: ${JSON.stringify({ choices: [], usage: { prompt_tokens: 100, completion_tokens: 10 } })}\n\ndata: [DONE]\n\n`)
    res.end()
  })
  return { url: url + '/v1', got, queue, server }
}

const TEMP = /^agent-(test|far|restart)-[A-Za-z0-9]{6}$/
let swept = false
/** 测试用的文件夹，跑完就删。被强行结束的来不及删，留给下一次：一个小时以前的都清掉 */
export function temp(name: 'test' | 'far' | 'restart'): string {
  if (!swept) {
    swept = true
    for (const n of readdirSync(tmpdir()).filter((n) => TEMP.test(n)))
      try {
        const d = join(tmpdir(), n)
        if (Date.now() - statSync(d).mtimeMs > 3600_000) rmSync(d, { recursive: true, force: true })
      } catch {}
  }
  const dir = mkdtempSync(join(tmpdir(), `agent-${name}-`))
  // 数据库和 Chrome 还占着文件，等自己退出了再由另一个小进程来删
  process.on('exit', () => {
    const rm = `setTimeout(() => require('fs').rmSync(process.argv[1], { recursive: true, force: true, maxRetries: 20, retryDelay: 300 }), 1500)`
    spawn(process.execPath, ['-e', rm, dir], { detached: true, stdio: 'ignore', windowsHide: true }).unref()
  })
  return dir
}

export function env(more: Record<string, string> = {}) {
  Object.assign(process.env, { AGENT_DATA: temp('test'), AGENT_TOKEN: 'test-token', AGENT_DEMO: '', AGENT_LANG: 'zh', PUBLIC_URL: '', AI_PRESET: '', AI_API_KEY: '', DEEPSEEK_API_KEY: '', LEARN_AFTER: '0', ...more })
}

/** 在本进程里开一个真的服务器，走真的接口 */
export async function boot() {
  const { makeServer } = await import('../src/http.ts')
  const { recover } = await import('../src/agent/engine.ts')
  await import('../src/push.ts')
  const { hub } = await import('../src/hub.ts')
  const server = makeServer()
  const url = await start(server)
  recover()
  const api = async <T = any>(method: string, path: string, body?: unknown, token = 'test-token'): Promise<T> => {
    const r = await fetch(url + path, { method, headers: { authorization: `Bearer ${token}` }, ...(body === undefined ? {} : { body: JSON.stringify(body) }) })
    const j = await r.json()
    if (!r.ok) throw Object.assign(new Error((j as any).error.message), { status: r.status, code: (j as any).error.code })
    return j as T
  }
  const state = () => api<State>('GET', '/v1/state')
  /** 等到满足条件，最多等一会儿 */
  const until = async <T>(f: (s: State) => T | undefined | false, ms = 15_000): Promise<T> => {
    const end = Date.now() + ms
    for (;;) {
      const s = await state()
      const v = f(s)
      if (v) return v
      if (Date.now() > end) throw new Error('等不到：' + f.toString() + '\n' + JSON.stringify(s.run) + '\n' + s.items.slice(-6).map((i) => JSON.stringify(i)).join('\n'))
      await new Promise((r) => setTimeout(r, 15))
    }
  }
  const card = <T extends Card['type']>(type: T, status?: string) =>
    until((s) => s.items.findLast((i) => i.card?.type === type && (!status || (i.card as any).status === status)) as (Item & { card: Extract<Card, { type: T }> }) | undefined)
  const idle = () => until((s) => s.run.state === 'idle' && s)
  let n = 0
  const say = (text: string, more: object = {}) => api('POST', '/v1/messages', { id: `u_${++n}_${Date.now()}`, text, ...more })
  const act = (id: string, a: object) => api('POST', `/v1/items/${id}/action`, a)
  return { url, api, state, until, card, idle, say, act, hub, server }
}

/** 做一个最简单的 zip，用来当 Word 和 Excel 文件 */
export const zip = (files: Record<string, string>) => {
  const parts: Buffer[] = []
  const dir: Buffer[] = []
  let at = 0
  for (const [name, s] of Object.entries(files)) {
    const raw = Buffer.from(s)
    const z = deflateRawSync(raw)
    const n = Buffer.from(name)
    const h = Buffer.alloc(30)
    h.writeUInt32LE(0x04034b50, 0)
    h.writeUInt16LE(8, 8)
    h.writeUInt32LE(z.length, 18)
    h.writeUInt32LE(raw.length, 22)
    h.writeUInt16LE(n.length, 26)
    const d = Buffer.alloc(46)
    d.writeUInt32LE(0x02014b50, 0)
    d.writeUInt16LE(8, 10)
    d.writeUInt32LE(z.length, 20)
    d.writeUInt32LE(raw.length, 24)
    d.writeUInt16LE(n.length, 28)
    d.writeUInt32LE(at, 42)
    parts.push(h, n, z)
    dir.push(d, n)
    at += 30 + n.length + z.length
  }
  const e = Buffer.alloc(22)
  e.writeUInt32LE(0x06054b50, 0)
  e.writeUInt16LE(Object.keys(files).length, 10)
  e.writeUInt32LE(at, 16)
  return Buffer.concat([...parts, ...dir, e])
}
