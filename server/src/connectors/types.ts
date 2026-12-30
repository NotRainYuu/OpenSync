import { L } from '../lang.ts'

export interface CalendarEvent {
  id: string
  title: string
  start: number
  end: number
  allDay?: boolean
  location?: string
  note?: string
  calendar?: string
  people?: string[]
  /** 取消了，或者你拒绝了邀请（会还开着，只是你不去） */
  gone?: 'cancelled' | 'declined'
  /** 什么时候建的 */
  created?: number
}
export interface CalendarList {
  events: CalendarEvent[]
  /** 这次没读到的日历。它们的日程不在 events 里，但不等于没有 */
  failed: { id: string; name: string }[]
  /** 这次读到了哪些日历，自己的那个写 primary */
  read: string[]
}
export type EventInput = Pick<CalendarEvent, 'title' | 'start' | 'end' | 'allDay' | 'location' | 'note'>
export interface CalendarApi {
  list(from: number, to: number, query?: string): Promise<CalendarList>
  get(id: string): Promise<CalendarEvent>
  create(e: EventInput): Promise<CalendarEvent>
  update(id: string, e: Partial<EventInput>): Promise<CalendarEvent>
  remove(id: string): Promise<unknown>
}

export interface MailHead {
  id: string
  from: string
  to: string
  subject: string
  at: number
  unread: boolean
  snippet: string
  /** 群发邮件，有退订链接 */
  bulk?: boolean
  /** 验证码、重置密码的邮件，整封挡住了 */
  hidden?: boolean
  /** 挡住了内容，但标题说的是账号有动静（新设备登录、密码被改了），这件事本身要让你知道 */
  alert?: boolean
}
export interface Mail extends MailHead {
  body: string
  files: string[]
}
export interface MailApi {
  search(q: { query?: string; unread?: boolean; from?: string; after?: number; limit?: number }): Promise<MailHead[] & { /** 这次没能找全，说清楚只找了哪些 */ note?: string }>
  read(id: string): Promise<Mail>
  /** replyTo 是要回复的那封的 id */
  send(m: { to: string; subject: string; body: string; replyTo?: string }): Promise<void>
  /** 没有遮住的原文，只给 agent/codes.ts 找验证码用，绝不能交给 AI。从 since 开始，每次 next 只给新来的 */
  raw?(since: number): Promise<RawBox>
}
export interface RawMail {
  id: string
  from: string
  subject: string
  text: string
  at: number
}
export interface RawBox {
  next(): Promise<RawMail[]>
  close(): Promise<void>
}

// ---------- 验证码和登录链接 ----------
// 别人发一封骗它的邮件，就可能让它把验证码读出来、转发出去，那样能登录你的账号。
// 分两层：一看就是登录、改密码的，整封挡住；其他的照常给它看，只把里面像验证码的数字和登录链接盖掉。
// 第二层认得宽一些也没关系，盖错了只少看几个字，不会让账单、订单整封不见。

/** 一看就是登录用的 */
const SECRET =
  /验证码|驗證碼|校验码|校驗碼|动态密码|動態密碼|动态码|一次性(密码|密碼|代码)|安全代码|安全码|安全碼|登录码|登入碼|認証コード|確認コード|認証番号|รหัสยืนยัน|授权码.{0,6}\d{4,8}|(重置|重設|重设|重新设置|重新設定|找回).{0,8}(密码|密碼)|(verification|security|recovery|login|log-?in|sign-?in|access|authentication) code|one[- ]?time (pass|code)|\botp\b|passcode|steam guard|temporary password|(reset|forgot|forgotten) (your |my )?password|password reset|(choose|set|create) a new password|sign[- ]?in (link|attempt)|log[- ]?in link|link to (log|sign)[- ]?in|finish signing in|magic link|confirm your (email|account)|\bcode\b[^.]{0,40}(?<!\d[ )-]{0,2})\b\d{3}[ -]\d{3}\b(?![ -]?\d)/i
/** 说登录的事，也可能是同事在聊工作。同时有码或链接才算 */
const LOGIN = /登录(确认|提醒|验证)|登入(確認|提醒|驗證)|two[- ]factor|2fa/i
/** 只看主题的：正文里提一句「请尽快修改密码」的是安全提醒，要让你知道 */
const TITLE = /(reset|change|set|setting)( up)? (the |your |my |a new )?password\b|密[码碼].{0,4}(重置|重設|重设|找回)|(重置|重設|重设|重新设置|重新設定|修改|找回|设置新).{0,8}(密码|密碼)/i
/** 家门和 Wi-Fi 的密码不是登录用的 */
const HOME = /大门|单元门|房门|门锁|门禁|門禁|无线|wi-?fi/i
/** 主题像登录，正文里还要真的有码或登录链接：「Log in to view your payslip」「大门密码修改通知」不是 */
const ENTER = /^\s*(sign|log)[- ]?in to\b|new password|密码.{0,4}修改/i
/** 「confirmation code」和「your code is 1234」两种都有可能，要看是不是在说订单、行程这些 */
const MAYBE = /confirmation code|确认码|確認碼|\bcode\b( is|[\s:：-]){0,6}\d{4,8}\b|\bcode\b[^.]{0,30}[:：\n]\s*\d{4,8}\b|\b\d{4,8}\b.{0,20}\b(is|as) your.{0,20}\bcode\b/i
const ORDER = /booking|reservation|flight|itinerary|check[- ]?in|boarding|hotel|pick[- ]?up|parcel|package|deliver|\byour order\b|\border (number|no\b|#|status|details|confirm)|promo|discount|coupon|voucher|% off|(zip|dress|tracking) ?code|postal|订单|預訂|预订|航班|酒店|入住|快递|取件|优惠|訂單/i
/** 账单末尾常有一句「请勿向他人透露验证码」，里面没有码也没有链接的，不能因为它挡住整封 */
const WARN = /请勿|切勿|不要|不会.{0,16}(要求|索要|索取|询问)|never|do not|don't|won't|will not/i
/** 提醒里顺带写的客服电话和官网，不是码 */
const HOTLINE = /(致电|拨打|撥打|电话|電話|客服|热线|熱線|专线|\bcall( us)?( at| on)?|hotline|\btel|\bphone)(电话|電話|热线|熱線|中心|专线)*[\s:：.(（]{0,3}\+?\d[\d ()-]{2,}\d(\s*(或|、|\/|or)\s*\+?\d[\d ()-]{2,}\d)*/gi
/** 说的就是这个链接，那它就是要挡的 */
const LINK = /\blinks?\b|链接|連結|鏈接|reset|重置|重設|重设|找回|(sign|log)[- ]?in/i
const holds = (x: string) => TOKEN.test(LINK.test(x) ? x.replace(HOTLINE, '') : x.replace(HOTLINE, '').replace(/https?:\/\/\S*/gi, ''))
const TOKEN = /\d{4,8}|\d{3}[ -]\d{3}|https?:|\b(?=[A-Z-]*\d)[A-Z0-9-]{5,}\b/
const ALONE = /^\s*(\d{4,8}|\d{3}[ -]\d{3})\s*$/m
/** 开会的密码、门锁的密码是要给你看的 */
const MEET = /meeting (id|number)|会议号|join (zoom|on your computer|the meeting)|\bdoor\b|check-?in instructions/i
/** 大楼、停车场的码要紧挨着说才算：公司地址里也常有 Building */
const PLACE = /(?<=\b(gate|building|parking|garage|lobby|entrance|lock ?box|key ?box)\b[^.\n]{0,30})\baccess code|\baccess code\b(?=[^.\n]{0,30}\b(gate|building|parking|garage|lobby|entrance|lock ?box|key ?box)\b)/gi

/** 地址里就看得出是登录、改密码用的，后面还带着一长串 */
const URLS = /https?:\/\/[^\s"'<>，。；、（）「」]+/gi
const loginLink = (u: string) => {
  const path = u.replace(/^https?:\/\/[^/?#]+/i, '')
  return /reset|verif|activat|recover|magic|log-?in|sign-?in|\bauth|token|\botp|passw(or)?d/i.test(path) && /[?&#=/][\w.~%+-]{6,}/.test(path)
}
/** 说到登录、验证、密码 */
const NEAR = /验证|驗證|认证|認証|动态密|登录|登入|登陆|密码|密碼|passw|passcode|\botp\b|verif|(log|sign)(ing)?[- ]?(in|on)\b|2fa|two[- ]factor|รหัส|(请勿|不要|do not|don't|never).{0,10}(共享|分享|透露|泄露|告诉|share)/i
/** 像码的数字：不是年份、日期、钟点、金额和电话的一截 */
const DIGITS =
  /(?<![\w.,/:#-]|[$¥€£฿]\s?|\d[ -]|(?:致电|电话|客服|热线|拨打|call|hotline|tel)[^\d\n]{0,6}|\b(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.? (?:\d{1,2},? )?)(?:\d{4,8}|\d{3}[ -]\d{3}|(?=[A-Z]*\d)(?=\d*[A-Z])[A-Z0-9]{5,8})(?![\w%]|[.,/:-]?\d|[ -]\d|\s*(?:年|元|块|บาท|baht|thb|usd|rmb|cny|円))/g
const cover = (s: string, meet: boolean) => {
  const t = s.replace(URLS, (u) => (loginLink(u) ? '〔登录链接，已挡住〕' : u))
  if (meet) return t
  const order = ORDER.test(t)
  // 网址里的数字不动
  const links = [...t.matchAll(URLS)].map((m) => [m.index, m.index + m[0].length] as const)
  return t.replace(DIGITS, (x, at: number) => {
    if (links.some(([a, b]) => at >= a && at < b)) return x
    const [before, after] = [t.slice(Math.max(0, at - 50), at), t.slice(at + x.length, at + x.length + 50)]
    // 订单、行程的确认码，旁边常有一句「登录管理预订」
    if (order && /\b(confirmation|booking|reservation) (code|number)( is|[\s:：#])*$/i.test(before)) return x
    // 同一句里说到登录；或者这一句说的是码（或只有这几个字），旁边一句说到登录
    const own = before.split(/[。！？!?\n]|\.\s/).at(-1)! + ' ' + after.split(/[。！？!?\n]|\.(?:\s|$)/)[0]
    return NEAR.test(own) || ((!own.trim() || /\bcode\b|码|碼|番号/i.test(own)) && NEAR.test(before + ' ' + after)) ? '〔码，已挡住〕' : x
  })
}

function looksSecret(subject: string, rest: string): boolean {
  if (TITLE.test(subject) && !HOME.test(subject)) return true
  if (ENTER.test(subject) && !HOME.test(subject) && ([...rest.matchAll(URLS)].some((m) => loginLink(m[0])) || (SECRET.test(rest) && TOKEN.test(rest)))) return true
  const kept = subject + '\n' + rest.split(/(?<=[。！？.!?\n])/).filter((x) => !WARN.test(x) || holds(x)).join('')
  const s = (MEET.test(kept) ? kept.replace(/(?<!one[- ]?time )\bpasscode|\baccess code/gi, '') : kept).replace(PLACE, '')
  return SECRET.test(s) || (LOGIN.test(s) && TOKEN.test(s)) || (MAYBE.test(s) && !ORDER.test(s)) || (ALONE.test(rest) && SECRET.test(rest))
}

/** 已经发生的事：新登录、密码或邮箱改了。「请重置密码」「你的验证码」不算 */
const ALERT = /new (sign|log)-?in|(sign|log)(ged|-?in)?.{0,20}(new|unknown|unrecogni[sz]ed) (device|browser|location)|(password|email|phone( number)?|2fa|two-factor|recovery \w+).{0,20}\b(was|were|has been|have been|just)\b.{0,12}\b(chang|reset|updat|remov|add|disabl|turned off)|suspicious|unusual|新设备|新設備|异地|異地|可疑|异常|異常|(密码|密碼|手机号?|邮箱|郵箱).{0,6}(已|被)(成功)?(修改|更改|变更|重置|重設|解绑)/i
/** 验证码和重置密码的邮件不给 AI 看 */
export function guardMail<T extends MailHead>(m: T): T {
  const body = (m as unknown as Partial<Mail>).body
  const rest = [m.snippet, body?.slice(0, 3000) ?? ''].join('\n')
  // 合起来看：主题说「Your code」、正文才说是哪个航班的，不算
  if (looksSecret(m.subject, rest)) {
    const note = '（验证码或重置密码的邮件，内容已挡住，请用户自己看）'
    if (ALERT.test(m.subject) && !TOKEN.test(m.subject)) {
      const kept = '（里面有改密码的链接，内容已挡住。让用户自己打开邮箱里的这一封看，或者自己去官网看，不要点来路不明的链接）'
      return { ...m, hidden: true, alert: true, snippet: kept, ...(body !== undefined ? { body: kept } : {}) }
    }
    return { ...m, hidden: true, subject: L('（验证码或重置密码的邮件）', '(An email with a code or a password reset)'), snippet: note, ...(body !== undefined ? { body: note } : {}) }
  }
  const whole = m.subject + '\n' + rest
  const meet = MEET.test(whole) || HOME.test(whole)
  return { ...m, subject: cover(m.subject, meet), snippet: cover(m.snippet, meet), ...(body !== undefined ? { body: cover(body, meet) } : {}) }
}
