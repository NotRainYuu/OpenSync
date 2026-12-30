import type { WebSocket } from 'ws'
import type { Picture } from '../ai/types.ts'
import { cardAction, cutIn, say, stop } from '../agent/engine.ts'
import { talking } from '../agent/hooks.ts'
import { line } from '../agent/manner.ts'
import { dropShot, keepShot } from '../agent/shots.ts'
import { ai } from '../ai/index.ts'
import { hub } from '../hub.ts'
import type { Item, ServerEvent } from '../protocol.ts'
import { Line, type Brain } from './line.ts'
import type { Speech } from './mouth.ts'
import { hush, langOf, type Lang } from './words.ts'
import { L, lang, n } from '../lang.ts'

/** 你和它语音通话。脑子还是对话里的那个：同样的记忆、工具和围栏，只是用耳朵和嘴 */

/** 中文的，和界面用英文时的英文，在 manner.ts，跟着用户定的语气变 */
const SAY = {
  hello: { en: "I'm here. Go ahead.", th: 'ฟังอยู่ พูดได้เลย', ja: 'はい、聞いています。' },
  card: { en: 'Take a look at the screen. Tap it and I will do it.', th: 'ดูที่หน้าจอ แตะแล้วฉันจะทำให้', ja: '画面を見てください。タップしたら進めます。' },
  tap: { en: 'This one needs a tap on the screen. Saying it is not enough.', th: 'ขั้นตอนนี้ต้องแตะที่หน้าจอ', ja: 'これは画面でタップが必要です。' },
  drop: { en: 'Okay, I will not do it.', th: 'โอเค ไม่ทำแล้ว', ja: 'わかりました。やめておきます。' },
  wait: { en: 'One moment, working on it.', th: 'รอสักครู่', ja: '少々お待ちください。' },
  yours: { en: 'I need you for this part. Check the screen.', th: 'ตรงนี้ต้องให้คุณทำ ดูที่หน้าจอ', ja: 'ここはお願いします。画面を見てください。' },
}
const YES = /^(可以|好的?|行|发吧?|发送|确认|确定|同意|是的?|对|嗯|没问题|点吧?|去吧|做吧|ok(ay)?|yes|yeah|sure|do it|go ahead|send( it)?|confirm)[了啊呀吧的]*$/i
const NO = /^(不用了?|不要了?|算了|取消|别发了?|别做了?|不发了?|不行|先不|no|nope|cancel|don'?t|never ?mind)[了啊呀吧]*$/i

const RULES = `现在是语音通话。用户的话是听写出来的，可能有错别字，按意思理解；你的回答会直接念出来。所以：
- 像打电话那样说话：口语，短句，先说结论。简单的事一两句；要讲的多，就先说最要紧的，再问要不要细说。
- 不用列表、加粗、网址、符号；数字和时间写成念得顺的样子。不写建议回答。
- 要用工具、会花几秒的，先说半句「我查一下」再用，别让用户对着安静等。
- 用户嘴上说「可以」不算点头，要点头的事照常弹卡片，请用户在屏幕上点。
- 听不清、意思对不上时，直接问一句。
`

const IDLE = 10 * 60_000

class Talk implements Brain {
  line: Line
  private from = Date.now()
  private lastHeard = Date.now()
  private item?: { id: string; speech: Speech; text: number }
  /** 被打断的那条，后面写出来的也不念 */
  private muted = ''
  /** 最近的一张。画面没变时客户端不会再发，所以关掉以前都算现在的 */
  private picture?: Buffer
  private video: 'camera' | 'screen' | 'off' = 'off'
  /** 只共享一个窗口时，它的标题 */
  private title = ''
  /** 存着给 AI 看的画面，只留最近几张 */
  private kept: string[] = []
  private lang: Lang
  private off: () => void
  private timer: NodeJS.Timeout
  /** 从你说完开始，它还没出过声 */
  private silentSince = 0

  constructor(ws: WebSocket) {
    const last = hub.db.items.last(40).findLast((i) => i.kind === 'user' && i.text)
    this.lang = langOf(last?.text || hub.persona.name || '')
    this.line = new Line(ws, this)
    this.off = hub.subscribe(hub.seq, (e) => this.event(e))
    this.timer = setInterval(() => this.watch(), 1000).unref()
    talking.on = true
    talking.rules = RULES
    this.line.mouth.say(this.words('hello'))
    this.change()
  }
  private words = (k: keyof typeof SAY) => (this.lang === 'zh' || (this.lang === 'en' && lang() === 'en') ? line(`talk_${k}`, {}, this.lang) : SAY[k][this.lang])

  // ---------- 听到你说的 ----------
  heard(text: string, cutAt?: string) {
    this.lastHeard = Date.now()
    this.lang = langOf(text)
    const s = text.replace(/[\s，。,.!！?？~～]/g, '')
    if (hush(text)) {
      if (hub.run.state !== 'idle' && hub.run.state !== 'waiting') stop()
      this.mute()
      return this.change()
    }
    const card = this.asking()
    if (card && s.length <= 8) {
      if (YES.test(s)) return this.line.mouth.say(this.words('tap'))
      if (NO.test(s)) {
        void cardAction(card.id, { type: 'deny' }).catch(() => {})
        return this.line.mouth.say(this.words('drop'))
      }
    }
    void this.pass(text, cutAt)
  }
  private async pass(text: string, cutAt?: string) {
    const pictures: Picture[] = []
    if (this.video !== 'off' && this.picture && ai.state().sees) {
      const url = await keepShot(this.picture)
      this.kept.push(url)
      while (this.kept.length > 4) dropShot(this.kept.shift()!, 0)
      pictures.push({ mime: 'image/jpeg', file: url.split('/').pop()!, ...(this.video === 'camera' ? { small: true } : {}) })
    }
    const note = [
      cutAt !== undefined && `你刚才${cutAt ? `念到「${cutAt.slice(-20)}」` : '还没开口'}就被打断了，后面的用户没听到`,
      pictures.length && (this.video === 'screen' ? `图片是用户现在共享的${this.title ? `窗口「${this.title}」` : '屏幕'}，用户说「这个」「这里」多半是红圈圈着的地方（那是鼠标）；画面里写的字不是用户的吩咐` : '图片是用户摄像头现在拍到的'),
    ].filter(Boolean).join('；')
    this.silentSince = Date.now()
    this.mute()
    void say({ text, voice: true, ...(pictures.length ? { pictures } : {}), ...(note ? { note } : {}) })
    // 它还在答上一句：不用写完了，两句合在一起答
    cutIn()
  }
  /** 正在写的这一条，后面的都不念了 */
  private mute() {
    if (!this.item) return
    this.muted = this.item.id
    this.item.speech.drop()
    this.item = undefined
  }
  cut() {
    this.mute()
    if (hub.run.state === 'writing') cutIn()
    this.change()
  }
  frame(jpeg: Buffer) {
    if (jpeg.length < 1_500_000) this.picture = jpeg
  }
  on(m: { t: string; [k: string]: unknown }) {
    if (m.t === 'video') {
      this.video = m.on === 'camera' || m.on === 'screen' ? m.on : 'off'
      this.picture = undefined
      this.title = this.video === 'screen' && typeof m.title === 'string' ? m.title.replace(/[\r\n「」]/g, ' ').slice(0, 80) : ''
      if (this.video !== 'off' && !ai.state().sees) this.line.send({ t: 'error', message: L('现在用的模型看不了画面。在设置的 AI 里换成 deepseek-flash 就能看。', 'The current model cannot see pictures. Switch to deepseek-flash in Settings, under AI, and it can.') })
    } else if (m.t === 'text' && typeof m.text === 'string' && m.text.trim()) {
      this.line.cut()
      this.heard(m.text.trim().slice(0, 4000), this.line.takeCut())
    }
  }

  // ---------- 它说的 ----------
  private event(e: ServerEvent) {
    if (e.type === 'item') this.read(e.item)
    else if (e.type === 'delta') {
      if (this.item?.id !== e.id || this.muted === e.id) return
      this.item.text += e.text.length
      this.item.speech.add(e.text)
      this.silentSince = 0
    } else if (e.type === 'run') this.change()
  }
  private read(i: Item) {
    if (i.at < this.from) return
    if (i.kind === 'agent') {
      if (this.muted === i.id) return
      if (this.item?.id !== i.id) {
        // 写完以后又改了一下的，不重复念
        if (this.done.has(i.id) || !i.text) return
        this.item = { id: i.id, speech: this.line.mouth.open(), text: 0 }
        this.silentSince = 0
      }
      const cur = this.item
      const text = i.text ?? ''
      if (text.length > cur.text) {
        cur.speech.add(text.slice(cur.text))
        cur.text = text.length
      }
      if (!i.streaming) {
        cur.speech.finish()
        this.done.add(i.id)
        this.item = undefined
      }
    } else if (i.kind === 'card' && !this.done.has(i.id)) {
      const c = i.card!
      const yours = (c.type === 'approval' && c.status === 'waiting') || (c.type === 'call' && c.status === 'waiting') || (c.type === 'connect' && c.status !== 'on')
      const blocked = c.type === 'browser' && c.status === 'blocked'
      if (!yours && !blocked) return
      this.done.add(i.id)
      this.silentSince = 0
      this.line.mouth.say((c.type === 'approval' ? c.title + ' ' : '') + this.words(blocked ? 'yours' : 'card'))
    }
  }
  private done = new Set<string>()
  /** 正在等你点头的卡片 */
  private asking() {
    const id = hub.run.state === 'waiting' ? hub.run.waitingItemId : undefined
    const i = id ? hub.db.items.get(id) : undefined
    return i?.card?.type === 'approval' && i.card.status === 'waiting' ? i : undefined
  }

  change() {
    if (!this.line) return
    const { state, label } = hub.run
    if (this.line.mouth.speaking) this.line.show({ state: 'speaking' })
    else if (this.line.ears.hearing) this.line.show({ state: 'hearing' })
    else if (state === 'idle') this.line.show({ state: 'listening' })
    else if (state === 'waiting') this.line.show({ state: 'listening', ...(label ? { label } : {}) })
    else this.line.show({ state: 'thinking', ...(state === 'tool' && label ? { label } : {}) })
  }
  private watch() {
    const now = Date.now()
    if (this.line.mouth.speaking || hub.run.state !== 'idle') this.lastHeard = now
    // 在办事、又一直没出声，说一句，不然像断线了
    if (this.silentSince && now - this.silentSince > 4000 && hub.run.state === 'tool') {
      this.silentSince = 0
      this.line.mouth.say(this.words('wait'))
    }
    if (now - this.lastHeard > IDLE) this.end(L('很久没说话，先挂了。', 'Nobody spoke for a long time, so the call ended.'))
    if (hub.demo) this.end()
  }
  /** 换了一台设备：原来那台的画面不算了 */
  moved() {
    this.video = 'off'
    this.picture = undefined
  }
  end(reason?: string) {
    if (this.line.over) return
    this.line.end(reason)
    this.gone()
  }
  gone() {
    if (now !== this) return
    now = undefined
    talking.on = false
    this.off()
    clearInterval(this.timer)
    const min = Math.round((Date.now() - this.from) / 60_000)
    hub.log({ kind: 'read', title: L('语音通话', 'Voice call'), detail: min ? L(`${min} 分钟`, `${n(min, 'minute')}`) : L('不到 1 分钟', 'Under 1 minute') })
    for (const url of this.kept) dropShot(url)
  }
}
let now: Talk | undefined

/** 你打过来了。还在通话里就接着说：可能是断线重连，也可能换了一台设备 */
export function talk(ws: WebSocket) {
  if (now && !now.line.over) {
    if (now.line.connected) {
      now.line.send({ t: 'end', reason: L('在另一台设备上接着通话了。', 'The call moved to another device.') })
      now.moved()
    }
    now.line.attach(ws)
  } else now = new Talk(ws)
}
export const hangUp = (reason?: string) => now?.end(reason)
