import { WebSocket } from 'ws'
import { ai } from '../ai/index.ts'
import { hub } from '../hub.ts'
import { Shape } from './shape.ts'
import { RATE_OUT, tones } from './sound.ts'
import { elevenKey, MODEL, pace, voiceFor } from './voices.ts'
import { langOf, ready, speakable, upTo, weight } from './words.ts'
import { L } from '../lang.ts'

const TTS = (process.env.DEEPSEEK_TOOLS_URL || 'https://api.deepseek.com/v1/tools').replace(/^http/, 'ws') + '/tts'
const ELEVEN = (process.env.ELEVENLABS_URL || 'https://api.elevenlabs.io').replace(/^http/, 'ws') + '/v1/text-to-speech/'
/** 念字的那边这么久没有动静，就换一条线路 */
export const patience = { stuck: 8000 }
/** 念到哪里是估的，可能比算的快一点 */
const AHEAD = 800
/** 太长没念完时说的，用它正在说的那种话 */
const REST = { zh: '后面的你看屏幕。', en: 'The rest is on the screen.', th: 'ที่เหลือดูบนหน้าจอ', ja: '続きは画面を見てください。' }
/** 一次最多念这么多字，再多就让你看屏幕 */
const MAX = 1500

interface Out {
  audio(pcm: Buffer): void
  /** 正要念的一小段 */
  caption(text: string, fresh: boolean): void
  /** 开始说、说完了 */
  change(): void
  error(message: string): void
}
interface Piece {
  text: string
  /** 前面有多长 */
  at: number
  shown?: boolean
}
/** 一次要念的话。可以一边想一边往里加 */
export interface Speech {
  add(text: string): void
  finish(): void
  /** 不念了。已经在念的那一段不受影响 */
  drop(): void
}
class Talk implements Speech {
  raw = ''
  pieces: Piece[] = []
  size = 0
  done = false
  /** 已经送去念的有几段 */
  sent = 0
  /** 有多少毫秒的声音，从什么时候开始放 */
  ms = 0
  start = 0
  /** 被打断了，后面的没有放出来 */
  end?: number
  /** 声音全收到了 */
  full = false
  /** 不是念字，是拨号音 */
  pcm?: Buffer
  /** 开口时设的快慢 */
  rate = hub.prefs.voiceSpeed
  shape?: Shape
  private go: () => void
  private off: (t: Talk) => void
  constructor(go: () => void, off: (t: Talk) => void) {
    this.go = go
    this.off = off
  }
  drop() {
    this.done = true
    this.off(this)
  }
  /** 从念到的这一小段重新念起 */
  rewind(ms: number, speed: number) {
    const at = Math.max(0, ms) * speed
    this.pieces = this.pieces.filter((p, i) => (this.pieces[i + 1]?.at ?? this.size) > at)
    const from = this.pieces[0]?.at ?? this.size
    for (const p of this.pieces) (p.at -= from), (p.shown = false)
    this.size -= from
    this.sent = this.ms = this.start = 0
    this.full = false
  }
  add(text: string) {
    if (this.done) return
    this.raw += text
    for (;;) {
      const n = ready(this.raw, !this.pieces.length)
      if (!n) break
      this.push(this.raw.slice(0, n))
      this.raw = this.raw.slice(n)
    }
    this.go()
  }
  finish() {
    if (this.done) return
    this.push(this.raw)
    this.raw = ''
    this.done = true
    this.go()
  }
  private push(s: string) {
    let text = speakable(s)
    if (!/[\p{L}\p{N}]/u.test(text) || this.size > MAX) return
    // 列表的一行后面没有标点，连着念会听不清
    if (/\n\s*$/.test(s) && !/[。！？!?.，,；;：:…]$/.test(text)) text += /[\u3040-\u9fff]/.test(text) ? '。' : '.'
    this.pieces.push({ text, at: this.size })
    this.size += weight(text)
    if (this.size > MAX) this.pieces.push({ text: REST[langOf(this.pieces.map((p) => p.text).join(''))], at: this.size })
  }
  get text() {
    return this.pieces.map((p) => p.text).join('')
  }
}

/** 一条念字的线路，一条只念一次 */
class Wire {
  ws: WebSocket
  at = Date.now()
  open: Promise<boolean>
  bad = ''
  /** 已经说了「没有了」 */
  over = false
  voice: string
  native: number
  /** 送了字、一直没有声音回来 */
  stuck = () => {}
  private timer?: NodeJS.Timeout
  constructor(voice: string) {
    this.voice = voice
    this.native = pace(voice, hub.prefs.voiceSpeed).native
    this.ws = this.eleven
      ? new WebSocket(`${ELEVEN}${voice.slice(3)}/stream-input?model_id=${MODEL}&output_format=pcm_24000&auto_mode=true&inactivity_timeout=60`, { headers: { 'xi-api-key': elevenKey() }, handshakeTimeout: 8000 })
      : new WebSocket(`${TTS}?voice_id=${voice}&format=pcm&filter_markdown=true`, { headers: { authorization: 'Bearer ' + ai.deepseekKey() }, handshakeTimeout: 8000 })
    if (this.eleven) this.ws.once('open', () => this.send({ text: ' ', voice_settings: { speed: this.native } }))
    this.open = new Promise((ok) => {
      this.ws.once('open', () => ok(true))
      this.ws.once('close', () => ok(false))
    })
    this.ws.on('unexpected-response', (_q, r) => {
      this.bad = this.eleven ? '' : r.statusCode === 401 ? L('DeepSeek 的密钥用不了，念不了。到设置的 AI 里看一下。', 'The DeepSeek API key does not work, so it cannot speak. Check it in Settings, under AI.') : r.statusCode === 402 ? L('DeepSeek 的余额用完了，念不了。', 'DeepSeek has run out of credit, so it cannot speak.') : ''
      this.ws.terminate()
    })
    this.ws.on('error', () => {})
  }
  get eleven() {
    return this.voice.startsWith('el:')
  }
  text(text: string) {
    this.send(this.eleven ? { text: text.trimEnd() + ' ' } : { event: 'text', text })
  }
  finish() {
    this.over = true
    this.send(this.eleven ? { text: '' } : { event: 'finish_text' })
  }
  /** 收到的是声音、念完了，还是出错了 */
  read(d: Buffer, binary: boolean): { pcm?: Buffer; end?: string } {
    if (binary) return { pcm: d }
    let m: { event?: string; code?: string; audio?: string | null; isFinal?: boolean; error?: unknown } = {}
    try {
      m = JSON.parse(String(d))
    } catch {}
    if (!this.eleven) return m.event === 'finish' ? { end: m.code ?? '' } : {}
    return { ...(m.audio ? { pcm: Buffer.from(m.audio, 'base64') } : {}), ...(m.isFinal ? { end: 'success' } : m.error ? { end: 'error' } : {}) }
  }
  good(voice: string) {
    return this.fresh && this.voice === voice && this.native === pace(voice, hub.prefs.voiceSpeed).native
  }
  get fresh() {
    return this.ws.readyState <= WebSocket.OPEN && Date.now() - this.at < 45_000
  }
  send(v: object) {
    if (this.ws.readyState === WebSocket.OPEN) this.ws.send(JSON.stringify(v))
  }
  wait() {
    clearTimeout(this.timer)
    this.timer = setTimeout(() => this.stuck(), patience.stuck).unref()
  }
  calm() {
    clearTimeout(this.timer)
  }
  close() {
    this.calm()
    this.stuck = () => {}
    this.ws.removeAllListeners('message')
    this.ws.close()
  }
}

/** 把文字念出来。声音来得比放得快，这里算着放到哪里了，好知道被打断时念到了哪个字 */
export class Mouth {
  private o: Out
  private queue: Talk[] = []
  /** 声音还没放完的 */
  private playing: Talk[] = []
  private spare?: Wire
  private wire?: Wire
  /** 放到什么时候为止 */
  private until = 0
  private timer?: NodeJS.Timeout
  /** 一毫秒念多长。念完一次就按真的速度改 */
  private pace = 1 / 215
  private last = false
  private cut?: { talks: Talk[]; until: number; at: number }
  /** 最近放过的，用来认出自己的回声 */
  private past: Talk[] = []
  /** 线路断了，先等着 */
  private held = false
  /** 你选的声音这次念不出来，这一通先用原来的 */
  private plain = false
  constructor(o: Out) {
    this.o = o
  }

  private pick(text = '') {
    const v = voiceFor(text)
    return this.plain && v.startsWith('el:') ? 'stella' : v
  }
  get speaking() {
    return Date.now() < this.until || this.queue.some((t) => t.pieces.length || t.pcm)
  }
  /** 先把线路接好，开口能快零点几秒 */
  warm() {
    const voice = this.pick()
    if (this.spare?.good(voice)) return
    this.spare?.close()
    this.spare = new Wire(voice)
  }
  open(): Speech {
    const t = new Talk(() => this.pump(), (t) => this.drop(t))
    this.queue.push(t)
    return t
  }
  say(text: string) {
    const t = this.open()
    t.add(text)
    t.finish()
  }
  press(digits: string) {
    const t = this.open() as Talk
    t.pcm = tones(digits)
    t.finish()
  }
  /** 喇叭什么时候安静下来的。还在放就是现在 */
  get ended() {
    return this.speaking ? Date.now() : Math.max(0, ...this.past.map((t) => Math.min(t.end ?? Infinity, t.start + t.ms)))
  }
  /** 从多久以前到现在，喇叭里放了什么 */
  recent(ms: number): string {
    const now = Date.now()
    this.past = this.past.filter((t) => t.start + t.ms > now - 60_000)
    return this.past.map((t) => {
      const v = this.speed(t)
      return t.text.slice(upTo(t.text, (now - ms - t.start) * v).length, upTo(t.text, Math.max(0, (t.end ?? now) + AHEAD - t.start) * v).length)
    }).join('')
  }
  /** 还没轮到念的，拿掉；正在念的不管 */
  private drop(t: Talk) {
    const i = this.queue.indexOf(t)
    if (i < 0) return
    // 已经在出声的，把送去的念完
    if (t.start + t.ms > Date.now()) return this.pump()
    this.queue.splice(i, 1)
    if (!i) {
      this.wire?.close()
      this.wire = undefined
    }
    this.pump()
  }
  /** 线路断了：停在这里，记着念到哪一段 */
  hold() {
    if (this.held) return
    const now = Date.now()
    this.held = true
    this.wire?.close()
    this.wire = undefined
    const all = [...this.playing.filter((t) => t.start + t.ms > now), ...this.queue.filter((t) => !this.playing.includes(t) || t.start + t.ms <= now)]
    for (const t of all) if (t.ms) t.rewind(now - t.start, this.speed(t))
    this.queue = all.filter((t) => !t.pcm && (t.pieces.length || !t.done))
    this.playing = []
    this.until = 0
    this.tick()
  }
  /** 接上了，从那一段接着念 */
  resume() {
    this.held = false
    this.pump()
  }
  /** 马上闭嘴 */
  stop() {
    const now = Date.now()
    for (const t of this.past) t.end ??= now
    this.cut = { talks: this.playing.filter((t) => t.start + t.ms > now), until: this.until, at: now }
    this.wire?.close()
    this.wire = undefined
    this.queue = []
    this.playing = []
    this.until = 0
    this.tick()
  }
  /** 被打断时念到了哪里。left 是客户端说的还剩多少没放 */
  heard(left?: number): string {
    if (!this.cut) return ''
    const at = left === undefined ? this.cut.at : this.cut.until - left
    return this.cut.talks.map((t) => upTo(t.text, (at - t.start) * this.speed(t))).join('')
  }
  end() {
    this.stop()
    this.spare?.close()
    clearInterval(this.timer)
  }

  private speed(t: Talk) {
    return t.full && t.ms ? t.size / t.ms : this.pace * t.rate
  }
  private pump() {
    const t = this.queue[0]
    if (!t || this.held) return this.tick()
    if (t.pcm) {
      this.sound(t, t.pcm)
      t.full = true
      return this.next(t)
    }
    if (t.done && !t.pieces.length) return this.next(t)
    if (!t.pieces.length) return
    if (!this.wire) return void this.connect(t, true)
    this.feed(t)
  }
  private feed(t: Talk) {
    const w = this.wire
    if (w?.ws.readyState !== WebSocket.OPEN) return
    for (; t.sent < t.pieces.length; t.sent++) {
      const text = t.pieces[t.sent]!.text
      w.text(text)
      w.wait()
    }
    if (!t.done || w.over) return
    w.finish()
    w.wait()
  }
  private async connect(t: Talk, again: boolean) {
    const voice = this.pick(t.pieces[0]?.text)
    const w = (this.wire = this.spare?.good(voice) ? this.spare : new Wire(voice))
    if (this.spare !== w) this.spare?.close()
    this.spare = undefined
    t.rate = hub.prefs.voiceSpeed
    t.shape = new Shape(t.rate / w.native, hub.prefs.voicePitch)
    const lost = (message = '') => {
      if (this.wire !== w) return
      this.wire = undefined
      w.close()
      // 一点声音都没出来，换一条线从头念；念了一半的就不重复了
      if (again && !t.ms && !w.bad) {
        t.sent = 0
        if (w.eleven) {
          this.plain = true
          this.o.error(L('选的声音这次念不出来，先用原来的。看看 ElevenLabs 的密钥和额度。', 'The voice you picked did not work this time, so the built-in one is used. Check your ElevenLabs key and credit.'))
        }
        return void this.connect(t, false)
      }
      t.full = true
      this.o.error(w.bad || message || L('念不出声音，先看屏幕上的字。', 'There is no sound right now. Read it on the screen.'))
      this.next(t)
      // 一个字都没念出来的时候，外面还以为它在说
      this.o.change()
    }
    w.stuck = () => lost()
    w.ws.on('message', (d, binary) => {
      if (this.wire !== w) return
      // 字送完了就等它说「好了」，不然下一段字来了再等
      t.done ? w.wait() : w.calm()
      const got = w.read(d as Buffer, binary)
      if (got.pcm) this.sound(t, t.shape!.feed(got.pcm))
      if (got.end === undefined) return
      if (got.end !== 'success') return lost(got.end === 'content_filter' ? L('这一段不能念，先看屏幕上的字。', 'This part cannot be spoken. Read it on the screen.') : '')
      this.sound(t, t.shape!.end())
      this.wire = undefined
      w.close()
      t.full = true
      if (t.ms > 1500) this.pace = this.pace * 0.5 + (t.size / t.ms / t.rate) * 0.5
      this.next(t)
    })
    w.ws.once('close', () => lost())
    if (!(await w.open)) return lost()
    if (this.wire === w) this.feed(t)
  }
  private sound(t: Talk, pcm: Buffer) {
    if (!pcm.length) return
    const now = Date.now()
    if (!t.ms) {
      t.start = Math.max(now, this.until)
      this.playing.push(t)
      if (!this.past.includes(t)) this.past.push(t)
    }
    const ms = (pcm.length / 2 / RATE_OUT) * 1000
    t.ms += ms
    this.until = Math.max(now, this.until) + ms
    this.o.audio(pcm)
    this.tick()
  }
  private next(t: Talk) {
    if (this.queue[0] === t) this.queue.shift()
    this.pump()
  }
  /** 字幕跟着声音走；说完了告诉外面 */
  private tick() {
    const now = Date.now()
    this.playing = this.playing.filter((t) => t.start + t.ms > now || !t.full)
    for (const t of this.playing) {
      for (const [i, p] of t.pieces.entries()) {
        if (p.shown || now - t.start < p.at / this.speed(t)) continue
        p.shown = true
        this.o.caption(p.text, i === 0)
      }
    }
    const on = this.speaking
    if (on !== this.last) {
      this.last = on
      this.o.change()
    }
    if (on || this.playing.length) this.timer ??= setInterval(() => this.tick(), 60).unref()
    else {
      clearInterval(this.timer)
      this.timer = undefined
    }
  }
}
