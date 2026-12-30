import { getMeta } from '../db.ts'
import { hub } from '../hub.ts'
import { L } from '../lang.ts'
import type { Card, Found, Item } from '../protocol.ts'
import { clip, DAY, isoDay, oneLine, parseTime, whenText } from '../util.ts'
import { listed } from './wording.ts'

/** 翻以前的对话。全在本机找，不问 AI。卡片写成的这句，你自己搜的时候也看得到 */
export function cardText(c: Card): string {
  switch (c.type) {
    case 'approval':
      return `${c.status === 'done' ? c.done : c.title}${COLON()}${c.rows.map((r) => `${r.label} ${r.value}`).join(L('，', ', '))} ${c.body ?? ''}`
    case 'choices':
      return `${c.title}${COLON()}${listed(c.options.map((o) => (o.id === c.picked ? L(`【选了】${o.title}`, `[picked] ${o.title}`) : o.title)))}`
    case 'basket':
      return `${c.title}${COLON()}${listed(c.items.filter((i) => i.qty).map((i) => `${i.name}×${i.qty}`))}`
    case 'call':
      return L(`打给${c.name}：${c.purpose}。${c.result ?? ''}`, `Call to ${c.name}: ${c.purpose}. ${c.result ?? ''}`)
    case 'agenda':
      return `${c.title}${COLON()}${listed(c.items.map((i) => i.title))}`
    case 'handoff':
      return c.title
    case 'links':
      return `${c.title ?? L('推荐', 'Suggestions')}${COLON()}${listed(c.items.map((i) => i.title))}`
    case 'made':
      return L(`做好了 ${c.made.file.name}。${c.made.note ?? ''}`, `Made ${c.made.file.name}. ${c.made.note ?? ''}`)
    case 'browser':
      return L(`用浏览器${c.title}（${c.site}）`, `In the browser: ${c.title} (${c.site})`)
    default:
      return ''
  }
}
const COLON = () => L('：', ': ')
const textOf = (i: Item) => i.text ?? (i.card ? cardText(i.card) : '')

/** 常见的虚词，找的时候不算，也从这里断开 */
const STOP = new Set('的了是我你他她它们吗呢吧啊呀在有和就都也不要会能这那个说帮给把被让很再还什么怎哪谁几着')
const COMMON = new Set('the an to of in on is are it you my me for and or do did what when how can that this these those there here with from by at as be been was were will would could should have has had not no yes so if but just also about we our us they them he she his her its your please want need tell ok okay'.split(' '))
/** 中文没有空格，按两个字一组拆 */
export function terms(s: string): string[] {
  const out = new Set<string>()
  for (const w of s.toLowerCase().match(/[\p{sc=Han}]+|[\p{L}\p{N}]+/gu) ?? []) {
    if (!/\p{sc=Han}/u.test(w)) {
      if (w.length > 1 && !COMMON.has(w)) out.add(w)
      continue
    }
    if (w.length === 1 && !STOP.has(w)) out.add(w)
    let from = 0
    for (let i = 1; i <= w.length; i++) {
      if (i < w.length && !STOP.has(w[i]!) && !STOP.has(w[i - 1]!)) continue
      for (let k = from; k < i - 1; k++) out.add(w.slice(k, k + 2))
      from = i
    }
  }
  return [...out]
}

interface Hit {
  at: number
  i: number
  score: number
  /** 对上了几成 */
  part: number
  /** 对上的词里，有几个是少见的 */
  rare: number
}
/** 越少见的词越算数；近的稍微靠前 */
function rank(list: Item[], query: string): Hit[] {
  const want = terms(query)
  if (!want.length) return []
  const texts = list.map((i) => textOf(i).toLowerCase())
  const count = want.map((w) => texts.filter((t) => t.includes(w)).length)
  const weight = count.map((n) => (n ? Math.log(1 + texts.length / n) : 0))
  const few = Math.max(3, texts.length * 0.03)
  const all = want.length
  return texts
    .flatMap((t, i): Hit[] => {
      let score = 0
      let got = 0
      let rare = 0
      want.forEach((w, k) => t.includes(w) && ((score += weight[k]!), got++, count[k]! <= few && rare++))
      return got ? [{ i, at: list[i]!.at, score: score / Math.sqrt(1 + t.length / 400), part: got / all, rare }] : []
    })
    .sort((a, b) => b.score - a.score || b.at - a.at)
}
const line = (i: Item, max = 300) => `${whenText(i.at)} ${i.kind === 'user' ? '用户' : '你'}：${oneLine(textOf(i), max)}`

export function search(query: string, o: { day?: string; days?: number } = {}): string {
  let list = hub.db.items.all().filter((i) => textOf(i))
  if (o.day) {
    const at = parseTime(o.day)
    if (at === undefined) return '日期看不懂，写成 2026-12-26 这样。'
    list = list.filter((i) => isoDay(i.at) === isoDay(at))
    if (!query.trim()) return list.length ? list.slice(-60).map((i) => line(i, 160)).join('\n') : '那天没有聊过。'
  }
  if (o.days) list = list.filter((i) => i.at > Date.now() - o.days! * DAY)
  const hits = rank(list, query).slice(0, 8)
  if (!hits.length) return '以前的对话里没有找到。'
  // 一问一答一起给，不然看不出说的是什么
  const keep = new Set<number>()
  for (const h of hits) {
    keep.add(h.i)
    const near = list[h.i]!.kind === 'user' ? h.i + 1 : h.i - 1
    if (list[near] && Math.abs(list[near].at - h.at) < DAY / 4) keep.add(near)
  }
  return [...keep].sort((a, b) => a - b).map((i) => line(list[i]!)).join('\n')
}

/** 你说的话和以前聊过的某件事很像，而那段已经不在现在的对话里了：找出来。没有就是空的 */
export function recall(text: string, id: string): string {
  // 没有整理过，全部都还在对话里
  if (text.length < 4 || text.length > 400 || !getMeta('summary:' + hub.space, '')) return ''
  const from = getMeta<number>('cut:' + hub.space, 0)
  const list = hub.db.items.all().filter((i) => i.id !== id && i.at <= from && i.kind !== 'card' && textOf(i))
  const hits = rank(list, text).filter((h) => h.part >= 0.4 && h.rare >= 2).slice(0, 3)
  return hits.sort((a, b) => a.at - b.at).map((h) => line(list[h.i]!, 140)).join('\n')
}

/** 你自己在界面上搜以前的对话。几个词都要有，新的在前 */
export function find(query: string, limit = 60): Found[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean).slice(0, 8)
  if (!words.length) return []
  const out: Found[] = []
  for (const i of hub.db.items.all().reverse()) {
    const c = i.card
    // 网站也找得到：卡片上的、来源里的，和文字里写成链接的
    const sites = c?.type === 'links' || c?.type === 'sources' ? c.items.map((x) => x.site).join(' ') : ''
    const own = textOf(i)
    const text = plain(c?.type === 'sources' ? L('查过的网页：', 'Pages it read: ') + listed(c.items.map((x) => x.title)) : own)
    const all = `${text} ${own} ${sites}`.toLowerCase()
    if (!text || !words.every((w) => all.includes(w))) continue
    const at = Math.max(0, text.toLowerCase().indexOf(words[0]!) - 24)
    out.push({ id: i.id, at: i.at, mine: i.kind === 'user', text: (at ? '…' : '') + clip(text.slice(at).replace(/^[\udc00-\udfff]/, ''), 120) })
    if (out.length >= limit) break
  }
  return out
}
/** 去掉加粗、标题这些记号，一行读下来 */
const plain = (s: string) => oneLine(s.replace(/\[([^\]]+)\]\([^)]*\)/g, '$1').replace(/[*_`#>|]+/g, ' '), 20_000)
