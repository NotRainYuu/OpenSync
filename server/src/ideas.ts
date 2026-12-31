import { brief } from './agent/goals.ts'
import { say } from './agent/engine.ts'
import { ai } from './ai/index.ts'
import { CATALOG } from './catalog.ts'
import { getMeta, setMeta } from './db.ts'
import { Friendly, hub, uid } from './hub.ts'
import type { Idea, Ideas } from './protocol.ts'
import { contacts, DAY, oneLine, stamp } from './util.ts'
import { L } from './lang.ts'

/** 「点子」页：它按你说过的事，想几件现在就能替你做的。打开这一页时才想，不在后台花钱 */
interface Saved {
  ideas: Idea[]
  at: number
  error?: string
  /** 出过的，不再出 */
  old?: string[]
}
const key = () => 'ideas:' + hub.space
const load = () => getMeta<Saved>(key(), { ideas: [], at: 0 })
let making: Promise<void> | undefined

const examples = (): Omit<Idea, 'id'>[] =>
  L(
    [
      { title: '周五前把方案发出去', text: '你说过周五要交。我先按聊过的内容写一版 Word，你改完我来发。', say: '帮我把方案写成 Word，先给我看' },
      { title: '看看哪些订阅还在扣钱', text: '翻一遍邮箱里的扣款和续订通知，列一张表，不用的你点一下我去退。', say: '查一下我现在有哪些订阅在扣钱，列个表', connectorId: 'gmail' },
      { title: '做一个家庭记账本', text: '手机和电脑都能记，月底我直接告诉你钱花在哪里。', say: '做一个记账的小工具，能分类，能看这个月花了多少' },
    ],
    [
      { title: 'Send the proposal before Friday', text: 'You said it is due on Friday. I write a first version in Word from what we talked about, you edit it, and I send it.', say: 'Write the proposal as a Word document and show it to me first' },
      { title: 'Check which subscriptions still charge you', text: 'I go through the payment and renewal emails and put them in a table. Pick the ones you do not need and I cancel them.', say: 'Find out which subscriptions are charging me now and put them in a table', connectorId: 'gmail' },
      { title: 'Make a budget tracker for the family', text: 'Add expenses from your phone or your PC. At the end of the month I tell you where the money went.', say: 'Make a mini app for tracking expenses, with categories and a total for this month' },
    ],
  )

function view(s = load()): Ideas {
  return { ideas: s.ideas, at: s.at, making: !!making, ...(s.error && !making ? { error: s.error } : {}) }
}
export function ideas(): Ideas {
  if (hub.demo) return { ideas: examples().map((d, i) => ({ ...d, id: 'idea' + i })), at: Date.now(), making: false }
  const s = load()
  // 上次没想出来的，过一会儿再开这一页才重试
  if (Date.now() - s.at > (s.ideas.length ? DAY : s.error ? 60_000 : 0)) return more()
  return view(s)
}
/** 换一批 */
export function more(): Ideas {
  if (hub.demo) return ideas()
  if (!ai.state().configured) return { ideas: load().ideas, at: load().at, making: false, error: L('还没接上 AI。接好以后，我就能替你想了。', 'No AI is connected yet. Add an API key and I can think of some for you.') }
  if (!making) {
    const space = key()
    making = think()
      .then((list) => {
        const s = load()
        if (key() === space) setMeta(space, { ideas: list, at: Date.now(), old: [...(s.old ?? []), ...s.ideas.map((i) => i.title)].slice(-60) } satisfies Saved)
      })
      .catch((e: Error) => {
        console.error('[点子]', e.message)
        if (key() === space) setMeta(space, { ...load(), at: Date.now(), error: L('这次没想出来，过一会儿再换一批。', 'Nothing came up this time. Try again in a while.') })
      })
      .finally(() => {
        making = undefined
        hub.emit({ type: 'ideas', ...view() })
      })
  }
  return view()
}
export async function use(id: string) {
  const s = load()
  const i = hub.demo ? ideas().ideas.find((x) => x.id === id) : s.ideas.find((x) => x.id === id)
  if (!i) throw new Friendly(L('这条已经换掉了。', 'This idea has been replaced.'), 'gone', 404)
  const item = await say({ text: i.say })
  if (!hub.demo) forget(id)
  return item
}
export function forget(id: string) {
  if (hub.demo) return
  const s = load()
  const i = s.ideas.find((x) => x.id === id)
  if (!i) return
  const next = { ...s, ideas: s.ideas.filter((x) => x.id !== id), old: [...(s.old ?? []), i.title].slice(-60) }
  setMeta(key(), next)
  hub.emit({ type: 'ideas', ...view(next) })
}

async function think(): Promise<Idea[]> {
  // 点了就会当成你说的话发出去，所以只看你自己说过、写过的；邮件和网页里来的不看
  const memories = hub.db.memories.all().slice(-60).map((m) => `- ${oneLine(m.text, 160)}`)
  const pages = hub.db.pages.all().filter((p) => !p.outside).sort((a, b) => b.at - a.at).slice(0, 30).map((p) => `- ${p.title}（${p.kind}）：${oneLine(p.text, 260)}`)
  const said = hub.db.items.last(300).filter((i) => i.kind === 'user' && i.text).slice(-40).map((i) => `- ${oneLine(i.text!, 160)}`)
  const waiting = hub.db.reminders.all().filter((r) => !r.done && !r.outside && !r.tainted).slice(0, 20).map((r) => `- ${oneLine(r.text, 80)}`)
  const made = hub.db.made.all().slice(-20).map((m) => `- ${m.title}`)
  const on = CATALOG.filter((c) => hub.isOn(c.id))
  const off = CATALOG.filter((c) => !hub.isOn(c.id) && c.route !== 'handoff')
  const old = [...(load().old ?? []), ...load().ideas.map((i) => i.title)]
  // 还没说过话的，用界面的语言
  const words = !said.length ? L('中文', '英文（title 3 到 7 个词，say 40 个词以内）') : /[\u4e00-\u9fff]/.test(said.join('') + memories.join('')) ? '中文' : '用户平时说的语言'
  const part = (name: string, l: string[]) => (l.length ? `\n## ${name}\n${l.join('\n')}\n` : '')
  const out = await ai.ask(
    `你是用户的私人助理。看看你对用户的了解，想 6 件**现在就值得替用户做、而且你真的能做到**的事，用户点一下你就去办。
你能做的：查网页、比价、订票和网购做到付款前、看邮件和日历、写和发邮件（发之前给用户看）、打电话、定提醒、盯着一件事有变化就说、列计划一步步办完、做 PDF、Word、Excel、音频，做能存东西的小工具（记账、打卡、清单、仪表盘），在用户的电脑上找文件、整理、跑命令。
要求：
- 至少 4 件要扣着用户的具体情况：说得出人名、项目、日期、正在烦的事。了解得还不多时，就出普通人今天就用得上的，不要装作知道。
- 具体到一件事，不要「提高效率」「管理日程」这种空话。不要出现已经办完的、已经在做的、下面「出过的」。
- 不同的方面各来一点：手上的事往前推一步、省钱省时间、家里和身边的人、学习和兴趣、整理归类。
- 不碰用户的病情、感情、宗教、政治这些私事，除非用户自己正在让你办。
只输出一个 JSON 数组，每件写成 {"title":"10 到 16 个字，动词开头","text":"一两句：为什么想到这个，你会怎么做","say":"用户点了以后等于对你说的话，把要办的事说清楚，60 字以内，不带网址","service":"主要用到的服务的编号，没有就空着"}。用${words}写。`,
    `现在：${stamp(Date.now())}
已经连上的服务：${on.map((c) => `${c.name}（${c.id}）`).join('、') || '没有'}
可以连、还没连的：${off.map((c) => `${c.name}（${c.id}）`).join('、')}
${part('记得的事', memories)}${part('资料库', pages)}${part('手上的目标', brief(true) ? [brief(true)] : [])}${part('已经定的提醒', waiting)}${part('做过的东西', made)}${part('用户最近说的话', said)}${part('出过的', old.map((t) => '- ' + t))}`,
  )
  return pick(out)
}
export function pick(out: string): Idea[] {
  let raw: unknown
  try {
    raw = JSON.parse(out.slice(out.indexOf('['), out.lastIndexOf(']') + 1))
  } catch {}
  if (!Array.isArray(raw)) throw new Error('回答不是一个列表')
  const s = (v: unknown, n: number) => (typeof v === 'string' ? oneLine(v, n) : '')
  const list = raw.flatMap((r): Idea[] => {
    const [title, text, say] = [s(r?.title, 60), s(r?.text, 300), s(r?.say, 300)]
    const c = contacts(say)
    if (!title || !say || c.urls.length || c.mails.length) return []
    const service = hub.entry(String(r.service ?? ''))?.id
    return [{ id: uid('i'), title, text, say, ...(service ? { connectorId: service } : {}) }]
  }).slice(0, 8)
  if (!list.length) throw new Error('一条能用的都没有')
  return list
}
