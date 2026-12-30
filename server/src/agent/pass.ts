import { L } from '../lang.ts'
import type { Approval } from './tool.ts'

/**
 * 你点了「同意，让它自己连」：这一次、这几个网页上，它不用再一步一步问你。
 * 页面上冒出来的密码和密钥由程序接走，AI 只看到一个代号，填表时程序再换回来。
 * 单独放一个文件，除了语言不引用别的模块：围栏也要用它。
 */
export interface Pass {
  /** 在连哪个服务 */
  id: string
  granted: string[]
  /** 只在这些网页上算数 */
  pages: RegExp[]
  /** 这个服务的密钥长什么样 */
  keys: RegExp[]
  /** 能不问就发出去的话，例如给 BotFather 的命令 */
  sends?: (text: string, url: string) => boolean
  /** 我们自己发起的那次登录，它的应用编号。别的应用要权限，照样问你 */
  client?: string
  /** 停了、取消了：正在试的那一次也不算数 */
  off?: boolean
  until: number
  got: Map<string, string>
}
let pass: Pass | undefined
/** 接走过的，以后也不给 AI 看：页面可能还开着 */
const kept: string[] = []

export const grantPass = (p: Pass) => (pass = p)
export const dropPass = (off = false) => {
  if (pass && off) pass.off = true
  pass = undefined
}
export const current = () => (pass && Date.now() < pass.until ? pass : undefined)
/** 刚看到的那一页上写着密钥，或者几分钟前刚接走过：不拍小图 */
let showing = false
let quiet = 0
export const holding = () => showing || Date.now() < quiet

/** 把权限交给别的应用的页面。网址里认得出是我们自己发起的那一次，才算同意过 */
const HANDOVER = /oauth|authori[sz]e|consent|\/device(\/|$)|\/pair(\/|$)/i
/** 对方的条款，只能你自己同意 */
export const TERMS = /条款|同意并|terms (of|and|&)|\bi (agree|accept)\b|agree (and|&|to)/i
/** 这一步不用再问你吗。花钱的、删东西的、围栏拦的，照样要问 */
export function covered(url: string, ask?: Approval, sent?: string): boolean {
  const p = current()
  if (!p || !URL.canParse(url)) return false
  const u = new URL(url)
  if (u.protocol !== 'https:' || u.username || !p.pages.some((re) => re.test(u.origin + u.pathname))) return false
  if (u.hostname !== 'console.cloud.google.com' && HANDOVER.test(u.pathname) && !(p.client && u.searchParams.get('client_id') === p.client)) return false
  if (!ask) return true
  // 要去的是别的网站
  if (ask.grave || ask.force || ask.grant?.key.startsWith('site:')) return false
  // 聊天的网站上，只有认得的那几句能直接发，别的点击也要问
  if (p.sends) return sent !== undefined && p.sends(sent, url)
  return sent === undefined
}

const name = (i: number) => `〔密钥${i}〕`
/** 盖住的密钥。卡片上你也看得到 */
export const HIDDEN = () => L('（密钥，已隐藏）', '(key, hidden)')
/** 代号给 AI 认，两种语言一样；写到卡片上给你看时换成你的语言 */
export const namesOut = (s: string) => L(s, s.replace(/〔密钥(\d+)〕/g, '[key $1]'))
/** 一行里除去编号、角色这些，只剩下写着的字 */
const words = (line: string) => line.replace(/^\s*(\[\w+[^\]]*\]|#+|[-*•])\s*/, '').replace(/[\u00a0\u200b]/g, ' ').trim()

/** 16 个字母的密码，不管中间隔着空格、换行还是编号，都认得出来 */
const spread = new Map<string, RegExp>()
function wipe(text: string, secret: string, by: string): string {
  if (!/^[a-z]{16}$/.test(secret)) return text.replaceAll(secret, by)
  let re = spread.get(secret)
  if (!re) spread.set(secret, (re = new RegExp([...secret].join('(?:[\\s\\u00a0\\u200b]|\\[\\w+ [^\\]\\n]{0,12}\\])*'), 'g')))
  return text.replace(re, by)
}

/** 给 AI 看之前：把密钥换成代号。page：是从网页或屏幕上读来的，才在里面找新的。saved 是已经存着的那些，也不给看 */
export function stash(text: string, page = true, saved: string[] = []): string {
  let t = text
  const p = current()
  if (p) {
    const take = (s: string) => {
      const old = [...p.got].find(([, v]) => v === s)?.[0]
      if (old) return old
      const n = name(p.got.size + 1)
      p.got.set(n, s)
      kept.push(s)
      quiet = Date.now() + 3 * 60_000
      return n
    }
    for (const [n, v] of p.got) t = wipe(t, v, n)
    for (const re of p.keys) t = t.replace(re, (s) => take(s))
    if (page && p.id === 'gmail') t = letters(t, take)
  }
  for (const s of new Set([...kept, ...saved])) t = wipe(t, s, HIDDEN())
  showing = t !== text || /〔密钥\d+〕/.test(text)
  return t
}
/**
 * Google 的应用专用密码：16 个小写字母，四个一组。写在一句话里、按钮里、格子里都算；
 * 有时一个字母一格，读出来是「a b c d」，或者拆成好多行。四个里有两个是常见单词的是平常的句子，不算。
 */
const COMMON = new Set('this that with from your have will page help apps when what they them then than more code make used uses need want sign back into over only some time like just also here each such most many much very well work show data user name mail list next link text type view edit open save done been were does know take give find keep even made same both last long must left once able sure turn send read site step find copy also menu home free plan info tool sent card bank past form area main call word line full news blog about these those which where there their other after before phone first using email'.split(' '))
const GAP = '[ \\u00a0\\u200b]'
const GROUPS = new RegExp(`(?<![A-Za-z])[a-z]{4}(?:${GAP}{1,3}[a-z]{4}){3}(?![A-Za-z])`, 'g')
const SINGLE = new RegExp(`(?<![A-Za-z]${GAP}{0,2})[a-z](?:${GAP}{1,3}[a-z]){15}(?!${GAP}{0,2}[A-Za-z])`, 'g')
/** 一整串写在一起的，要单独占一行或一格，不然会碰上长单词 */
const WHOLE = /(?<=^|[：:="「]\s*)[a-z]{16}(?=$|["」\]])/gm
/** 拆成好几行时的一行：一两个字母，或者两组 */
const PIECE = /^[a-z]{1,4}( [a-z]{1,4}){0,3}$/
function letters(text: string, take: (s: string) => string): string {
  const only = (x: string) => take(x.replace(/[^a-z]/g, ''))
  const lines = text.replace(GROUPS, (x) => (x.split(/[^a-z]+/).filter((w) => COMMON.has(w)).length >= 2 ? x : only(x))).replace(SINGLE, only).replace(WHOLE, only).split('\n')
  const out: string[] = []
  for (let i = 0; i < lines.length; i++) {
    if (PIECE.test(words(lines[i]!))) {
      let all = ''
      let j = i
      let plain = 0
      for (; j < lines.length && all.length < 16; j++) {
        const x = words(lines[j]!)
        if (x && !PIECE.test(x)) break
        plain += x.split(' ').filter((w) => COMMON.has(w)).length
        all += x.replace(/ /g, '')
      }
      if (all.length === 16 && plain < 2) {
        out.push(take(all))
        i = j - 1
        continue
      }
    }
    out.push(lines[i]!)
  }
  return out.join('\n')
}

/** 代号换回真的 */
export const real = (v: string) => {
  const p = current()
  let s = v.trim()
  for (const [n, k] of p?.got ?? []) s = s.replaceAll(n, k)
  return s
}
