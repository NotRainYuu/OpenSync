import { ai } from '../ai/index.ts'
import { getMeta, setMeta } from '../db.ts'
import { hub } from '../hub.ts'
import { lang, type Lang } from '../lang.ts'
import { oneLine } from '../util.ts'
import { low } from './wording.ts'

/**
 * 有几句话是程序直接说的，不经过 AI：要马上出现，也不值得每次都花钱问。
 * 但它们和 AI 说的话在同一个对话里，用户定了称呼和语气，这几句也得照着说。
 * 办法是语气一变就请 AI 改写一遍存起来，以后直接用；还没改写好时，至少把称呼带上。
 */
const ZH = {
  connect: '先连上{服务}，我接着{事}。',
  expired: '{服务}登录过期了，重新连一下。',
  scope: '还差「{权限}」的权限。',
  tap: '点一下就能连。',
  failed: '「{事}」没有做成：{原因}',
  error: '{原因}',
  // 要动用户的电脑了，它自己又没先说一声
  pc: '我去你电脑上弄一下：{事}。',
  pc_look: '我去你电脑上看一下。',
  // 按了 Esc：常常是在别的窗口里按的，不说一声就不知道它停了
  esc: '你按了 Esc，我先停手了。要接着做就说一声「继续」。',
  pc_off: '电脑上的操控开关关着，点一下打开。',
  // 通话里念出来的
  talk_hello: '我在，你说。',
  talk_card: '你看一下屏幕，点了我就去做。',
  talk_tap: '这一步要你在屏幕上点一下，嘴上说的不算。',
  talk_drop: '好，不做了。',
  talk_wait: '稍等，我正在办。',
  talk_yours: '这里要你来一下，看一眼屏幕。',
  // 不直接说，放进系统提示当示范：光写「要甜」，它常常只在开头叫一声，后面还是平的
  sample_done: '房东催 1 月房租了，18,000 泰铢，5 日前要转。另外两封不急。要我回他一声吗？',
  sample_fail: '灯没关成，家里的网关连不上。等网好了我再试一次。',
  sample_chat: '辛苦了，今天早点睡。',
}
export type Line = keyof typeof ZH
/** 空的名字和中文的一样：填的时候按名字找 */
const EN: Record<Line, string> = {
  connect: 'Connect {服务} first and I’ll {事}.',
  expired: '{服务} got signed out. Connect it again.',
  scope: 'I still need the “{权限}” permission.',
  tap: 'One tap and it’s connected.',
  failed: '“{事}” didn’t work out: {原因}',
  error: '{原因}',
  pc: 'I’ll do this on your PC: {事}.',
  pc_look: 'I’ll take a look at your PC.',
  esc: 'You pressed Esc, so I’ve stopped. Say “continue” and I’ll pick it up again.',
  pc_off: 'PC control is switched off. Tap to turn it on.',
  talk_hello: 'I’m here, go ahead.',
  talk_card: 'Take a look at the screen. Tap it and I’ll do it.',
  talk_tap: 'This one needs a tap on the screen. Saying it isn’t enough.',
  talk_drop: 'Okay, I won’t do it.',
  talk_wait: 'One moment, I’m on it.',
  talk_yours: 'I need you for this part. Check the screen.',
  sample_done: 'Your landlord is asking for January’s rent: 18,000 baht, due before the 5th. The other two emails can wait. Want me to reply?',
  sample_fail: 'The light is still on. The hub at home isn’t answering, so I’ll try again once it’s back.',
  sample_chat: 'Long day. Get some sleep tonight.',
}
const plain = (l: Lang = lang()) => (l === 'en' ? EN : ZH)
type Saved = { key: string; lines: Partial<Record<Line, string[]>>; /** 改写的时候有哪几句。后来加了新的，就要再改一遍 */ of?: string }
const ALL = Object.keys(ZH).join()

/** 两种语言各存各的，换过去再换回来不用重新改写 */
const place = () => (lang() === 'en' ? 'manner:en' : 'manner')
const keyOf = () => JSON.stringify([hub.persona.callMe, hub.persona.tone, ...(lang() === 'en' ? ['en'] : [])])
const saved = () => {
  const s = getMeta<Saved | null>(place(), null)
  return s?.key === keyOf() ? s.lines : undefined
}
const HOLE = /\{([^{}]*)\}/g
const digits = (s: string) => (s.match(/\d+/g) ?? []).join()
const holes = (s: string) => (s.match(HOLE) ?? []).sort().join()

/** 英文前面加了称呼，后面那句的开头就要小写。I、PC 和引号、服务的名字不变 */
const after = (s: string) => (/^(I\b|[A-Z]{2}|[^A-Z])/.test(s) ? s : s[0]!.toLowerCase() + s.slice(1))
/** 出错的原因是一整句话。只认常见的开头，不然会把 DeepSeek、Claude 这些名字也改成小写 */
const START = /^(An?|The|This|That|There|These|It|Its|You|Your|No|Not|Nothing|Something|Some|Can|Can[’']t|Could|Couldn[’']t|Didn[’']t|Check|Try|Wait|Too|Still|Make|Add|Fill|Open|Sign|Set|Turn|Pick|Choose|Connect|Took|Lost)(?=[\s,])/

let turn = 0
/** 按用户定的语气说一句固定的话 */
export function line(k: Line, v: Record<string, string> = {}, l: Lang = lang()): string {
  const own = l === lang() ? saved()?.[k] : undefined
  const { callMe } = hub.persona
  const base = plain(l)[k]
  if (l === 'en' && v.原因 && callMe && !own?.length && base.startsWith('{原因}')) v = { ...v, 原因: v.原因.replace(START, (w) => w.toLowerCase()) }
  if (l === 'en' && v.事 && (k === 'connect' || k === 'pc')) v = { ...v, 事: low(v.事) }
  // 「This PC」「Other email」不是牌子的名字，放在句子中间要小写
  if (l === 'en' && v.服务 && k === 'connect') v = { ...v, 服务: v.服务.replace(/^(This|Other|My|More|Internet)(?= )/, (w) => w.toLowerCase()) }
  const s = own?.length ? own[turn++ % own.length]! : callMe ? (l === 'en' ? `${callMe}, ${after(base)}` : `${callMe}，${base}`) : base
  // 中文挨着英文名字时空一格
  return s.replace(HOLE, (_, name: string, at: number) => {
    const x = v[name] ?? ''
    const [a, b] = [s[at - 1] ?? '', s[at + name.length + 2] ?? '']
    const han = /[\u4e00-\u9fff]/
    return (han.test(a) && /^[A-Za-z0-9]/.test(x) ? ' ' : '') + x + (han.test(b) && /[A-Za-z0-9]$/.test(x) ? ' ' : '')
  })
}

/** 改写出来的能不能用：该填的空一个不少，称呼在，没有多出别的东西。原因自己带句号，后面再跟字就成了「连不上。呀」 */
function fits(k: Line, s: unknown): s is string {
  const en = lang() === 'en'
  const base = plain()[k]
  return typeof s === 'string' && !!s.trim() && s.length <= base.length + (en ? 90 : 40) && holes(s) === holes(base) && digits(s) === digits(base) && !/[\n<>*`#]|https?:|\{原因\}./i.test(s) && s.includes(hub.persona.callMe)
    // 英文的那份里不能冒出中文来。称呼本身是中文的不算
    && !(en && /\p{sc=Han}/u.test(s.replace(HOLE, '').replaceAll(hub.persona.callMe || '\0', '')))
}

let working = false
let failed = { key: '', at: 0 }
/** 请 AI 把这几句改成用户要的语气。返回改好了几句 */
export async function rewrite(): Promise<number> {
  const key = keyOf()
  const { callMe, tone } = hub.persona
  const en = lang() === 'en'
  const out = await ai.ask(
    `你在替一个私人助理改写几句固定的话，让它们听起来就是它平时说的。
用户给它定的说话方式：${tone || '不变'}
${callMe ? `它叫用户「${callMe}」，每一句里都要叫到。\n` : ''}
- 每句写 3 种不一样的说法，意思和原来一样，不添加新的内容，不多许诺。
- 大括号和里面的字原样保留，每个正好出现一次。它们之后会换成具体的名字和原因。{原因} 是完整的一句话，要放在最后，后面什么都不加。
- 整句话都要听得出这种说话方式，不是只加一个称呼。数字不变。
- 每句都短，像发消息，不超过 ${en ? '20 个英文单词；sample_ 开头的可以到 45 个单词' : '30 个字；sample_ 开头的可以到 70 个字'}，语气要最足。不用表情符号、星号和换行。talk_ 开头的会念出来，要顺口。
${en ? '- **用英文写**，像平常说话的英文，不要夹中文：只有大括号里的字照抄。说话方式写的是中文也一样，按它的意思用英文说出来。\n' : ''}只回一个 JSON 对象，键不变，值是 3 句话的数组。`,
    JSON.stringify(plain(), null, 1),
    AbortSignal.timeout(60_000),
  )
  // 等的时候用户又改了
  if (key !== keyOf()) return 0
  let v: Record<string, unknown> = {}
  try {
    v = JSON.parse(out.slice(out.indexOf('{'), out.lastIndexOf('}') + 1)) as Record<string, unknown>
  } catch {}
  const lines: Saved['lines'] = {}
  const neat = (s: string) => (en ? s.trim().replace(/(\{原因\})[.!~]+$/, '$1') : s.trim().replaceAll('~', '～').replace(/(\{原因\})[。～]+$/, '$1'))
  for (const k of Object.keys(ZH) as Line[]) {
    const ok = [v[k]].flat().map((s) => (typeof s === 'string' ? neat(s) : s)).filter((s) => fits(k, s)).slice(0, 3)
    if (ok.length) lines[k] = ok
  }
  const n = Object.keys(lines).length
  // 这次没改好的，以前改好过的接着用
  if (n) setMeta(place(), { key, lines: { ...saved(), ...lines }, of: ALL } satisfies Saved)
  return n
}

/** 用户要的语气说到什么程度，给 AI 看的几句示范 */
export const samples = (): string[] => {
  const own = saved()
  return (['sample_done', 'sample_fail', 'sample_chat'] as const).flatMap((k) => own?.[k]?.[0] ?? [])
}

/** 语气变了就在后台改写一遍，不耽误正在说的话。没改成过一小时再试 */
export function keepManner() {
  if (working || hub.demo || !hub.persona.tone || (saved() && getMeta<Saved | null>(place(), null)?.of === ALL) || !(Number(process.env.LEARN_AFTER ?? 1) > 0)) return
  const key = keyOf()
  if (failed.key === key && Date.now() - failed.at < 3_600_000) return
  working = true
  rewrite()
    .catch((e) => (console.error('[语气]', (e as Error).message), 0))
    .then((n) => {
      if (!n) failed = { key, at: Date.now() }
      working = false
    })
}

/**
 * 跟在每条消息后面的小提醒。聊久了，前面几十条平淡的回答会把它带偏，光靠最上面的要求拉不回来。
 * 每条都带一样的，前面的内容不变，缓存照样命中。
 */
export function mannerNote(): string {
  const { callMe, tone } = hub.persona
  if (!callMe && !tone) return ''
  return `\n\n<口气>${[callMe && `叫我「${callMe}」`, tone && oneLine(tone, 80)].filter(Boolean).join('；')}</口气>`
}
