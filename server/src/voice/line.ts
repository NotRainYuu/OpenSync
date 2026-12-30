import type { WebSocket } from 'ws'
import { Ears } from './ears.ts'
import { Mouth } from './mouth.ts'
import { echoes, nodding } from './words.ts'

/** 听完一句以后怎么办，由打电话的和跟你聊天的各自决定 */
export interface Brain {
  /** cut：刚才它念到哪里被打断的 */
  heard(text: string, cut?: string): void
  /** 刚被打断，对方还在说 */
  cut?(said: string): void
  /** 状态可能变了 */
  change?(): void
  frame?(jpeg: Buffer): void
  /** 客户端发来的其他消息 */
  on?(m: { t: string; [k: string]: unknown }): void
  /** 线路没了，等了一会儿也没重连 */
  gone(): void
}
export type State = { state: 'listening' | 'hearing' | 'thinking' | 'speaking'; label?: string }

const BACK = 10_000
/** 喇叭里的声音传回来要一点时间 */
const LAG = 1000
/** 像有人开口、又一直听不出话来，看这么多次就当作是周围的声音 */
const LOOKS = 4

/** 一条说话的线路：声音进来变成字，字变成声音出去。断了 10 秒内连回来接着说 */
export class Line {
  readonly ears: Ears
  readonly mouth: Mouth
  private ws?: WebSocket
  private brain: Brain
  private state = ''
  private ducked = false
  /** 正在确认是不是真的有人插话，看到第几次了 */
  private checking = 0
  /** 换了一句就加一，晚回来的结果不算 */
  private turn = 0
  private cutText?: string
  /** 已经接上过一次了 */
  private back = false
  private lost?: NodeJS.Timeout
  over = false
  /** 最近一次听到声音是什么时候，最长的一声有多久 */
  sound = { at: 0, ms: 0 }

  constructor(ws: WebSocket, brain: Brain) {
    this.brain = brain
    this.mouth = new Mouth({
      audio: (b) => this.ws?.readyState === 1 && this.ws.send(Buffer.concat([Buffer.from([0]), b])),
      caption: (text, fresh) => this.send({ t: 'me', text, ...(fresh ? { new: true } : {}) }),
      change: () => brain.change?.(),
      error: (message) => this.send({ t: 'error', message }),
    })
    this.ears = new Ears(
      {
        voice: (ms) => this.voice(ms),
        text: (text, during, from, to) => this.text(text, during, from, to),
        quiet: () => (this.duck(false), brain.change?.()),
        error: (message) => (this.duck(false), this.send({ t: 'error', message }), brain.change?.()),
      },
      () => this.mouth.speaking,
    )
    this.attach(ws)
  }

  /** 接上线路，或者断了以后重新接上 */
  attach(ws: WebSocket) {
    const old = this.ws
    if (old) this.mouth.hold()
    this.ws = ws
    clearTimeout(this.lost)
    old?.close()
    this.state = ''
    ws.on('message', (d, binary) => this.ws === ws && this.got(d as Buffer, binary))
    ws.on('error', () => {})
    ws.on('close', () => {
      if (this.ws !== ws || this.over) return
      this.ws = undefined
      this.mouth.hold()
      this.lost = setTimeout(() => this.gone(), BACK).unref()
    })
    // 断线前没播完的不要了，从那一段重新念
    if (this.back) this.send({ t: 'flush' })
    this.back = true
    this.mouth.resume()
    this.brain.change?.()
  }
  get connected() {
    return !!this.ws
  }
  send(v: object) {
    if (this.ws?.readyState === 1) this.ws.send(JSON.stringify(v))
  }
  show(s: State) {
    const k = JSON.stringify(s)
    if (k === this.state) return
    this.state = k
    this.send({ t: 'state', ...s })
  }
  /** 主动结束 */
  end(reason = '') {
    if (this.over) return
    this.send({ t: 'end', ...(reason ? { reason } : {}) })
    this.close()
  }
  private close() {
    this.over = true
    clearTimeout(this.lost)
    this.mouth.end()
    this.ears.drop()
    this.ws?.close()
    this.ws = undefined
  }
  private gone() {
    if (this.over) return
    this.close()
    this.brain.gone()
  }

  private got(d: Buffer, binary: boolean) {
    if (binary) {
      if (d[0] === 0) this.ears.feed(d.subarray(1))
      else if (d[0] === 1 && d[1] === 0xff && d[2] === 0xd8) this.brain.frame?.(Buffer.from(d.subarray(1)))
      return
    }
    let m: { t: string; [k: string]: unknown }
    try {
      m = JSON.parse(String(d))
    } catch {
      return
    }
    if (m.t === 'bye') return this.gone()
    if (m.t === 'left') {
      if (this.cutText !== undefined && typeof m.ms === 'number') this.cutText = this.mouth.heard(Math.max(0, m.ms))
      return
    }
    this.brain.on?.(m)
  }

  private duck(on: boolean) {
    if (!on) (this.checking = 0), this.turn++
    if (on === this.ducked) return
    this.ducked = on
    this.send({ t: 'duck', on })
  }
  /** 打断它：马上停声音 */
  cut() {
    if (!this.mouth.speaking) return
    this.mouth.stop()
    this.cutText = this.mouth.heard()
    this.ducked = false
    this.checking = 0
    this.turn++
    this.send({ t: 'flush' })
    this.brain.cut?.(this.cutText)
  }
  /** 刚才念到哪里被打断的。只告诉它一次 */
  takeCut() {
    const cut = this.cutText
    this.cutText = undefined
    return cut
  }

  private voice(ms: number) {
    this.sound = { at: Date.now(), ms: Math.max(ms, this.sound.ms) }
    this.mouth.warm()
    if (!this.mouth.speaking) return this.brain.change?.()
    // 先压低声音，确认是真的有人在说，再停下
    if (ms >= 240) this.duck(true)
    const n = ms < 500 ? 0 : 1 + Math.floor((ms - 500) / 700)
    if (n > this.checking) this.check(n)
  }
  private check(n: number) {
    this.checking = n
    const turn = this.turn
    this.ears.peek().then(
      (text) => {
        if (this.turn !== turn || !this.mouth.speaking) return
        const words = /[\p{L}\p{N}]/u.test(text)
        if (words && !echoes(text, this.mouth.recent(this.ears.since + LAG))) {
          if (!nodding(text)) this.cut()
        } else if (words || n >= LOOKS) {
          this.ears.drop()
          this.duck(false)
        }
      },
      () => {},
    )
  }
  private text(text: string, during: boolean, from: number, to: number) {
    // 它早就念完了，这个声音还在继续：多半是人在说，只是用了它说过的词
    const after = to - Math.max(this.mouth.ended, from) > (to - from) * 0.55
    // 已经为这一句停下来了，就一定是有人在说
    if (during && !after && this.cutText === undefined && echoes(text, this.mouth.recent(Date.now() - from + LAG))) return this.duck(false), this.brain.change?.()
    if (this.mouth.speaking) {
      if (nodding(text)) return this.duck(false)
      this.cut()
    }
    this.duck(false)
    this.send({ t: 'you', text })
    this.brain.heard(text, this.takeCut())
  }
}
