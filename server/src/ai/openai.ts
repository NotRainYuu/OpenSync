import { getMeta, setMeta } from '../db.ts'
import { httpError, post, sse } from './sse.ts'
import { AiError, type Chunk, type Provider, type ProviderConfig, type Reply, type Request, type ToolCall } from './types.ts'
import { L } from '../lang.ts'

/**
 * OpenAI 格式的接口：DeepSeek、OpenAI、通义千问、Kimi、智谱、硅基流动、OpenRouter、Gemini、Ollama 等都用它。
 *
 * 各家支持的参数不一样。先按最完整的发，对方报错说不认识哪个，就去掉哪个再试，并记住。
 */
type Extra = 'usage' | 'effort' | 'thinking' | 'images' | 'maxTokens'

const NO_PICTURES =
  /(not|n't|no) (support|accept|allow|have).{0,60}(image|vision|multimodal|picture)|unknown variant.{0,5}image_url|image_url.{0,40}only supported|(image|vision|multimodal).{0,40}(is|are) not (supported|available|enabled)|text[- ]only|no endpoints.{0,30}image input|content.{0,30}(must|should) be a? ?(valid )?string|不支持.{0,12}(图片|图像|视觉|多模态)/i

export class OpenAI implements Provider {
  private c: ProviderConfig
  constructor(c: ProviderConfig) {
    this.c = c
  }

  get by() {
    return `${this.c.baseUrl}|${this.c.model}`
  }
  private get key() {
    return 'quirks:' + this.by
  }
  private get off(): Extra[] {
    return getMeta<Extra[]>(this.key, [])
  }
  private get headers() {
    return this.c.apiKey ? { authorization: `Bearer ${this.c.apiKey}` } : ({} as Record<string, string>)
  }

  async models(): Promise<string[]> {
    const r = await fetch(this.c.baseUrl + '/models', { headers: this.headers, signal: AbortSignal.timeout(15_000) }).catch((e) => {
      throw new AiError('network', L('连不上这个地址，看看有没有填错。', 'This address cannot be reached. Check it for mistakes.'), String(e))
    })
    if (!r.ok) throw httpError(r.status, await r.text())
    const j = (await r.json()) as { data?: { id: string }[] }
    return (j.data ?? []).map((m) => m.id.replace(/^models\//, ''))
  }

  async stream(req: Request, onChunk: (c: Chunk) => void): Promise<Reply> {
    for (;;) {
      const off = this.off
      try {
        return await this.once(req, off, onChunk)
      } catch (e) {
        if (!(e instanceof AiError) || e.code !== 'bad') throw e
        const drop = this.culprit(e.detail, off, req)
        if (!drop) throw e
        setMeta(this.key, [...off, drop])
      }
    }
  }

  /** 从报错里看是哪个参数对方不认识 */
  private culprit(detail: string, off: Extra[], req: Request): Extra | undefined {
    const hit = (x: Extra, re: RegExp) => !off.includes(x) && re.test(detail)
    if (hit('usage', /stream_options|include_usage/i)) return 'usage'
    if (hit('maxTokens', /max_tokens|max_completion_tokens/i)) return 'maxTokens'
    if (hit('thinking', /reasoning_content|thinking/i)) return 'thinking'
    if (hit('effort', /reasoning_effort|reasoning/i)) return 'effort'
    // 只有说「这个模型不收图片」才记住；某一张图太大或格式不对，不能怪模型
    if (req.messages.some((m) => m.images?.length) && hit('images', NO_PICTURES)) return 'images'
    return undefined
  }

  private body(req: Request, off: Extra[]) {
    const deepseek = this.c.preset === 'deepseek'
    const messages: Record<string, unknown>[] = [{ role: 'system', content: req.system }]
    for (const { msg: m, images } of req.messages) {
      if (m.role === 'user') {
        const pics = images ?? []
        if (pics.length && !off.includes('images'))
          messages.push({
            role: 'user',
            content: [
              ...pics.map((p) => ({ type: 'image_url', image_url: { url: `data:${p.mime};base64,${p.data}`, ...(p.small ? { detail: 'low' } : {}) } })),
              { type: 'text', text: m.content },
            ],
          })
        else messages.push({ role: 'user', content: m.content + (pics.length ? '\n（用户发了图片，但现在用的模型看不了图。告诉用户换一个能看图的模型，例如 deepseek-flash。）' : '') })
      } else if (m.role === 'tool') messages.push({ role: 'tool', tool_call_id: m.callId, content: m.content })
      else {
        const a: Record<string, unknown> = { role: 'assistant', content: m.content || (m.calls?.length ? null : '') }
        const mine = m.by === this.by
        if (m.calls?.length)
          a.tool_calls = m.calls.map((c) => ({ ...(mine ? c.extra : {}), id: c.id, type: 'function', function: { name: c.name, arguments: valid(c.args) } }))
        // DeepSeek 带工具时要求每一条都带思考内容；别的模型写的没有，给空字符串
        if (!off.includes('thinking') && (deepseek || (mine && m.reasoning))) a.reasoning_content = m.reasoning ?? ''
        messages.push(a)
      }
    }
    const b: Record<string, unknown> = { model: this.c.model, messages, stream: true }
    if (req.tools.length) b.tools = req.tools.map((t) => ({ type: 'function', function: t }))
    if (!off.includes('usage')) b.stream_options = { include_usage: true }
    if (req.maxTokens && !off.includes('maxTokens')) b[this.c.preset === 'openai' ? 'max_completion_tokens' : 'max_tokens'] = req.maxTokens
    const effort = req.light ? 'none' : this.c.effort
    if (deepseek) {
      // 不思考时它默认最多写 8K，做一个小工具或长文件会断在半路
      if ((off.includes('thinking') || effort === 'none') && !req.maxTokens && !off.includes('maxTokens')) b.max_tokens = 32_000
      // 传回思考内容出过错的话，就关掉思考继续用
      if (off.includes('thinking') || effort === 'none') b.thinking = { type: 'disabled' }
      else b.reasoning_effort = effort
    } else if (this.c.preset === 'openai' && !off.includes('effort') && effort !== 'none') b.reasoning_effort = effort === 'max' ? 'high' : effort
    return b
  }

  private async once(req: Request, off: Extra[], onChunk: (c: Chunk) => void): Promise<Reply> {
    const res = await post(this.c.baseUrl + '/chat/completions', this.headers, this.body(req, off), req.signal)
    const calls: ToolCall[] = []
    const ids: string[] = []
    const out: Reply = { content: '', calls }
    let reasoning = ''
    let finish: string | undefined
    const inline = new InlineThinking()
    const text = (s: string) => {
      const { text, thinking } = inline.push(s)
      reasoning += thinking
      if (thinking) onChunk({ type: 'thinking' })
      if (text) {
        out.content += text
        onChunk({ type: 'text', text })
      }
    }
    // 有的兼容服务不理会 stream，直接回一整段
    if (/application\/json/.test(res.headers.get('content-type') ?? '')) {
      const j = (await res.json()) as any
      if (j.error) throw httpError(400, JSON.stringify(j))
      const m = j.choices?.[0]?.message ?? {}
      reasoning = m.reasoning_content ?? ''
      if (m.content) text(m.content)
      for (const c of m.tool_calls ?? []) calls.push({ id: newId(), name: c.function.name, args: asText(c.function.arguments), extra: extra(c) })
      finish = j.choices?.[0]?.finish_reason
    } else {
      for await (const data of sse(res.body!)) {
        if (data === '[DONE]') break
        let j: any
        try {
          j = JSON.parse(data)
        } catch {
          continue
        }
        if (j.error) throw httpError(Number(j.error.code) || 500, JSON.stringify(j))
        if (j.usage)
          out.usage = {
            input: j.usage.prompt_tokens ?? 0,
            output: j.usage.completion_tokens ?? 0,
            cached: j.usage.prompt_cache_hit_tokens ?? j.usage.prompt_tokens_details?.cached_tokens ?? 0,
          }
        const c = j.choices?.[0]
        if (!c) continue
        finish = c.finish_reason ?? finish
        const d = c.delta ?? {}
        const r = d.reasoning_content ?? d.reasoning
        if (typeof r === 'string' && r) {
          reasoning += r
          onChunk({ type: 'thinking' })
        }
        if (typeof d.content === 'string' && d.content) text(d.content)
        for (const t of d.tool_calls ?? []) {
          // 少数服务不给 index，或者每次都给完整的一条
          let i = typeof t.index === 'number' ? t.index : t.id ? ids.indexOf(t.id) : calls.length - 1
          // 还有的同时调用几个工具，却全都写 index 0，只有 id 不同
          if (t.id && ids[i] && ids[i] !== t.id && t.function?.name) i = ids.indexOf(t.id)
          const at = i >= 0 ? i : calls.length
          ids[at] ??= t.id
          // 有的服务每次都从 call_0 开始编号，换成自己的，免得重复
          const call = (calls[at] ??= { id: newId(), name: '', args: '' })
          const more = extra(t)
          if (more) call.extra = { ...call.extra, ...more }
          if (t.function?.name) call.name = call.name || t.function.name
          call.args += asText(t.function?.arguments)
          onChunk({ type: 'tool' })
        }
      }
    }
    const rest = inline.end()
    if (rest) {
      out.content += rest
      onChunk({ type: 'text', text: rest })
    }
    out.calls = calls.filter((c) => c?.name)
    if (reasoning) out.reasoning = reasoning
    out.cut = finish === 'length'
    if (finish === 'content_filter' && !out.content) throw new AiError('refused', L('AI 服务拦下了这次回答，换个说法试试。', 'The AI service blocked this answer. Try putting it another way.'))
    if (finish === 'insufficient_system_resource') throw new AiError('server', L('AI 服务现在太忙，稍后再试。', 'The AI service is too busy right now. Try again later.'))
    if (!finish && !out.content && !out.calls.length) throw new AiError('network', L('AI 的回答中途断了，再试一次。', 'The answer broke off halfway. Try again.'))
    return out
  }
}

const newId = () => 'call_' + crypto.randomUUID().replaceAll('-', '').slice(0, 20)
/** 传回历史时必须是合法的 JSON，否则有的服务会一直报错 */
function valid(args: string) {
  try {
    JSON.parse(args)
    return args
  } catch {
    return '{}'
  }
}
function extra(t: Record<string, unknown>): Record<string, unknown> | undefined {
  const { index: _i, id: _id, type: _t, function: _f, ...rest } = t
  return Object.keys(rest).length ? rest : undefined
}
const asText = (a: unknown) => (typeof a === 'string' ? a : a == null ? '' : JSON.stringify(a))

/** 有的本地模型把思考写在正文开头的 <think> 里，分出来，不给用户看 */
export class InlineThinking {
  private buf = ''
  private state: 'start' | 'think' | 'gap' | 'text' = 'start'
  push(s: string): { text: string; thinking: string } {
    if (this.state === 'text') return { text: s, thinking: '' }
    if (this.state === 'gap') {
      const text = s.trimStart()
      if (text) this.state = 'text'
      return { text, thinking: '' }
    }
    this.buf += s
    if (this.state === 'start') {
      const t = this.buf.trimStart()
      if ('<think>'.startsWith(t.slice(0, 7)) && t.length < 7) return { text: '', thinking: '' }
      if (!t.startsWith('<think>')) {
        this.state = 'text'
        const text = this.buf
        this.buf = ''
        return { text, thinking: '' }
      }
      this.state = 'think'
      this.buf = t.slice(7)
    }
    const i = this.buf.indexOf('</think>')
    if (i < 0) return { text: '', thinking: ' ' }
    const text = this.buf.slice(i + 8).trimStart()
    this.buf = ''
    this.state = text ? 'text' : 'gap'
    return { text, thinking: '' }
  }
  /** 结束时还扣着的内容。只有思考、没有正文时，思考就是全部内容 */
  end() {
    const b = this.buf
    this.buf = ''
    return this.state === 'text' ? '' : b
  }
}
