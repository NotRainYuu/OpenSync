import { lookup as dnsLookup } from 'node:dns'
import http from 'node:http'
import https from 'node:https'
import { BlockList, isIP } from 'node:net'
import { Friendly, hub } from './hub.ts'
import { L } from './lang.ts'

export const MIN = 60_000
export const HOUR = 60 * MIN
export const DAY = 24 * HOUR
export const sleep = (ms: number, signal?: AbortSignal) =>
  new Promise<void>((ok, no) => {
    if (signal?.aborted) return no(signal.reason)
    const t = setTimeout(ok, ms)
    signal?.addEventListener('abort', () => (clearTimeout(t), no(signal.reason)), { once: true })
  })
/** 截到这么长，不把一个表情从中间切开：半个表情客户端读不了 */
export const cut = (s: string, n: number) => s.slice(0, n).replace(/[\ud800-\udbff]$/, '')
export const clip = (s: string, n: number) => (s.length > n ? cut(s, n) + L('……（后面省略）', '… (cut off here)') : s)
/** 看着像网址，其实是文件名、程序名（Node.js）或称呼（Dr.Wang） */
const NOT_SITE = /^(?:[\w-]+\.)*(?:[\w-]+\.(?:[jt]sx?|[cm]js|css|html?|json|ya?ml|toml|xml|csv|txt|java|kt|swift|cpp|php|exe|dll|pdf|docx?|xlsx?|pptx?|png|jpe?g|gif|mp[34])|(?:dr|mr|mrs|ms|prof|st|no|vs)\.[a-z]+)$/i
/** 一段话里写到的网址（没写 https:// 的也算）、邮箱和电话 */
export const contacts = (s: string) => ({
  urls: (s.match(/https?:\/\/[^\s"'<>，。；、（）「」]+|(?<![\w@.-])(?:[a-z0-9-]+\.)+[a-z]{2,}(?![\w@.-])(?:[/?#][^\s"'<>，。；、（）「」]*)?/gi) ?? []).map((u) => u.replace(/[.,;:!?)\]]+$/, '')).filter((u) => !NOT_SITE.test(u)),
  mails: s.match(/[\w.+-]+@[\w-]+(?:\.[\w-]+)+/g) ?? [],
  // 日期、钟点、「15000 - 18000」这样的范围不是电话
  phones: (s.replace(/\d{4}[-/.]\d{1,2}[-/.]\d{1,2}|\d{1,2}:\d{2}|(?<=\d)\s+[-–—~]\s+(?=\d)|\b(19|20)\d\d-(19|20)\d\d\b/g, ',').match(/\+?\d[\d\s()-]{6,}\d/g) ?? []).filter((x) => x.replace(/\D/g, '').length >= 8) as string[],
})
/** 最多等这么久。等到了就把定时器收掉，不拖着 */
export function within<T, U>(ms: number, p: Promise<T>, late: U): Promise<T | U> {
  let timer: NodeJS.Timeout
  return Promise.race([p, new Promise<U>((ok) => (timer = setTimeout(() => ok(late), ms)))]).finally(() => clearTimeout(timer))
}
export const oneLine = (s: string, n = 80) => {
  const t = s.replace(/\s+/g, ' ').trim()
  return t.length > n ? cut(t, n - 1) + '…' : t
}

// ---------- 时间。全部按设置里的时区算，和服务器在哪里无关 ----------
const tz = () => hub.prefs.timezone
const formats = new Map<string, Intl.DateTimeFormat>()
export interface Wall {
  y: number
  mo: number
  d: number
  h: number
  mi: number
  /** 0 是周日 */
  wd: number
}
export function wall(ms: number, zone = tz()): Wall {
  let f = formats.get(zone)
  if (!f) {
    f = new Intl.DateTimeFormat('en-US', { timeZone: zone, hourCycle: 'h23', year: 'numeric', month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric' })
    formats.set(zone, f)
  }
  const p = Object.fromEntries(f.formatToParts(ms).map((x) => [x.type, Number(x.value)])) as Record<string, number>
  return { y: p.year!, mo: p.month!, d: p.day!, h: p.hour!, mi: p.minute!, wd: new Date(Date.UTC(p.year!, p.month! - 1, p.day!)).getUTCDay() }
}
/** 当地的年月日时分 → 时间戳。日超出范围会自动进位 */
export function fromWall(y: number, mo: number, d: number, h = 0, mi = 0, zone = tz()): number {
  const want = Date.UTC(y, mo - 1, d, h, mi)
  let t = want
  // 夏令时切换前后偏移不同，修正两次就准了
  for (let i = 0; i < 3; i++) {
    const w = wall(t, zone)
    t += want - Date.UTC(w.y, w.mo - 1, w.d, w.h, w.mi)
  }
  return t
}
/** 读 "2026-12-27T15:30"、"2026-12-27" 或带时区的写法。读不懂返回 undefined */
export function parseTime(s: string, zone = tz()): number | undefined {
  const m = /^\s*(\d{4})-(\d{1,2})-(\d{1,2})(?:[T\s](\d{1,2}):(\d{2})(?::\d{2}(?:\.\d+)?)?)?\s*(Z|[+-]\d{2}:?\d{2})?\s*$/i.exec(s)
  if (!m) return undefined
  const [y, mo, d, h, mi] = [m[1], m[2], m[3], m[4] ?? '0', m[5] ?? '0'].map(Number) as [number, number, number, number, number]
  if (mo < 1 || mo > 12 || d < 1 || d > 31 || h > 24 || mi > 59) return undefined
  if (m[6]) {
    const t = Date.parse(`${m[1]}-${m[2]!.padStart(2, '0')}-${m[3]!.padStart(2, '0')}T${String(h).padStart(2, '0')}:${String(mi).padStart(2, '0')}:00${m[6].toUpperCase().replace(/^([+-]\d{2})(\d{2})$/, '$1:$2')}`)
    return Number.isNaN(t) ? undefined : t
  }
  return fromWall(y, mo, d, h, mi, zone)
}
export const isDateOnly = (s: string) => /^\s*\d{4}-\d{1,2}-\d{1,2}\s*$/.test(s)
const two = (n: number) => String(n).padStart(2, '0')
const WEEK = '日一二三四五六'
export const isoLocal = (ms: number) => {
  const w = wall(ms)
  return `${w.y}-${two(w.mo)}-${two(w.d)}T${two(w.h)}:${two(w.mi)}`
}
export const isoDay = (ms: number) => isoLocal(ms).slice(0, 10)
export const clock = (ms: number) => isoLocal(ms).slice(11)
export const dayStart = (ms: number, plus = 0) => {
  const w = wall(ms)
  return fromWall(w.y, w.mo, w.d + plus)
}
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
export const dateText = (ms: number) => {
  const w = wall(ms)
  return L(`${w.mo} 月 ${w.d} 日`, `${MONTHS[w.mo - 1]} ${w.d}`)
}
/** 今天、明天、12 月 30 日 */
export function dayText(ms: number, now = Date.now()) {
  const n = Math.round((dayStart(ms) - dayStart(now)) / DAY)
  return L(['昨天', '今天', '明天', '后天'], ['Yesterday', 'Today', 'Tomorrow'])[n + 1] ?? dateText(ms)
}
export const whenText = (ms: number) => `${dayText(ms)} ${clock(ms)}`
/** 写在每条消息前面，让 AI 知道现在几点 */
export const stamp = (ms: number) => `${isoLocal(ms).replace('T', ' ')} 周${WEEK[wall(ms).wd]}`

// ---------- 网络 ----------
/** 要改东西的请求发出去了，却没等到回话：对方可能已经做了。说成「没做成」，AI 会再做一遍（比如发两封一样的信） */
export function noAnswer(e: unknown, who: string): Friendly {
  const x = e as { message?: string; code?: unknown; cause?: { code?: string; message?: string } }
  // 这几种是根本没连上，肯定没做
  if (/ECONNREFUSED|ENOTFOUND|EAI_AGAIN|ENETUNREACH|EHOSTUNREACH|CONNECT_TIMEOUT/.test([x?.code, x?.message, x?.cause?.code, x?.cause?.message].join(' '))) return new Friendly(L(`连不上 ${who}。`, `${who} cannot be reached.`), 'network')
  return new Friendly(L(`${who} 没有回话，不确定有没有做成。先查一下现在的情况，不要直接重做。`, `${who} did not answer, so it may or may not have worked. Check how things are now before doing it again.`), 'unsure')
}

const inner = new BlockList()
for (const [a, n] of [['0.0.0.0', 8], ['10.0.0.0', 8], ['100.64.0.0', 10], ['127.0.0.0', 8], ['169.254.0.0', 16], ['172.16.0.0', 12], ['192.0.0.0', 24], ['192.0.2.0', 24], ['192.88.99.0', 24], ['192.168.0.0', 16], ['198.18.0.0', 15], ['198.51.100.0', 24], ['203.0.113.0', 24], ['224.0.0.0', 4], ['240.0.0.0', 4]] as const) inner.addSubnet(a, n, 'ipv4')
for (const [a, n] of [['::', 128], ['::1', 128], ['64:ff9b::', 96], ['64:ff9b:1::', 48], ['100::', 64], ['2001::', 23], ['2001:db8::', 32], ['2002::', 16], ['fc00::', 7], ['fe80::', 10], ['ff00::', 8]] as const) inner.addSubnet(a, n, 'ipv6')
export function isInner(ip: string): boolean {
  const v4 = /^::ffff:(\d+\.\d+\.\d+\.\d+)$/i.exec(ip)?.[1]
  if (v4) return isInner(v4)
  if (/^::ffff:/i.test(ip)) return true
  const v = isIP(ip)
  return v === 0 || inner.check(ip, v === 6 ? 'ipv6' : 'ipv4')
}

/**
 * 上网时不能连的地址。198.18.0.0/15 放行：有的代理软件（Clash 等）会把每个网站都解析成这一段里的假地址，
 * 真的内部网络不会用它。
 */
export const isReserved = (ip: string) => isInner(ip) && !/^(::ffff:)?198\.1[89]\./i.test(ip)

export interface Page {
  url: string
  status: number
  type: string
  body: Buffer
}
/** 打开外面的网页。不许访问家里和服务器内部的地址：网页内容可能会骗 AI 去读它们 */
export async function fetchPublic(address: string, signal?: AbortSignal, max = 3_000_000, may?: (to: URL) => void): Promise<Page> {
  let url = new URL(address)
  for (let hop = 0; hop < 6; hop++) {
    const r = await get(url, signal, max)
    if (typeof r !== 'string') return r
    url = new URL(r, url)
    may?.(url)
  }
  throw new Error(L('这个网页一直在跳转，打不开', 'this page keeps redirecting and does not open'))
}
function get(url: URL, signal: AbortSignal | undefined, max: number): Promise<Page | string> {
  if (!/^https?:$/.test(url.protocol)) return Promise.reject(new Error(L('只能打开 http 和 https 网页', 'only http and https pages can be opened')))
  const host = url.hostname.replace(/^\[|\]$/g, '')
  if (isIP(host) && isInner(host)) return Promise.reject(new Error(L('不能打开内部网络的地址', 'addresses inside the local network cannot be opened')))
  return new Promise((ok, no) => {
    const req = (url.protocol === 'https:' ? https : http).get(
      url,
      {
        signal: signal ? AbortSignal.any([signal, AbortSignal.timeout(20_000)]) : AbortSignal.timeout(20_000),
        headers: { 'user-agent': 'Mozilla/5.0 (compatible; OpenSync/1.0)', accept: 'text/html,text/plain,application/json,application/pdf;q=0.9,*/*;q=0.5', 'accept-language': L('zh-CN,zh;q=0.9,en;q=0.8', 'en-US,en;q=0.9') },
        // 查到的地址就是真正连的地址，换 DNS 也绕不过去
        lookup(name, opts, cb) {
          dnsLookup(name, { ...opts, all: true }, (e, list) => {
            if (e) return cb(e, '', 0)
            const bad = !list.length || list.some((a) => isReserved(a.address))
            if (bad) return cb(new Error(L('不能打开内部网络的地址', 'addresses inside the local network cannot be opened')), '', 0)
            if (opts.all) (cb as unknown as (e: null, l: typeof list) => void)(null, list)
            else cb(null, list[0]!.address, list[0]!.family)
          })
        },
      },
      (res) => {
        const to = res.headers.location
        if (res.statusCode! >= 300 && res.statusCode! < 400 && to) {
          res.resume()
          return ok(to)
        }
        const parts: Buffer[] = []
        let size = 0
        res.on('data', (c: Buffer) => {
          size += c.length
          if (size > max) {
            parts.push(c.subarray(0, c.length - (size - max)))
            res.destroy()
            done()
          } else parts.push(c)
        })
        const done = () => ok({ url: url.href, status: res.statusCode!, type: String(res.headers['content-type'] ?? ''), body: Buffer.concat(parts) })
        res.on('end', done)
        res.on('error', no)
      },
    )
    req.on('error', no)
  })
}

const ENTITIES: Record<string, string> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', ldquo: '“', rdquo: '”', lsquo: '‘', rsquo: '’', mdash: '—', ndash: '–', hellip: '…', middot: '·', copy: '©' }
export const decodeHtml = (s: string) =>
  s.replace(/&(#x[\da-f]+|#\d+|\w+);/gi, (all, e: string) => {
    if (e[0] !== '#') return ENTITIES[e.toLowerCase()] ?? all
    const n = /^#x/i.test(e) ? parseInt(e.slice(2), 16) : Number(e.slice(1))
    return n > 0 && n <= 0x10ffff ? String.fromCodePoint(n) : ''
  })
/** 去掉所有标签。[^<>] 而不是 [^>]：故意写一大堆「<」的网页也只要扫一遍 */
export const stripTags = (s: string) => s.replace(/<[^<>]*>/g, '')

/**
 * 去掉注释和整段没用的内容（脚本、菜单、表单……）。
 * 从头到尾只走一遍：后面已经没有结束标签的就不再找，不然一封特意做坏的邮件能让整个服务器卡住几分钟。
 */
function dropBlocks(h: string): string {
  const start = /<!--|<(script|style|noscript|svg|template|iframe|nav|footer|form)\b/gi
  const dead = new Set<string>()
  let out = ''
  let from = 0
  for (let m = start.exec(h); m; m = start.exec(h)) {
    const tag = m[1]?.toLowerCase() ?? '--'
    if (dead.has(tag)) continue
    let end = -1
    if (tag === '--') {
      const i = h.indexOf('-->', m.index + 4)
      if (i >= 0) end = i + 3
    } else {
      const close = new RegExp(`</${tag}[^<>]*>`, 'gi')
      close.lastIndex = start.lastIndex
      if (close.exec(h)) end = close.lastIndex
    }
    if (end < 0) {
      dead.add(tag)
      continue
    }
    out += h.slice(from, m.index) + ' '
    from = start.lastIndex = end
  }
  return out + h.slice(from)
}
function inside(h: string, tag: string): string | undefined {
  const open = new RegExp(`<${tag}\\b[^<>]*>`, 'i').exec(h)
  if (!open) return
  const at = open.index + open[0].length
  const end = h.slice(at).search(new RegExp(`</${tag}[^<>]*>`, 'i'))
  return end < 0 ? undefined : h.slice(at, at + end)
}

/** 网页 → 能读的文字。只留正文 */
export function htmlToText(html: string): { title: string; text: string } {
  // 先去掉塞在里面的图片和脚本再截短。反过来的话，开头有一张大图的报告，正文会整个被截掉
  html = html.replace(/\bdata:[\w.+/-]+;base64,[\w+/=]+/g, '')
  const title = decodeHtml(/<title\b[^<>]*>([^<]*)/i.exec(html)?.[1] ?? '').replace(/\s+/g, ' ').trim()
  let h = dropBlocks(html)
  if (h.length > 1_500_000) {
    const cut = h.slice(0, 1_500_000)
    // 不停在一个标签中间
    h = cut.lastIndexOf('<') > cut.lastIndexOf('>') ? cut.slice(0, cut.lastIndexOf('<')) : cut
  }
  for (const tag of ['main', 'article']) {
    const main = inside(h, tag)
    if (main && stripTags(main).trim().length > 400) {
      h = main
      break
    }
  }
  const text = decodeHtml(
    stripTags(
      h
        .replace(/<h[1-6]\b[^<>]*>/gi, '\n\n## ')
        .replace(/<li\b[^<>]*>/gi, '\n- ')
        .replace(/<(br|hr)\b[^<>]*>/gi, '\n')
        .replace(/<\/(p|div|section|tr|h[1-6]|ul|ol|table|blockquote)>/gi, '\n')
        .replace(/<\/t[dh]>/gi, ' | '),
    ),
  )
    .replace(/[ \t\f\v\r]+/g, ' ')
    .replace(/ ?\n ?/g, '\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim()
  return { title, text }
}

/** 分批做，一批里同时做。对方通常限制同时来的请求数 */
export async function inBatches<T, R>(list: T[], size: number, f: (v: T) => Promise<R>): Promise<R[]> {
  const out: R[] = []
  for (let i = 0; i < list.length; i += size) out.push(...(await Promise.all(list.slice(i, i + size).map(f))))
  return out
}

/** AI 真的能看的图片格式。SVG、HEIC 这些当普通附件，不然对方会拒绝整次请求 */
export const isPicture = (mime: string) => /^image\/(jpeg|png|webp|gif)$/.test(mime)
/** 看文件开头认图片格式，不信扩展名：把 WebP 存成 .jpg 的很常见 */
export function sniff(b: Buffer): string | undefined {
  if (b[0] === 0xff && b[1] === 0xd8 && b[2] === 0xff) return 'image/jpeg'
  if (b.toString('latin1', 0, 8) === '\x89PNG\r\n\x1a\n') return 'image/png'
  if (/^GIF8[79]a$/.test(b.toString('latin1', 0, 6))) return 'image/gif'
  if (b.toString('latin1', 0, 4) === 'RIFF' && b.toString('latin1', 8, 12) === 'WEBP') return 'image/webp'
}
