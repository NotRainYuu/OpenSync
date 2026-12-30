import { randomBytes } from 'node:crypto'
import type { IncomingMessage, ServerResponse } from 'node:http'
import { Readable } from 'node:stream'
import { Friendly } from '../hub.ts'
import { ai } from './index.ts'
import { L } from '../lang.ts'

/**
 * 把 AI 借给你电脑上的 OpenCode 用。它拿到的是一次一换的口令，只能问话，做完就作废；
 * 真的密钥不出这台服务器，用哪个模型也由这里定。
 */
const passes = new Map<string, { until: number; left: number }>()
const LONG = 2 * 3600_000
const TIMES = 400

export function lend(): string {
  // 先看能不能借，不能就马上说
  ai.raw()
  const now = Date.now()
  for (const [k, p] of passes) if (p.until < now) passes.delete(k)
  const pass = randomBytes(24).toString('base64url')
  passes.set(pass, { until: now + LONG, left: TIMES })
  return pass
}
export const takeBack = (pass: string) => void passes.delete(pass)

export async function lent(req: IncomingMessage, res: ServerResponse, body: () => Promise<Buffer>): Promise<void> {
  const say = (status: number, message: string) => void res.writeHead(status, { 'content-type': 'application/json', connection: 'close' }).end(JSON.stringify({ error: { message } }))
  const key = /^Bearer ([\w-]+)$/.exec(req.headers.authorization ?? '')?.[1] ?? ''
  const pass = passes.get(key)
  if (!pass || pass.until < Date.now() || pass.left-- <= 0) return passes.delete(key), say(401, L('这个口令不能用了', 'This pass no longer works'))
  let c: ReturnType<typeof ai.raw>
  let b: Record<string, unknown>
  try {
    c = ai.raw()
    b = JSON.parse((await body()).toString('utf8'))
  } catch (e) {
    return say(400, e instanceof Friendly ? e.message : L('读不懂', 'The request could not be read'))
  }
  if (!Array.isArray(b.messages)) return say(400, L('读不懂', 'The request could not be read'))
  const { max_completion_tokens: most, ...rest } = b
  const out: Record<string, unknown> = { ...rest, model: c.model }
  if (most) out[c.preset === 'openai' ? 'max_completion_tokens' : 'max_tokens'] = most
  if (c.preset === 'deepseek') {
    if (c.effort === 'none') out.thinking = { type: 'disabled' }
    else out.reasoning_effort = c.effort
  }
  const off = new AbortController()
  res.on('close', () => off.abort())
  try {
    const r = await fetch(`${c.baseUrl}/chat/completions`, { method: 'POST', headers: { 'content-type': 'application/json', ...(c.apiKey ? { authorization: `Bearer ${c.apiKey}` } : {}) }, body: JSON.stringify(out), signal: off.signal })
    res.writeHead(r.status, { 'content-type': r.headers.get('content-type') ?? 'application/json', 'cache-control': 'no-store' })
    if (r.body) Readable.fromWeb(r.body as never).on('error', () => res.destroy()).pipe(res)
    else res.end()
  } catch {
    if (!res.headersSent) say(502, L('连不上 AI', 'The AI cannot be reached'))
    else res.destroy()
  }
}
