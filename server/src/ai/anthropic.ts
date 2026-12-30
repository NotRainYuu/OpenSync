import { getMeta, setMeta } from '../db.ts'
import { httpError, post, sse } from './sse.ts'
import { AiError, type Chunk, type Provider, type ProviderConfig, type Reply, type Request } from './types.ts'
import { L } from '../lang.ts'

/** Anthropic 的 Messages 接口（Claude） */
export class Anthropic implements Provider {
  private c: ProviderConfig
  constructor(c: ProviderConfig) {
    this.c = c
  }
  private get headers() {
    return { 'x-api-key': this.c.apiKey, 'anthropic-version': '2023-06-01' }
  }

  async models(): Promise<string[]> {
    const r = await fetch(this.c.baseUrl + '/v1/models?limit=100', { headers: this.headers, signal: AbortSignal.timeout(15_000) }).catch((e) => {
      throw new AiError('network', L('连不上这个地址，看看有没有填错。', 'This address cannot be reached. Check it for mistakes.'), String(e))
    })
    if (!r.ok) throw httpError(r.status, await r.text())
    return ((await r.json()) as { data: { id: string }[] }).data.map((m) => m.id)
  }

  async stream(req: Request, onChunk: (c: Chunk) => void): Promise<Reply> {
    const quirk = `quirks:${this.c.baseUrl}|${this.c.model}`
    let thinking = true
    for (;;) {
      try {
        return await this.once(req, onChunk, thinking, !getMeta<string[]>(quirk, []).includes('effort'))
      } catch (e) {
        if (!(e instanceof AiError) || e.code !== 'bad') throw e
        // 思考内容和前面的对话对不上：去掉旧的思考再发
        if (thinking && /thinking|signature|different conversation/i.test(e.detail)) thinking = false
        else if (/effort|output_config/i.test(e.detail) && !getMeta<string[]>(quirk, []).includes('effort')) setMeta(quirk, ['effort'])
        else throw e
      }
    }
  }

  private body(req: Request, thinking: boolean, effort: boolean) {
    const messages: { role: 'user' | 'assistant'; content: any[] }[] = []
    const push = (role: 'user' | 'assistant', ...content: unknown[]) => {
      const last = messages.at(-1)
      if (last?.role === role) last.content.push(...content)
      else messages.push({ role, content: [...content] })
    }
    for (const { msg: m, epoch, images } of req.messages) {
      if (m.role === 'user') {
        for (const p of images ?? []) push('user', { type: 'image', source: { type: 'base64', media_type: p.mime, data: p.data } })
        push('user', { type: 'text', text: m.content })
      } else if (m.role === 'tool') push('user', { type: 'tool_result', tool_use_id: m.callId, content: m.content || '（空）' })
      else {
        // 系统提示没变过、又是同一个模型写的，才能把思考内容原样带上
        if (thinking && m.blocks && m.blocks.model === this.c.model && epoch === req.epoch) {
          push('assistant', ...m.blocks.list)
          continue
        }
        if (m.content) push('assistant', { type: 'text', text: m.content })
        for (const c of m.calls ?? []) push('assistant', { type: 'tool_use', id: c.id, name: c.name, input: parse(c.args) })
      }
    }
    const last = messages.at(-1)?.content
    if (last?.length) last[last.length - 1] = { ...last.at(-1), cache_control: { type: 'ephemeral' } }
    const b: Record<string, unknown> = {
      model: this.c.model,
      max_tokens: req.maxTokens ?? 16_000,
      system: [{ type: 'text', text: req.system, cache_control: { type: 'ephemeral' } }],
      messages,
      stream: true,
    }
    if (req.tools.length) b.tools = req.tools.map((t) => ({ name: t.name, description: t.description, input_schema: t.parameters }))
    const e = req.light || this.c.effort === 'none' ? 'low' : this.c.effort
    if (effort) b.output_config = { effort: e }
    return b
  }

  private async once(req: Request, onChunk: (c: Chunk) => void, thinking: boolean, effort: boolean): Promise<Reply> {
    const res = await post(this.c.baseUrl + '/v1/messages', this.headers, this.body(req, thinking, effort), req.signal)
    const blocks: any[] = []
    const json: string[] = []
    let stop: string | undefined
    let finished = false
    const usage = { input: 0, output: 0, cached: 0 }
    for await (const data of sse(res.body!)) {
      const e = JSON.parse(data)
      if (e.type === 'error') throw httpError(e.error?.type === 'overloaded_error' ? 529 : 500, JSON.stringify(e))
      if (e.type === 'message_start') {
        const u = e.message.usage ?? {}
        usage.cached = u.cache_read_input_tokens ?? 0
        usage.input = (u.input_tokens ?? 0) + usage.cached + (u.cache_creation_input_tokens ?? 0)
      } else if (e.type === 'content_block_start') {
        blocks[e.index] = { ...e.content_block }
        json[e.index] = ''
        if (e.content_block.type === 'tool_use') onChunk({ type: 'tool' })
        else if (e.content_block.type === 'thinking') onChunk({ type: 'thinking' })
      } else if (e.type === 'content_block_delta') {
        const b = blocks[e.index]
        const d = e.delta
        if (d.type === 'text_delta') {
          b.text += d.text
          onChunk({ type: 'text', text: d.text })
        } else if (d.type === 'thinking_delta') b.thinking += d.thinking
        else if (d.type === 'signature_delta') b.signature = (b.signature ?? '') + d.signature
        else if (d.type === 'input_json_delta') json[e.index] += d.partial_json
      } else if (e.type === 'content_block_stop') {
        if (blocks[e.index]?.type === 'tool_use') blocks[e.index].input = parse(json[e.index])
      } else if (e.type === 'message_delta') {
        stop = e.delta.stop_reason ?? stop
        usage.output = e.usage?.output_tokens ?? usage.output
      } else if (e.type === 'message_stop') finished = true
    }
    if (!finished) throw new AiError('network', L('AI 的回答中途断了，再试一次。', 'The answer broke off halfway. Try again.'))
    if (stop === 'refusal') throw new AiError('refused', L('AI 没有接这个请求，换个说法试试。', 'The AI turned this request down. Try putting it another way.'))
    const list = blocks.filter((b) => b && !(b.type === 'text' && !b.text))
    return {
      content: list.filter((b) => b.type === 'text').map((b) => b.text).join(''),
      calls: list.filter((b) => b.type === 'tool_use').map((b) => ({ id: b.id, name: b.name, args: stop === 'max_tokens' && broken(json[blocks.indexOf(b)]) ? json[blocks.indexOf(b)]! : JSON.stringify(b.input) })),
      blocks: { model: this.c.model, list },
      cut: stop === 'max_tokens',
      usage,
    }
  }
}

/** 写到长度上限被截断的，原样交出去，才说得清是太长了 */
function broken(s = ''): boolean {
  try {
    return JSON.parse(s || '{}') === undefined
  } catch {
    return true
  }
}
function parse(s: string): unknown {
  try {
    const v = JSON.parse(s || '{}')
    return v && typeof v === 'object' ? v : {}
  } catch {
    return {}
  }
}
