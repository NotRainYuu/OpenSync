import { EventEmitter } from 'node:events'
import type { WebSocket } from 'ws'
import { sleep } from '../util.ts'
import { Line, type Brain } from './line.ts'
import type { Speech } from './mouth.ts'
import { L } from '../lang.ts'

/** 回铃音听写出来的「嘟嘟嘟」不是有人在说话 */
const RINGING = /^((嘟|滴|哔|叮|铃|咚|beep|ring|tu+t?|du+|doo+)[\s，。,.!！~～-]*)+$/i
/** picked：响过铃，之后安静这么久，算接通了，只是对方没出声。silent：打过招呼以后，这么久没有人说话就不等了 */
export const wait = { picked: 8000, silent: 30_000 }

/** 把你电脑上那通电话的声音，接成 Twilio 那条线路的样子，后面怎么谈都一样 */
export class Bridge extends EventEmitter implements Brain {
  line: Line
  /** 对方接了 */
  began = false
  private speech?: Speech
  /** 真的听到过对方说话 */
  private met = false
  /** 从什么时候开始两边都没出声 */
  private hush = Date.now()
  private onLive: () => void
  private timer: NodeJS.Timeout
  constructor(ws: WebSocket, onLive: () => void) {
    super()
    this.onLive = onLive
    this.line = new Line(ws, this)
    this.timer = setInterval(() => {
      const { at, ms } = this.line.sound
      if (!this.began) {
        if (ms < 700 || Date.now() - at <= wait.picked) return
        this.start()
        return this.tell({ type: 'setup' })
      }
      if (this.met || this.line.mouth.speaking) this.hush = Date.now()
      else if (Date.now() - Math.max(at, this.hush) > wait.silent) {
        this.met = true
        this.tell({ type: 'silent' })
      }
    }, 500).unref()
  }
  private start() {
    if (this.began) return
    this.began = true
    this.hush = Date.now()
    this.onLive()
  }
  private tell(m: object) {
    this.emit('message', JSON.stringify(m))
  }

  heard(text: string) {
    if (!this.began && RINGING.test(text.trim())) return
    this.met = true
    this.start()
    // 上一句还没写成一句完整的话，对方又开口了：不念了，不然会和下一句连在一起
    this.speech?.drop()
    this.speech = undefined
    this.tell({ type: 'prompt', voicePrompt: text, last: true })
  }
  cut(said: string) {
    this.speech = undefined
    this.tell({ type: 'interrupt', utteranceUntilInterrupt: said })
  }
  change() {
    const l = this.line
    l?.show({ state: l.mouth.speaking ? 'speaking' : l.ears.hearing ? 'hearing' : 'listening' })
  }
  on(m: { t: string; [k: string]: unknown }): this
  on(e: string | symbol, f: (...a: any[]) => void): this
  on(m: any, f?: (...a: any[]) => void): this {
    if (f) return super.on(m, f)
    if (m.t === 'take') {
      if (m.on) this.line.cut(), this.speech?.drop(), (this.speech = undefined)
      this.tell({ type: 'take', on: !!m.on })
    }
    return this
  }
  gone() {
    clearInterval(this.timer)
    this.emit('close')
  }

  // ---------- 和 Twilio 那条线路一样的用法 ----------
  send(s: string) {
    const m = JSON.parse(s)
    if (m.type === 'text') {
      if (m.token) (this.speech ??= this.line.mouth.open()).add(m.token)
      if (m.last) {
        this.speech?.finish()
        this.speech = undefined
      }
    } else if (m.type === 'sendDigits') this.line.mouth.press(m.digits)
    else if (m.type === 'end') this.line.end(this.began ? L('说完了，点一下挂断。', 'All said. You can hang up.') : '')
  }
  /** 正在念的念完了 */
  async said(signal: AbortSignal) {
    for (const end = Date.now() + 40_000; this.line.mouth.speaking && Date.now() < end; ) await sleep(60, signal)
  }
  close() {
    this.line.end(this.began ? L('说完了，点一下挂断。', 'All said. You can hang up.') : '')
    this.gone()
    this.removeAllListeners()
  }
}
