import { addSource } from '../agent/engine.ts'
import { toText } from '../agent/files.ts'
import { covered } from '../agent/pass.ts'
import { addressy, remembered } from '../agent/risk.ts'
import { shared, wholeSite } from '../agent/codes.ts'
import { t, type Approval, type Ctx, type ToolDef } from '../agent/tool.ts'
import { ai } from '../ai/index.ts'
import { demoSearch } from '../connectors/demo.ts'
import { Friendly, hub } from '../hub.ts'
import { L } from '../lang.ts'
import { clip, fetchPublic, htmlToText, isoDay } from '../util.ts'

interface Hit {
  title: string
  url: string
  site: string
  text: string
  date?: string
}
const site = (u: string) => {
  try {
    return new URL(u).hostname.replace(/^www\./, '')
  } catch {
    return ''
  }
}

const DEEPSEEK = process.env.DEEPSEEK_TOOLS_URL || 'https://api.deepseek.com/v1/tools'
const TAVILY = process.env.TAVILY_URL || 'https://api.tavily.com'
/** 有几个搜索服务就依次试；都不行时，教它用自己的浏览器搜 */
async function search(query: string, count: number, signal: AbortSignal): Promise<Hit[]> {
  if (hub.demo) return demoSearch(query)
  const post = async (url: string, key: string, body: object) => {
    const r = await fetch(url, { method: 'POST', headers: { authorization: `Bearer ${key}`, 'content-type': 'application/json' }, body: JSON.stringify(body), signal: AbortSignal.any([signal, AbortSignal.timeout(25_000)]) })
    if (r.status === 402) throw new Friendly('搜索服务的余额不足。')
    if (!r.ok) throw new Friendly(`搜索服务返回 ${r.status}。`)
    return (await r.json()) as { results?: any[] }
  }
  const key = ai.deepseekKey()
  const tavily = process.env.TAVILY_API_KEY
  const ways = [
    ...(key
      ? [async () => ((await post(DEEPSEEK + '/search', key, { query, count, need_content: false })).results ?? []).map((x) => ({ title: x.title, url: x.url, site: x.site_name || site(x.url), text: x.summary || x.snippet || '', date: x.date }))]
      : []),
    ...(tavily ? [async () => ((await post(TAVILY + '/search', tavily, { query, max_results: count })).results ?? []).map((x) => ({ title: x.title, url: x.url, site: site(x.url), text: x.content ?? '' }))] : []),
  ]
  let why = '还没有搜索服务。'
  for (const way of ways) {
    try {
      return await way()
    } catch (e) {
      if (signal.aborted) throw e
      why = e instanceof Friendly ? e.message : '搜索服务连不上。'
    }
  }
  throw new Friendly(`${why}改用浏览器搜：browser_open 打开 https://www.bing.com/search?q=${encodeURIComponent(query)} ，看搜到的结果。${ways.length ? '' : '顺便告诉用户：在设置的 AI 里填一个 DeepSeek 密钥，搜索会快很多（聊天可以继续用现在的模型）。'}`)
}

const WMO: Record<number, string> = { 0: '晴', 1: '大致晴', 2: '多云', 3: '阴', 45: '雾', 48: '雾凇', 51: '毛毛雨', 53: '毛毛雨', 55: '毛毛雨', 56: '冻毛毛雨', 57: '冻毛毛雨', 61: '小雨', 63: '中雨', 65: '大雨', 66: '冻雨', 67: '冻雨', 71: '小雪', 73: '中雪', 75: '大雪', 77: '雪粒', 80: '小阵雨', 81: '阵雨', 82: '大阵雨', 85: '阵雪', 86: '大阵雪', 95: '雷雨', 96: '雷雨伴冰雹', 99: '雷雨伴冰雹' }

/** 已经打开过的，再打开一次不会多带出去什么，不用再问 */
export const opened = new Set<string>()

/** 你同意过的网站，记成「以后不用问」，在设置里能收回 */
const siteKey = (host: string) => 'site:' + wholeSite(host)
export const siteGrant = (host: string) => ({ key: siteKey(host), label: L(`打开 ${wholeSite(host)} 的所有网页`, `Open any page on ${wholeSite(host)}`) })

/**
 * 打开这个网页要不要先问。按网站问，不按网页问：同意过 example.com，它的所有子域名和网页以后都不问。
 * Auto 平常不问。只有一种例外：看过外面的内容以后，它拼出来的网址里带着你的私事，可能是网页在骗它把信息带出去
 */
export function openCheck(url: string, c: Ctx): Approval | undefined {
  if (covered(url)) return
  const mode = hub.prefs.mode
  if (mode === 'full' || mode === 'open' || !URL.canParse(url)) return
  const host = new URL(url).hostname
  if (hub.allowed(siteKey(host))) return
  if (mode === 'auto' && !(c.outside && carries(url, c))) return
  const site = wholeSite(host)
  return {
    title: L(`打开 ${site}？`, `Open ${site}?`),
    rows: [{ label: L('网址', 'Address'), value: url }, ...(mode === 'auto' ? [{ label: L('注意', 'Note'), value: L('网址里像是带着你的信息', 'The address seems to contain your information') }] : []), { label: L('同意以后', 'Once approved'), value: L(`${site} 和它的子域名都不再问`, `No more questions for ${site} and its subdomains`) }],
    confirm: L('同意', 'Approve'),
    done: L(`可以打开 ${site}`, `Allowed ${site}`),
    grant: siteGrant(host),
  }
}
/** 选了「每次都问」：跳到别的网站也要先问 */
export const sameSite = (from: string) => (to: URL) => {
  if (hub.prefs.mode === 'ask' && wholeSite(to.hostname) !== wholeSite(new URL(from).hostname) && !hub.allowed(siteGrant(to.hostname).key)) throw new Friendly(L(`它跳到了另一个网站：${to.href.slice(0, 500)} 。要看就直接打开那个网址，系统会先问用户。`, `It redirected to another site: ${to.href.slice(0, 500)} . Open that address directly to see it, and you’ll be asked first.`))
}
/** 这些工具看到的是你自己的东西 */
const MINE = /^(mail|calendar|drive|pc|home|library|search_history|service|made)_?/
/** 网页版的邮箱和聊天 */
export const LETTERS = /(^|\.)(mail|outlook|webmail|messenger|whatsapp|telegram|discord|slack)\.|(^|\.)(gmail|hotmail|live)\.com$/i
/** 浏览器里看的那一页是哪个网站 */
export const pageHost = (content: string) => site(/^网址：(\S+)/m.exec(content)?.[1] ?? '')
/** 它自己拼的网址里，有没有你的私事：记得的事、邮件地址、从你的邮件和文件里抄来的字、一长串看不懂的 */
function carries(url: string, c: Ctx): boolean {
  if (opened.has(url) || c.seen(url)) return false
  const u = new URL(url)
  if (url.length < 600 && (SEARCH.test(url) || siteSearch(url))) return false
  // 大网站自己的网页，骗子收不到
  const jumps = [...u.searchParams].some((x) => /https?:|\/\/|^[\w.-]+\.[a-z]{2,}(\/|$)/i.test(x[1]))
  if (known(u.hostname) && !shared(u.hostname) && !u.username && !jumps) return false
  const open = (s: string) => {
    try {
      return decodeURIComponent(s.replace(/\+/g, ' '))
    } catch {
      return s
    }
  }
  const values = [...[...u.searchParams].map((x) => x[1]), open(u.hash.slice(1)), u.username, u.password].filter(Boolean)
  const parts = [...values, ...u.pathname.split('/').map(open), u.hostname.slice(0, -wholeSite(u.hostname).length)].filter(Boolean)
  if (parts.some((p) => /@[\w-]+\.\w/.test(p) || /[A-Za-z0-9+/_=]{48,}/.test(p) || remembered(p))) return true
  if (values.some((v) => v.length > 150) || (jumps && known(u.hostname))) return true
  // 换个写法带出去的也算
  for (const p of [...parts]) for (const x of [Buffer.from(p, 'base64url').toString('utf8'), /^([0-9a-f]{2}){5,}$/i.test(p) ? Buffer.from(p, 'hex').toString('utf8') : '']) if (p.length >= 8 && x && !/[\ufffd\p{Cc}]/u.test(x)) parts.push(x), values.push(x)
  if (parts.some((p) => /@[\w-]+\.\w/.test(p) || remembered(p))) return true
  const flat = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')
  // 你自己说过的号码：电话、证件、订单号。日期不算，每句话前面系统也加了日期
  const nums = (x: string) => x.replace(/(?<!\d)(19|20)\d\d([-/.年]\d{1,2}[-/.月]\d{1,2}|(0\d|1[0-2])([0-2]\d|3[01]))(?!\d)|\d{1,2}:\d{2}/g, ',').replace(/(?<=\d)[\s()-]+(?=\d)/g, '').match(/\d{8,}/g) ?? []
  const all = hub.db.messages.all()
  const said = all.flatMap(({ msg: m }) => (m.role === 'user' ? [m.content.replace(/^\[[^\]]*\]/, '')] : []))
  const digits = said.flatMap(nums)
  if (parts.flatMap(nums).some((d) => digits.some((x) => x.slice(-8) === d.slice(-8)))) return true
  // 附件里的也是你的东西
  const mine = all.flatMap(({ msg: m, tainted }) => ((m.role === 'user' && tainted) || (m.role === 'tool' && (MINE.test(m.name) || (/^browser_/.test(m.name) && LETTERS.test(pageHost(m.content))))) ? [flat(m.content)] : []))
  const spoken = said.map(flat)
  return parts.some((p) => {
    const f = flat(p)
    if (addressy(p) && f.length >= 6 && [...mine, ...spoken].some((m) => m.includes(f))) return true
    // 一两个平常的词谁那里都有（windows、bangkok），够长、或者带着一串数字的才像是抄来的
    const long = f.length >= (/\p{sc=Han}/u.test(f) ? 6 : /\d{4}/.test(f) ? 8 : 14)
    return long && mine.some((m) => m.includes(f))
  })
}
const SEARCH = /^https:\/\/(www\.)?(bing\.com|google\.com|duckduckgo\.com|baidu\.com)\/(search|s)?\?(q|wd)=[^&#]*$/
/** 大网站自己的搜索页，例如 youtube.com/results?search_query=…：只许一个搜索词，别的参数可能会跳走 */
function siteSearch(url: string): boolean {
  let u: URL
  try {
    u = new URL(url)
  } catch {
    return false
  }
  const [q, ...more] = [...u.searchParams]
  return u.protocol === 'https:' && !u.username && !u.port && !u.hash && known(u.hostname) && !!q && !more.length && /^(q|wd|k|query|search|search_query|keyword|kw|text)$/.test(q[0]) && !/https?:|\/\/|%2f%2f/i.test(q[1]) && /^\/(s|search|results|find|all|catalog|w\/index\.php|maps\/search)?\/?$/.test(u.pathname)
}
/** 大家都知道的网站。别人的陷阱网站不会在里面 */
const KNOWN = 'google.com bing.com duckduckgo.com telegram.org whatsapp.com youtube.com facebook.com instagram.com x.com twitter.com linkedin.com reddit.com github.com microsoft.com live.com office.com apple.com icloud.com amazon.com amazon.co.jp ebay.com netflix.com spotify.com wikipedia.org booking.com agoda.com airbnb.com trip.com ctrip.com expedia.com skyscanner.com 12306.cn railway.co.th thairailwayticket.com 12go.asia airasia.com grab.com uber.com foodpanda.co.th line.me shopee.co.th lazada.co.th lazada.com taobao.com tmall.com jd.com pinduoduo.com meituan.com dianping.com ele.me baidu.com bilibili.com weibo.com zhihu.com xiaohongshu.com douyin.com qq.com weixin.qq.com 163.com alipay.com notion.so notion.com figma.com canva.com dropbox.com discord.com slack.com zoom.us'.split(' ')
const known = (host: string) => KNOWN.some((k) => host === k || host.endsWith('.' + k))

export const webTools: ToolDef[] = [
  {
    name: 'web_search',
    description: '上网搜索。查新闻、价格、营业时间、附近的店、任何你不确定或会变的事都用它。可以同时搜几次。',
    parameters: t.obj({ query: t.str('搜索词，写具体，需要时带上城市和年份'), count: t.num('要几条，默认 6') }, ['query']),
    kind: 'read',
    outside: true,
    label: (a) => L(`搜「${a.query}」`, `Search for “${a.query}”`),
    async run(a, c) {
      const hits = await search(a.query, Math.min(Math.max(a.count ?? 6, 1), 15), c.signal)
      if (!hits.length) return '没有搜到。'
      if (!c.side) for (const h of hits.slice(0, 4)) addSource({ title: h.title, url: h.url, site: h.site })
      return hits.map((h, i) => `${i + 1}. ${h.title}（${h.site}${h.date ? '，' + h.date : ''}）\n${h.url}\n${clip(h.text, 700)}`).join('\n\n')
    },
  },
  {
    name: 'web_read',
    description: '打开一个网页或在线 PDF，读里面的文字。用户发来链接，或搜索结果的摘要不够时用。',
    parameters: t.obj({ url: t.str('完整网址') }, ['url']),
    kind: 'read',
    outside: true,
    label: (a) => L(`读 ${site(a.url) || '网页'}`, `Read ${site(a.url) || 'a web page'}`),
    approve: (a, c) => openCheck(a.url, c),
    async run(a, c) {
      if (hub.demo) return '（演示模式不会真的上网。）'
      if (c.side && !c.seen(a.url)) throw new Friendly('后台检查时只能打开搜到的网址，不能打开自己拼的。先用 web_search。')
      if (!c.side) opened.add(a.url)
      let p
      try {
        p = await fetchPublic(a.url, c.signal, undefined, sameSite(a.url))
      } catch (e) {
        if (e instanceof Friendly) throw e
        throw new Friendly(L('打不开这个网页：', 'Couldn’t open that page: ') + String((e as Error).message).slice(0, 120))
      }
      if (p.status >= 400) throw new Friendly(L(`这个网页打不开（${p.status}）。换一个来源。`, `That page doesn’t open (${p.status}). Try another source.`))
      let title = ''
      let text: string
      if (/html/.test(p.type) || /^\s*<(!doctype|html)/i.test(p.body.toString('utf8', 0, 200))) {
        const charset = /charset=["']?([\w-]+)/i.exec(p.type + p.body.toString('latin1', 0, 2000))?.[1] ?? 'utf-8'
        let html: string
        try {
          html = new TextDecoder(charset).decode(p.body)
        } catch {
          html = p.body.toString('utf8')
        }
        ;({ title, text } = htmlToText(html))
      } else text = await toText(p.body, p.type, new URL(p.url).pathname)
      if (!c.side) addSource({ title: title || site(p.url), url: p.url, site: site(p.url), read: true })
      return text ? `标题：${title}\n\n${clip(text, 24_000)}` : '网页上没有能读的文字，可能要登录或用浏览器才能看。'
    },
  },
  {
    name: 'weather',
    description: '查某个地方现在和未来几天的天气。',
    parameters: t.obj({ place: t.str('城市或地名，例如「厦门」「上海」'), days: t.num('几天，默认 3，最多 10') }, ['place']),
    kind: 'read',
    label: (a) => L(`看${a.place}的天气`, `Check the weather in ${a.place}`),
    async run(a, c) {
      if (hub.demo) return `${a.place}：今天 24～30°，多云，不下雨，傍晚风有点大。明天 24～31°，晴。（演示数据）`
      const get = async (u: string) => {
        const r = await fetch(u, { signal: AbortSignal.any([c.signal, AbortSignal.timeout(15_000)]) }).catch(() => undefined)
        if (!r?.ok) throw new Friendly('天气服务现在打不开，用 web_search 查。')
        return r.json() as Promise<any>
      }
      const g = await get('https://geocoding-api.open-meteo.com/v1/search?' + new URLSearchParams({ name: a.place, count: '1', language: L('zh', 'en') }))
      const p = g.results?.[0]
      if (!p) throw new Friendly(`没找到「${a.place}」这个地方，换个写法，或者用 web_search 查。`)
      const days = Math.min(Math.max(Math.round(a.days ?? 3), 1), 10)
      const w = await get(
        'https://api.open-meteo.com/v1/forecast?' +
          new URLSearchParams({ latitude: p.latitude, longitude: p.longitude, timezone: 'auto', forecast_days: String(days), current: 'temperature_2m,apparent_temperature,weather_code,wind_speed_10m,relative_humidity_2m', daily: 'weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,precipitation_sum,wind_speed_10m_max,sunrise,sunset' }),
      )
      const d = w.daily
      return [
        `${p.name}（${[p.admin1, p.country].filter(Boolean).join('，')}），今天是 ${isoDay(Date.now())}`,
        `现在 ${w.current.temperature_2m}°，体感 ${w.current.apparent_temperature}°，${WMO[w.current.weather_code] ?? ''}，湿度 ${w.current.relative_humidity_2m}%，风速 ${w.current.wind_speed_10m} km/h`,
        ...d.time.map((day: string, i: number) => `${day} ${WMO[d.weather_code[i]] ?? ''} ${d.temperature_2m_min[i]}～${d.temperature_2m_max[i]}°，下雨概率 ${d.precipitation_probability_max[i]}%，雨量 ${d.precipitation_sum[i]} mm，最大风速 ${d.wind_speed_10m_max[i]} km/h，日出 ${d.sunrise[i].slice(11)}，日落 ${d.sunset[i].slice(11)}`),
      ].join('\n')
    },
  },
]
