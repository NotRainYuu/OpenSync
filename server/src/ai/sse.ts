import { AiError } from './types.ts'
import { L } from '../lang.ts'

/** 逐条读 SSE 的 data 内容。心跳注释和空行跳过 */
export async function* sse(body: ReadableStream<Uint8Array>): AsyncGenerator<string> {
  const decoder = new TextDecoder()
  let buf = ''
  for await (const chunk of body as unknown as AsyncIterable<Uint8Array>) {
    buf += decoder.decode(chunk, { stream: true })
    let i: number
    while ((i = buf.indexOf('\n')) >= 0) {
      const line = buf.slice(0, i).replace(/\r$/, '')
      buf = buf.slice(i + 1)
      if (line.startsWith('data:')) yield line.slice(5).trim()
    }
  }
  if (buf.startsWith('data:')) yield buf.slice(5).trim()
}

/** 发请求；网络错误、限流和服务器忙会自动重试，最多三次 */
export async function post(url: string, headers: Record<string, string>, body: unknown, signal?: AbortSignal): Promise<Response> {
  for (let attempt = 0; ; attempt++) {
    let r: Response
    try {
      r = await fetch(url, {
        method: 'POST',
        headers: { 'content-type': 'application/json', ...headers },
        body: JSON.stringify(body),
        signal,
      })
    } catch (e) {
      if (signal?.aborted) throw e
      if (attempt >= 2) throw new AiError('network', L('连不上 AI 服务，看看网络和服务地址。', 'The AI service cannot be reached. Check your network and the service address.'), String((e as Error).cause ?? e))
      await pause(600 * 2 ** attempt, signal)
      continue
    }
    if (r.ok) return r
    const text = await r.text().catch(() => '')
    const busy = r.status === 429 || r.status >= 500
    // 余额不足有时也用 429，这种重试没有用
    if (busy && attempt < 2 && !/quota|balance|billing|insufficient/i.test(text)) {
      const after = Number(r.headers.get('retry-after'))
      await pause(after > 0 && after <= 20 ? after * 1000 : 1200 * 2 ** attempt, signal)
      continue
    }
    throw httpError(r.status, text)
  }
}

const pause = (ms: number, signal?: AbortSignal) =>
  new Promise<void>((ok, no) => {
    const t = setTimeout(ok, ms)
    signal?.addEventListener('abort', () => (clearTimeout(t), no(signal.reason)), { once: true })
  })

/** 每家说「太长了」的写法都不一样。认不出来的话，长对话会一直卡在同一个错误上 */
const TOO_LONG =
  /context.{0,20}(length|window)|too (long|many tokens)|maximum.{0,20}(tokens|length)|max (prompt |input |context )?length|token limit|max_seq_len|input length|(prompt|input).{0,30}exceed|超过.{0,12}(长度|上限|限制)|(长度|内容|prompt|输入).{0,8}(过长|超长|超出|超过)/i

export function httpError(status: number, text: string): AiError {
  let m = text
  let code = ''
  try {
    const j = JSON.parse(text)
    m = j.error?.message ?? j.message ?? (typeof j.error === 'string' ? j.error : text)
    code = String(j.error?.code ?? j.code ?? '')
  } catch {}
  m = String(m).slice(0, 600)
  const e = (code: AiError['code'], message: string) => new AiError(code, message, `${status} ${m}`)
  if (status === 401 || status === 403) return e('auth', L('密钥不对，或者没有权限用这个模型。去设置里检查一下。', 'The API key is wrong, or it may not use this model. Check it in Settings.'))
  if (status === 402 || /insufficient.?(balance|quota)|exceeded your current quota|余额不足|欠费/i.test(m)) return e('balance', L('AI 账户余额不足，充值后就能继续。', 'Your AI account has run out of credit. Top it up to continue.'))
  if (status === 429) return e('rate', L('问得太快，被限流了。等一会儿再试。', 'Too many requests in a short time. Wait a moment and try again.'))
  // OpenRouter 用 404 说「这个模型看不了图」，不是模型不存在
  if (status === 404 && /image input/i.test(m)) return e('bad', L('现在用的模型看不了图片。', 'The current model cannot see pictures.'))
  if (status === 404 || /model.{0,30}(not (exist|found)|does not exist)|unknown model|invalid model/i.test(m)) return e('model', L('没有这个模型，或者服务地址不对。去设置里换一个。', 'This model does not exist, or the service address is wrong. Change it in Settings.'))
  if (status === 413 || code === 'context_length_exceeded' || TOO_LONG.test(m)) return e('too_long', L('这次的内容太长了。', 'This is too long for the model.'))
  if (status >= 500) return e('server', L('AI 服务那边出错了，稍后再试。', 'The AI service had an error. Try again later.'))
  return e('bad', L(`AI 服务没有接受这次请求：${m.slice(0, 160)}`, `The AI service did not accept this request: ${m.slice(0, 160)}`))
}
