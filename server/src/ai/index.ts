import { getMeta, getSecret, setMeta, setSecret } from '../db.ts'
import { Friendly, hub } from '../hub.ts'
import type { AiState, AiTestResult } from '../protocol.ts'
import { Anthropic } from './anthropic.ts'
import { Demo } from './demo.ts'
import { OpenAI } from './openai.ts'
import { PRESETS, presets } from './presets.ts'
import { AiError, type Msg, type Provider, type ProviderConfig, type Request, type Tool } from './types.ts'
import { L } from '../lang.ts'

type Saved = Omit<ProviderConfig, 'apiKey'>
export interface AiInput {
  preset?: string
  model?: string
  baseUrl?: string
  apiKey?: string
  effort?: string
}
const EFFORTS = ['none', 'low', 'high', 'max'] as const

/** 环境变量里也能配，方便放到云服务器上 */
function fromEnv(): (Saved & { apiKey: string }) | undefined {
  const e = process.env
  const apiKey = e.AI_API_KEY || e.DEEPSEEK_API_KEY || ''
  if (!apiKey && !e.AI_BASE_URL && !e.AI_PRESET) return
  const p = PRESETS.find((p) => p.id === (e.AI_PRESET || (e.AI_BASE_URL ? 'custom' : 'deepseek')))
  if (!p) return
  const effort = EFFORTS.find((x) => x === e.AI_EFFORT) ?? 'low'
  return { preset: p.id, baseUrl: cleanUrl(e.AI_BASE_URL || p.baseUrl, p.id), model: e.AI_MODEL || p.models[0] || '', effort, apiKey }
}

function cleanUrl(raw: string, preset: string): string {
  let s = raw.trim()
  if (!s) return ''
  if (!/^https?:\/\//i.test(s)) s = (/^(localhost|127\.|192\.168\.|10\.)/.test(s) ? 'http://' : 'https://') + s
  let u: URL
  try {
    u = new URL(s)
  } catch {
    throw new Friendly(L('服务地址写得不对。', 'The service address does not look right.'), 'baseUrl')
  }
  let path = u.pathname.replace(/\/+$/, '').replace(/\/(chat\/completions|v1\/messages|models)$/, '')
  // 多数兼容服务都在 /v1 下面
  if (!path && preset === 'custom') path = '/v1'
  return u.origin + path
}

const isAnthropic = (c: Saved) => c.preset === 'anthropic' || /\/anthropic$/.test(c.baseUrl)

/** 密钥和它的地址绑在一起：换了地址就不会把旧密钥发过去 */
function savedKey(preset: string, baseUrl: string): string {
  const k = getSecret<{ key: string; host: string }>('ai:' + preset)
  if (k && baseUrl && k.host === new URL(baseUrl).host) return k.key
  const e = fromEnv()
  return e && e.preset === preset && e.baseUrl === baseUrl ? e.apiKey : ''
}

function current(): ProviderConfig | undefined {
  const s = getMeta<Saved | null>('ai', null) ?? fromEnv()
  if (!s) return
  const { preset, baseUrl, model, effort } = s
  return { preset, baseUrl, model, effort, apiKey: savedKey(preset, baseUrl) }
}

function resolve(input: AiInput = {}): ProviderConfig {
  const now = current()
  const preset = PRESETS.find((p) => p.id === (input.preset ?? now?.preset ?? 'deepseek'))
  if (!preset) throw new Friendly(L('没有这家 AI 服务。', 'There is no such AI service.'), 'preset')
  const same = now?.preset === preset.id ? now : undefined
  const baseUrl = cleanUrl(input.baseUrl || same?.baseUrl || preset.baseUrl, preset.id)
  if (!baseUrl) throw new Friendly(L('还没填服务地址。', 'The service address is still empty.'), 'baseUrl')
  const apiKey = input.apiKey?.trim() || savedKey(preset.id, baseUrl)
  if (preset.needsKey && !apiKey) throw new Friendly(L('还没填密钥。', 'The API key is still empty.'), 'apiKey')
  return {
    preset: preset.id,
    baseUrl,
    apiKey,
    model: input.model?.trim() || same?.model || preset.models[0] || '',
    effort: EFFORTS.find((e) => e === (input.effort ?? same?.effort)) ?? 'low',
  }
}

const make = (c: ProviderConfig): Provider =>
  isAnthropic(c) ? new Anthropic({ ...c, baseUrl: c.baseUrl.replace(/\/v1$/, '') }) : new OpenAI(c)
const demo = new Demo()

/** 只有一个模型时不用选 */
async function only(c: ProviderConfig): Promise<string> {
  const list = await make(c).models()
  if (list.length === 1) return list[0]!
  throw new Friendly(L('还没选模型。', 'No model is chosen yet.'), 'model')
}

let lastError: AiState['lastError']

export const ai = {
  state(): AiState {
    const c = current()
    const list = presets()
    const p = list.find((p) => p.id === c?.preset)
    const configured = !!c && !!c.model && !!p && (!p.needsKey || !!c.apiKey)
    return {
      configured,
      preset: c?.preset ?? 'deepseek',
      name: p?.name ?? 'DeepSeek',
      model: c?.model ?? '',
      baseUrl: c?.baseUrl ?? '',
      keyHint: c?.apiKey ? '••••' + c.apiKey.slice(-4) : '',
      effort: c?.effort ?? 'low',
      presets: list,
      voice: !hub.demo && !!ai.deepseekKey(),
      sees: !(c?.preset === 'deepseek' && /pro/.test(c.model)),
      ...(lastError ? { lastError } : {}),
    }
  },

  /** before 在查过没问题、真的要换之前调用 */
  async save(input: AiInput, before?: () => Promise<void>): Promise<AiState> {
    const c = resolve(input)
    if (!c.model) c.model = await only(c)
    await before?.()
    const { apiKey, ...rest } = c
    if (apiKey) setSecret('ai:' + c.preset, { key: apiKey, host: new URL(c.baseUrl).host })
    setMeta('ai', rest)
    // 以前记住的「这家不支持某个参数」可能已经过时
    setMeta(`quirks:${c.baseUrl}|${c.model}`, undefined)
    lastError = undefined
    hub.emit({ type: 'ai', ai: ai.state() })
    if (hub.demo) hub.setDemo(false)
    return ai.state()
  },

  async models(input: AiInput): Promise<string[]> {
    try {
      return (await make(resolve(input)).models()).sort()
    } catch (e) {
      throw friendly(e)
    }
  },

  provider(): Provider {
    if (hub.demo) return demo
    const c = current()
    const p = PRESETS.find((p) => p.id === c?.preset)
    if (!c || !c.model || (p?.needsKey && !c.apiKey)) throw new AiError('config', L('还没接上 AI。填好密钥就能聊了。', 'No AI is connected yet. Add an API key and you can start chatting.'))
    return make(c)
  },
  /** 直接给别的程序转发用的。密钥只在这台服务器里传 */
  raw(): ProviderConfig {
    const c = current()
    if (hub.demo || !c?.model) throw new AiError('config', L('还没接上 AI。填好密钥就能用了。', 'No AI is connected yet. Add an API key to use this.'))
    if (isAnthropic(c)) throw new Friendly(L('OpenCode 现在要配 DeepSeek 或其他 OpenAI 格式的 AI 才能用。', 'OpenCode needs DeepSeek or another AI in the OpenAI format for now.'))
    return c
  },
  /** 现在用的是哪家的哪个模型 */
  by(): string {
    if (hub.demo) return 'demo'
    const c = current()
    return `${c?.baseUrl}|${c?.model}`
  },
  /** 聊到多长就把前面的压成摘要（按 token 算） */
  budget(): number {
    const id = current()?.preset
    return hub.demo ? Infinity : id === 'ollama' ? 20_000 : id === 'custom' || id === 'siliconflow' ? 50_000 : 110_000
  },
  /** DeepSeek 的密钥，用它的联网搜索。聊天用别家模型时也可以用 */
  deepseekKey: () => savedKey('deepseek', PRESETS[0]!.baseUrl) || process.env.DEEPSEEK_API_KEY || '',

  report(e?: AiError) {
    const next = e && { code: e.code, message: e.message }
    if (JSON.stringify(next) === JSON.stringify(lastError)) return
    lastError = next
    hub.emit({ type: 'ai', ai: ai.state() })
  },

  /** 不带工具的小任务 */
  async ask(system: string, text: string, signal?: AbortSignal): Promise<string> {
    const r = await ai.provider().stream({ system, tools: [], messages: [{ epoch: 0, msg: { role: 'user', content: text } }], epoch: 0, light: true, maxTokens: 4000, signal }, () => {})
    return r.content.trim()
  },

  /** 真的发请求试一遍：能不能连、流不流式、会不会用工具、工具结果传回去行不行 */
  async test(input?: AiInput): Promise<AiTestResult> {
    const checks: AiTestResult['checks'] = []
    const start = Date.now()
    let c: ProviderConfig
    try {
      c = resolve(input)
      if (!c.model) c.model = await only(c)
    } catch (e) {
      return { ok: false, message: friendly(e).message, checks }
    }
    const p = make(c)
    const tool: Tool = {
      name: 'get_price',
      description: L('查一样东西的价格', 'Look up the price of an item'),
      parameters: { type: 'object', properties: { item: { type: 'string', description: L('东西的名字', 'Name of the item') } }, required: ['item'] },
    }
    const messages: Request['messages'] = [{ epoch: 0, msg: { role: 'user', content: L('用工具查一下苹果的价格，然后用一句话告诉我。', 'Use the tool to look up the price of apples, then tell me in one sentence.') } }]
    let first = 0
    let pieces = 0
    const on = () => (pieces++, (first ||= Date.now() - start))
    const ask = () => p.stream({ system: L('你是一个助理。需要数据时用工具，不要编。', 'You are an assistant. Use the tool when you need data. Never make it up.'), tools: [tool], messages, epoch: 0, signal: AbortSignal.timeout(90_000) }, on)
    try {
      const a = await ask()
      checks.push({ label: L('能连上，密钥有效', 'Connects, and the API key works'), ok: true, detail: c.model })
      const call = a.calls[0]
      let arg = ''
      try {
        arg = String(JSON.parse(call?.args || '{}').item ?? '')
      } catch {}
      const used = call?.name === 'get_price' && !!arg
      checks.push({ label: L('会用工具', 'Can use tools'), ok: used, detail: used ? L(`查了「${arg}」`, `Looked up “${arg}”`) : L('它没有用工具。连接器要靠工具，建议换一个支持工具的模型', 'It did not use the tool. Connectors need tools, so pick a model that supports them') })
      if (used) {
        messages.push({ epoch: 0, msg: { role: 'assistant', content: a.content, reasoning: a.reasoning, calls: a.calls, blocks: a.blocks, by: `${c.baseUrl}|${c.model}` } })
        messages.push({ epoch: 0, msg: { role: 'tool', callId: call.id, name: call.name, content: L('苹果 7.35 元一斤', 'Apples are $7.35 per kilo') } })
        const b = await ask()
        checks.push({ label: L('看得懂工具的结果', 'Understands tool results'), ok: /7[.．]35/.test(b.content), detail: b.content.slice(0, 60) })
      }
      checks.push({ label: L('边想边输出', 'Answers word by word'), ok: pieces > 3, detail: pieces > 3 ? L(`${(first / 1000).toFixed(1)} 秒开始出字`, `First words after ${(first / 1000).toFixed(1)} seconds`) : L('这个服务是一次性返回的，能用，只是要多等一会儿', 'This service sends the whole answer at once. It works, you just wait a little longer') })
    } catch (e) {
      const f = friendly(e)
      checks.push({ label: checks.length ? L('看得懂工具的结果', 'Understands tool results') : L('能连上，密钥有效', 'Connects, and the API key works'), ok: false, detail: f.message })
      return { ok: false, message: f.message, checks }
    }
    const ok = checks[1]?.ok === true && checks[2]?.ok === true
    return { ok, message: ok ? L('可以用了', 'Ready to use') : L('能聊天，但用工具有问题', 'It can chat, but has trouble with tools'), ms: Date.now() - start, checks }
  },
}

function friendly(e: unknown): Friendly {
  if (e instanceof Friendly) return e
  if (e instanceof AiError) return new Friendly(e.message, e.code)
  if ((e as Error)?.name === 'TimeoutError') return new Friendly(L('等了太久没有回应。', 'No answer after a long wait.'), 'network')
  return new Friendly(L('出了点问题：', 'Something went wrong: ') + String((e as Error)?.message ?? e).slice(0, 120), 'server', 500)
}

hub.ai = ai.state

export type { Msg }
