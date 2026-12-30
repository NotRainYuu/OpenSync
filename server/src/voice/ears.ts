import { setTimeout as wait } from 'node:timers/promises'
import { ai } from '../ai/index.ts'
import { Friendly } from '../hub.ts'
import { FRAME, Gate, level, RATE_IN, wav } from './sound.ts'
import { unfinished } from './words.ts'
import { L } from '../lang.ts'

const TOOLS = process.env.DEEPSEEK_TOOLS_URL || 'https://api.deepseek.com/v1/tools'

/** 把一段声音听写成字。声音不存下来 */
export async function transcribe(pcm: Buffer): Promise<string> {
  for (let turn = 0; ; turn++) {
    const form = new FormData()
    form.append('file', new Blob([new Uint8Array(wav(pcm))], { type: 'audio/wav' }), 'a.wav')
    const r = await fetch(TOOLS + '/asr', { method: 'POST', headers: { authorization: 'Bearer ' + ai.deepseekKey() }, body: form, signal: AbortSignal.timeout(20_000) }).catch(() => undefined)
    if (r?.ok) return String(((await r.json()) as { text?: string }).text ?? '').trim()
    await r?.body?.cancel()
    if (r?.status === 401) throw new Friendly(L('DeepSeek 的密钥用不了，听写不了。到设置的 AI 里看一下。', 'The DeepSeek API key does not work, so it cannot listen. Check it in Settings, under AI.'))
    if (r?.status === 402) throw new Friendly(L('DeepSeek 的余额用完了，听写不了。', 'DeepSeek has run out of credit, so it cannot listen.'))
    // 太短或听不出来的，当作没说话
    if (r?.status === 400) return ''
    if (turn) throw new Friendly(r?.status === 429 ? L('听写的请求太多了，过几秒再说一遍。', 'Too many requests at once. Say it again in a few seconds.') : L('刚才没听清，再说一遍。', 'I did not catch that. Say it again.'))
    await wait(300)
  }
}

interface Out {
  /** 有人在说话，已经说了多少毫秒 */
  voice(ms: number): void
  /** 说完了一句。during：开口的时候它自己正在说。from、to：什么时候开口、什么时候停下 */
  text(text: string, during: boolean, from: number, to: number): void
  /** 有声音，但不是话 */
  quiet(): void
  error(message: string): void
}

const MS = 20
/** 停这么久就先送去听写，停到 DONE 才算说完：两件事同时等，回得快 */
const PEEK = 300
const DONE = 600
/** 听着没说完时，等到这么久 */
const LONG = 1500
/** 一次最多送这么长 */
const CUT = 50_000

/** 从一直来的声音里，分出一句一句的话 */
export class Ears {
  private rest = Buffer.alloc(0)
  private gate = new Gate()
  /** 最近几格是不是有声音 */
  private near: boolean[] = []
  /** 开口前的 0.3 秒，不然第一个字会被切掉 */
  private before: Buffer[] = []
  private now?: { at: number; frames: Buffer[]; parts: Promise<string>[]; voiced: number; silent: number; during: boolean; said?: { text?: string; bad?: Error } }
  private o: Out
  /** 它自己正在说：声音要更大才算有人插话 */
  private speaking: () => boolean
  constructor(o: Out, speaking: () => boolean) {
    this.o = o
    this.speaking = speaking
  }

  get hearing() {
    return !!this.now && this.now.silent < PEEK
  }
  feed(b: Buffer) {
    const all = this.rest.length ? Buffer.concat([this.rest, b]) : b
    let i = 0
    for (; i + FRAME <= all.length; i += FRAME) this.frame(all.subarray(i, i + FRAME))
    this.rest = Buffer.from(all.subarray(i))
  }
  /** 这一句是多久以前开口的 */
  get since() {
    return this.now ? Date.now() - this.now.at : 0
  }
  /** 到现在为止说了什么 */
  peek(): Promise<string> {
    return this.now ? transcribe(Buffer.concat(this.now.frames)) : Promise.resolve('')
  }
  /** 这一句不算 */
  drop() {
    this.now = undefined
    this.near = []
  }

  private frame(f: Buffer) {
    const speaking = this.speaking()
    const loud = this.gate.loud(level(f), speaking)
    this.near.push(loud)
    if (this.near.length > 10) this.near.shift()
    const s = this.now
    if (!s) {
      this.before.push(Buffer.from(f))
      if (this.before.length > 15) this.before.shift()
      if (this.near.filter(Boolean).length < 6) return
      this.now = { at: Date.now() - 120, frames: this.before, parts: [], voiced: 120, silent: 0, during: speaking }
      this.before = []
      this.o.voice(120)
      return
    }
    s.frames.push(Buffer.from(f))
    // 敲一下桌子不算又开口了
    if (loud && (s.silent < 100 || this.near.slice(-5).filter(Boolean).length >= 3)) {
      s.voiced += MS
      s.silent = 0
      s.said = undefined
      this.o.voice(s.voiced)
    } else s.silent += MS
    const long = s.frames.length * MS
    if (long >= CUT && (s.silent >= 100 || long >= CUT + 8000)) {
      s.parts.push(transcribe(Buffer.concat(s.frames)))
      s.parts.at(-1)!.catch(() => {})
      s.frames = []
    }
    if (s.silent >= PEEK && !s.said) {
      const said: { text?: string; bad?: Error } = (s.said = {})
      const last = s.voiced < 160 ? '' : s.frames.length ? transcribe(Buffer.concat(s.frames)) : ''
      Promise.all([...s.parts, last]).then((t) => (said.text = t.filter(Boolean).join(' ')), (e) => (said.bad = e))
    }
    if (s.silent < DONE || !s.said) return
    const { text, bad } = s.said
    if (bad) {
      this.drop()
      return this.o.error(bad.message)
    }
    if (text === undefined || (s.silent < LONG && unfinished(text))) return
    this.drop()
    if (/[\p{L}\p{N}]/u.test(text)) this.o.text(text, s.during, s.at, Date.now() - s.silent)
    else this.o.quiet()
  }
}
export const seconds = (pcm: Buffer) => pcm.length / 2 / RATE_IN
