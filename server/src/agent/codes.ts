import { mail } from '../connectors/index.ts'
import type { RawMail, RawBox } from '../connectors/types.ts'
import { getMeta, setMeta } from '../db.ts'
import { Friendly, hub } from '../hub.ts'
import { L } from '../lang.ts'
import { MIN, oneLine } from '../util.ts'
import { CASH } from './guard.ts'
import { listed } from './wording.ts'

/**
 * 替你拿一次性验证码。全程只有程序看得到：从邮件、短信、电脑通知里找出来，直接填进正在登录的那个网页。
 * 不给 AI，不写进对话和记录，10 分钟后忘掉。付款、转账、改密码用的码一律不碰，那种要你自己填。
 */

/** 收到的一条里有验证码 */
export interface Found {
  /** 哪里来的哪一条，用过的不再用 */
  key: string
  /** Gmail、短信、电脑通知 */
  via: string
  /** 谁发来的，例如 verify@x.com、【淘宝】 */
  from: string
  code: string
  /** 给你看的样子，码盖住了 */
  shown: string
  text: string
  /** 是付钱、改密码用的，不能替你填 */
  grave: boolean
  at: number
  /** 看不出是谁发的（短信没带名字） */
  anon?: boolean
}

const KEEP = 10 * MIN
const WORD = /验证码|驗證碼|校验码|校驗碼|动态(密)?码|動態(密)?碼|安全码|安全碼|安全代码|确认码|確認碼|登录码|登入碼|認証|確認コード|一次性|passcode|one[- ]?time|\botp\b|\bcodes?\b|\bpin\b|รหัส|verif|c[óo]digo|(?<!\p{L})код|인증|확인 ?코드|m[aã] (xác|otp)|kode\b/giu
const SHAPE = /(?<!(?<!码|碼|[Cc]ode|CODE|[Oo]tp|OTP|[Pp]in|PIN|รหัส):)(?<![\w.,/#@$¥€£฿*•-])(?:[A-Z]-)?(\d{3}[ -]\d{3}|\d{4,8}|(?=[A-Z]*\d)(?=\d*[A-Z])[A-Z0-9]{5,8})(?![\w@%]|[.,/:-]?\d|\s*(?:年|元|块|分钟|分鐘|小时|小時|秒|天|minutes?|mins?|hours?|seconds?|baht|thb|usd|บาท|นาที))/g
/** 不是登录用的：付钱、转钱、改密码、换绑手机、绑定新设备。这些码等于你亲手签字 */
const GRAVE = new RegExp(
  String.raw`付款|支付|交易|[转轉][账帳]|消[费費]|扣款|[汇匯]款|提[现現款]|[银銀]行卡|信用卡|[开開]通|[贷貸]|(重置|重[设設]|修改|更改|[变變]更|找回|[设設]置|[设設]定|更[换換]).{0,6}(密[码碼]|手[机機]|[号號][码碼]|[邮郵]箱|信箱|[电電]子[邮郵]件)|改密|解[绑綁除]|[换換][绑綁]|[绑綁]定|[注註][销銷]` +
    String.raw`|\b(transactions?|payments?|purchases?|pay|transfers?|withdraw\w*|card ending|checkout|beneficiary|payee|amount)\b|\b(reset|change|update|recover|modify|remove|link|register|add|enroll?)\b.{0,24}\b(password|passcode|phone|mobile|number|email|account|device|card|wallet)\b|\bpassword (reset|change)|\b(delete|close) (your |the |my )?account` +
    String.raw`|振込|振り込み|お?支払|決済|送金|出金|引き出し|(パスワード|電話番号|メールアドレス).{0,8}(変更|再設定|リセット)|결제|이체|송금|출금|(비밀번호|전화번호|휴대폰).{0,8}(변경|재설정)|ชำระ|โอน|ถอน|(เปลี่ยน|ตั้ง|รีเซ็ต).{0,10}รหัส|оплат|перевод|списан|\b(pago|compra|transferencia|retiro)\b|thanh toán|chuyển (tiền|khoản)|` + CASH,
  'i',
)
/** 码本身就叫「支付验证码」的，不管前后写了什么 */
const SIGN = /(支付|付款|[转轉][账帳]|交易|消[费費]|提[现現]|[汇匯]款)\s*([验驗][证證]|[动動][态態]|校[验驗]|[确確][认認])?(码|碼)|\b(payment|transaction|transfer|purchase) (verification )?(code|otp|password|pin)\b/i
/** 每封登录邮件末尾都有一句「不是你本人就改密码」「不要告诉别人，以免损失」。只去掉这几个词往后的半句，前面写的照样看 */
const ASIDE = /(请勿|請勿|切勿|勿[将將]|不要|以免|避免|防止|[谨謹]防|忽略|如有疑[问問]|\b(never|do not|don['’]t|won['’]t|will not|ignore|avoid|protect)\b)[^。！!？?；;\n，,.]*/gi
/** 「不是你本人的话，……」一直到这句说完 */
const NOTME = /\bif (this|it|you|that)\b[^.\n]{0,24}(n['’]t|\bnot)\b[^.\n]*|(如非|若非|如果不是|若不是|[并並]非|不是您?本人|非您?本人)[^。\n]*/gi
export const grave = (text: string) => SIGN.test(text) || GRAVE.test(text.replace(NOTME, ' ').replace(ASIDE, ' '))

/** 从一条消息里找出验证码。没有就是空的 */
export function pickCode(subject: string, body: string): string {
  const text = (subject + '\n' + body.slice(0, 6000)).replace(/https?:\/\/\S+|[\w.+-]+@[\w.-]+/g, ' ')
  const words = [...text.matchAll(WORD)].map((m) => [m.index, m.index + m[0].length] as const)
  if (!words.length) return ''
  let best = ''
  let top = 0
  for (const m of text.matchAll(SHAPE)) {
    const code = m[1]!
    const at = m.index
    const end = at + m[0].length
    const near = Math.min(...words.map(([a, b]) => (at >= b ? at - b : a >= end ? a - end : 0)))
    const line = text.slice(text.lastIndexOf('\n', at) + 1, (text.indexOf('\n', end) + 1 || text.length + 1) - 1)
    const before = text.slice(Math.max(0, at - 14), at)
    let n = Math.max(0, 80 - near)
    if (line.trim() === m[0].trim()) n += 40
    if (at < subject.length) n += 20
    const digits = code.replace(/\D/g, '').length
    if (/^\d{6}$|^\d{3}[ -]\d{3}$/.test(code)) n += 15
    if (/^(19|20)\d\d$/.test(code)) n -= 45
    if (/尾号|尾號|ending( in)?|客服|热线|致电|电话|订单|ref|order|©|\bid\b|no\.?|#|\bcall (us )?(at |on )?\+?$|\bphone( number)?:? *\+?$|hotline|helpline|\btel\b/i.test(before)) n -= 60
    if (!digits) n = 0
    if (n > top) (top = n), (best = code)
  }
  return top > 20 ? best.replace(/[ -]/g, '') : ''
}

const cover = (s: string, code: string) => {
  const spaced = [...code].map((c) => c.replace(/\W/g, '')).join('[ -]?')
  return s.replace(/https?:\/\/\S+/g, '').replace(new RegExp(spaced, 'g'), '••••••')
}
function found(key: string, via: string, who: string, title: string, body: string, at: number): Found | undefined {
  // 有人会发一个几万字的标题过来，找一遍能把服务器卡住
  const subject = title.slice(0, 300)
  const code = pickCode(subject, body)
  if (!code) return
  // 有的把码写在标题或名字里
  const from = cover(who.slice(0, 200), code)
  const text = `${subject}\n${body.slice(0, 6000)}`
  // 给你认的那一句：有码的那一行，没有就用主题
  const line = text.split('\n').find((l) => l.replace(/[ -]/g, '').includes(code) && l.trim().length > code.length + 3) ?? subject
  const at0 = Math.max(0, text.search(new RegExp([...code].join('[ -]?'))))
  return { key, via, from, code, shown: oneLine(`${from}${L('：', ': ')}${cover(line, code)}`, 90), text, grave: grave(subject + '\n' + text.slice(0, at0 + 300)), at }
}

// ---------- 短信和电脑通知送过来的 ----------
let inbox: Found[] = []
const fresh = () => (inbox = inbox.filter((f) => Date.now() - f.at < KEEP))
const SMS = () => L('短信', 'text messages')
const POPUPS = () => L('电脑通知', 'PC notifications')
/** 收到一条短信或通知。里面有验证码的留下 10 分钟，返回真 */
export function received(where: string, from: string, text: string, at = Date.now()): boolean {
  const via = /^(短信|text message)/i.test(where) ? SMS() : /^(电脑通知|pc notification)/i.test(where) ? POPUPS() : where
  const brand = /【(.{1,20}?)】|^\s*\[(.{2,20}?)\]/.exec(text)
  const f = found(`${via}:${at}:${text.length}:${text.slice(0, 8)}`, via, brand ? `【${(brand[1] ?? brand[2])!.trim()}】` : from || via, '', text, Math.min(at, Date.now()))
  if (!f) return false
  if (!brand && !from) f.anon = true
  // 同一条短信，iPhone 转来一次、「手机连接」又弹一次的，只算一条
  if (!fresh().some((x) => x.code === f.code && x.via !== f.via && Math.abs(x.at - f.at) < MIN)) inbox.push(f)
  return true
}

// ---------- 是不是这个网站发的 ----------
const PAIRS = new Set('ltd.uk plc.uk me.uk sch.uk nhs.uk police.uk web.id my.id sch.id biz.id id.au asn.au school.nz geek.nz web.za nom.br art.br adv.br blog.br eng.br ind.br web.tr gen.tr bel.tr k12.tr nom.co web.ve info.pl waw.pl idf.il muni.il k12.il ad.jp ed.jp gr.jp lg.jp idv.tw idv.hk mi.th'.split(' '))
/** accounts.google.com → google.com；dticket.railway.co.th → railway.co.th */
export function baseOf(site: string): string {
  const host = site.toLowerCase().replace(/:\d+$/, '')
  const p = host.split('.').filter(Boolean)
  if (p.length <= 2 || /^[\d.]+$/.test(host)) return p.join('.')
  const two = (/^(co|com|net|org|go|or|ac|gov|edu|in|ne|gen|gob|gouv|govt|gub|mil)$/.test(p.at(-2)!) && p.at(-1)!.length === 2) || PAIRS.has(p.slice(-2).join('.'))
  return p.slice(two ? -3 : -2).join('.')
}
/** 太普通的字，出现在谁的短信里都不奇怪，不能拿来认网站 */
const PLAIN = /^(code|codes|verify|verified|verification|login|signin|sign|mail|email|account|accounts|secure|security|safe|bank|banking|pay|payment|online|service|services|support|team|your|this|that|with|never|share|time|pass|passcode|password|auth|sms|otp|pin|app|web|www|the|user|info|help|home|shop|store|please|expires?|minutes?|valid|number|phone|new|here|from|enter|use|one|for|and|not|are|will|confirm|access|request|message|notice|center|device)$/
/** 你认过的：这个网站的码是谁发的 */
const known = () => getMeta<Record<string, string[]>>('codefrom', {})
const senderOf = (f: Found) => (/@([\w.-]+)/.exec(f.from)?.[1] ? baseOf(/@([\w.-]+)/.exec(f.from)![1]!) : f.from.toLowerCase())
/** 名字一样、后缀不同的，只认大公司会用的：.com 和各国的域名。grab.xyz、google.co 这种谁都能注册 */
const HOME = /\.(com|(co|com|or|go|ac|ne|net|org)\.[a-z]{2}|(?!co|io|ai|me|tv|cc|ws|gg|sh|to|so|ly|fm|am|pw|su|tk|ml|ga|cf|gq|la|vc|st|nu|ms|gl|im|ac|sc|bz|mn|ag|lc|pn|cx|ph)[a-z]{2})$/
export function fits(f: Found, site: string): boolean {
  const base = baseOf(site)
  const name = base.split('.')[0]!
  const sender = senderOf(f)
  if (!f.anon && known()[base]?.includes(sender)) return true
  if (sender === base) return true
  const text = f.text.toLowerCase()
  // 里面提到的网站只有这一个才算。邮件底下常有 Facebook、App Store 的链接，那不是它们发的
  const domains = new Set([...text.replace(/[\w.+-]+@[\w.-]+/g, ' ').matchAll(/(?<![\w.-])(?:[a-z0-9-]+\.)+[a-z]{2,}(?![\w-])/g)].map((m) => baseOf(m[0])))
  if (domains.size === 1 && domains.has(base)) return true
  if (!domains.size && new RegExp(`(?<![\\w.-])${base.replace(/\W/g, '\\$&')}(?![\\w-]|\\.\\w)`).test(text)) return true
  if (name.length < 3 || PLAIN.test(name) || !HOME.test(base)) return false
  // facebookmail.com 发的是 facebook.com 的
  if (f.from.includes('@')) return new RegExp(`^${name.replace(/\W/g, '\\$&')}-?(mail|email|mailer|notify|notifications?|alerts?|accounts?|app|support|team|inc|hq)?$`).test(sender.split('.')[0]!)
  return !domains.size && new RegExp(`(?<![a-z0-9-])${name.replace(/\W/g, '\\$&')}(?![a-z0-9-])`).test(text)
}
/** 谁都能在上面放自己网页的地方：网址是大公司的，网页不是 */
export const shared = (site: string) =>
  /(^|\.)((sites|docs|script|forms|groups|storage)\.google\.com|(storage|script)\.googleapis\.com|script\.googleusercontent\.com|translate\.goog|web\.app|firebaseapp\.com|cloudfront\.net|amazonaws\.com|azurewebsites\.net|windows\.net|azurestaticapps\.net|trycloudflare\.com|ngrok(-free)?\.(io|app|dev))$|\.(github\.io|gitlab\.io|vercel\.app|netlify\.app|pages\.dev|workers\.dev|r2\.dev|wordpress\.com|blogspot\.[a-z.]+|wixsite\.com|weebly\.com|webflow\.io|herokuapp\.com|onrender\.com|replit\.app|repl\.co|glitch\.me|surge\.sh|notion\.site|myshopify\.com|square\.site|carrd\.co|framer\.(app|website)|fly\.dev|deno\.dev|typeform\.com|jotform\.com|canva\.site|my\.canva\.site|lovable\.app|bubbleapps\.io|godaddysites\.com|strikingly\.com|tumblr\.com|duckdns\.org|run\.app|appspot\.com|hf\.space|streamlit\.app|supabase\.co|substack\.com|eu\.org|githubusercontent\.com|gitbook\.io|github\.dev|codepen\.io|csb\.app|stackblitz\.io|webcontainer\.io|loca\.lt|serveo\.net|no-ip\.org|ddns\.net|hopto\.org|sslip\.io|nip\.io|b-cdn\.net|digitaloceanspaces\.com|ondigitalocean\.app|railway\.app|up\.railway\.app|koyeb\.app|val\.run|web\.val\.run|pythonanywhere\.com|altervista\.org|neocities\.org|sharepoint\.com|zendesk\.com|hubspotpagebuilder\.com|mystrikingly\.com|beehiiv\.com|medium\.com|bitbucket\.io|readthedocs\.io)$/i.test(site.replace(/:\d+$/, ''))
/** 你点了「就用这个」：以后这个网站的码从它那里来的就算 */
export function learnSender(f: Found, site: string) {
  // 不知道是谁发的不能记：记住「短信」等于以后谁发来的都算
  if (f.anon) return
  const base = baseOf(site)
  const all = known()
  setMeta('codefrom', { ...all, [base]: [...new Set([...(all[base] ?? []), senderOf(f)])].slice(-5) })
}

// ---------- 去哪里找 ----------
const boxes = () => ['gmail', 'mailbox'].filter((id) => hub.isOn(id))
/** 能收到验证码的地方，写给你看：「Gmail、短信」。一个都没有就是空的 */
export function places(): string {
  if (hub.demo) return ''
  return listed([...boxes().map((id) => hub.connector(id)!.name), ...(hub.isOn('sms') ? [SMS()] : []), ...(hub.isOn('notices') ? [POPUPS()] : [])])
}
/** 同意过一个网站，它的子域名也算。谁都能放网页的地方（github.io 这种），只算那一个 */
export const wholeSite = (host: string) => {
  const h = host.toLowerCase().replace(/:\d+$/, '').replace(/\.$/, '').replace(/^www\./, '')
  return shared(h) ? h : baseOf(h)
}
export const grantKey = (site: string) => 'code:' + baseOf(site)

/** 开着找一阵子。邮箱的连接一直留着，不用每次重新登录 */
export function hunt(since: number) {
  const open = new Map<string, Promise<RawBox | undefined>>()
  const seen = new Map<string, Found | undefined>()
  const bad = new Map<string, number>()
  let closed = false
  const box = (id: string) => {
    let b = open.get(id)
    if (!b)
      open.set(
        id,
        (b = mail(id).raw!(since).catch((e: Error) => {
          console.error(`[验证码 ${id}]`, e.message)
          // 密码失效了：说出来，不再试。一直重试，邮箱会把账号锁住
          if (e instanceof Friendly && ['expired', 'token', 'authToken'].includes(e.code)) {
            if (hub.connector(id)?.status === 'on') hub.setLink(id, { status: 'expired', error: e.message })
          } else if ((bad.set(id, (bad.get(id) ?? 0) + 1), bad.get(id)! < 4)) open.delete(id)
          return undefined
        })),
      )
    return b
  }
  return {
    /** 现在有哪些，新的在前 */
    async look(): Promise<Found[]> {
      await Promise.all(
        boxes().map(async (id) => {
          const b = await box(id)
          if (!b || closed) return
          try {
            for (const m of await b.next()) seen.set(`${id}:${m.id}`, fromMail(id, m))
          } catch (e) {
            console.error(`[验证码 ${id}]`, (e as Error).message)
            open.delete(id)
            void b.close().catch(() => {})
          }
        }),
      )
      return [...[...seen.values()].filter((f) => !!f), ...fresh()].filter((f) => f.at >= since).sort((a, b) => b.at - a.at)
    },
    close() {
      closed = true
      for (const b of open.values()) void b.then((x) => x?.close()).catch(() => {})
      open.clear()
      seen.clear()
    },
  }
}
const fromMail = (id: string, m: RawMail) => found(`${id}:${m.id}`, hub.connector(id)?.name ?? id, /<([^>]+)>/.exec(m.from)?.[1] ?? m.from, m.subject, m.text, m.at)
