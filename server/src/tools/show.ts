import { hideSource } from '../agent/engine.ts'
import { covers, videoId } from '../agent/links.ts'
import { dropShot } from '../agent/shots.ts'
import { t, type ToolDef } from '../agent/tool.ts'
import { CATALOG, handoffUrl } from '../catalog.ts'
import { room } from '../agent/wording.ts'
import { Friendly, hub, uid } from '../hub.ts'
import { L } from '../lang.ts'
import type { LinkItem } from '../protocol.ts'
import { oneLine } from '../util.ts'
import { LETTERS, opened, pageHost } from './web.ts'

const apps = CATALOG.filter((c) => c.route === 'handoff')

/**
 * 邮件、通知里的链接，点一下可能就是「确认」「退订」，不替你去打开。只有上网查到的才去找封面。
 * 它在浏览器里看的也可能是网页版邮箱，所以那里来的只认同一个网站自己的链接，而且不是邮箱和聊天
 */
const hostOf = (u: string) => (URL.canParse(u) ? new URL(u).hostname.replace(/^(www|m)\./, '') : '')
const fromWeb = (url: string) =>
  !!videoId(url) ||
  opened.has(url) ||
  hub.db.messages.all().some(({ msg: m }) => {
    if (m.role !== 'tool' || !m.content.includes(url)) return false
    if (/^web_/.test(m.name)) return true
    const page = /^browser_/.test(m.name) ? pageHost(m.content).replace(/^m\./, '') : ''
    return !!page && page === hostOf(url) && !LETTERS.test(page)
  })

export const showTools: ToolDef[] = [
  {
    name: 'show_choices',
    description: '在对话里显示几个选项让用户点，例如几家店、几个时间、几个方案。会等用户选完，结果里有选了哪个。调用前先说一句话。选项里的事实要来自查到的结果。',
    parameters: t.obj(
      {
        title: t.str('标题，例如「选一家店」'),
        options: t.list(t.obj({ title: t.str('名字'), meta: t.list(t.str('一条短信息'), '1 到 3 条短信息，例如 ["约 20 分钟", "4.9 分"]'), tag: t.str('可选，最突出的优点，2 到 5 个字，例如「最快」') }, ['title']), '2 到 6 个选项'),
      },
      ['title', 'options'],
    ),
    kind: 'ui',
    free: '只显示选项，由你选',
    run(a, c) {
      if (a.options.length < 2) throw new Friendly('至少要有两个选项。')
      return c.hold({ type: 'choices', title: a.title, options: a.options.slice(0, 8).map((o: any) => ({ id: uid('o'), title: o.title, meta: o.meta ?? [], ...(o.tag ? { tag: o.tag } : {}) })) })
    },
  },
  {
    name: 'show_links',
    description: '把推荐的东西显示成带封面的卡片，用户点一下就打开：视频、文章、餐厅、酒店、商品、景点。推荐了两样以上、每样都有自己的网址时用。封面会自己找，不用管。网址只能用查到的那一个（搜索结果里的，或者 browser_read 的 links 拿到的），不能自己拼，也不要放搜索页。不等用户选；要用户选了才能往下做的，用 show_choices。',
    parameters: t.obj(
      {
        title: t.str('可选，几个字的标题，例如「攒宝石的视频」'),
        items: t.list(
          t.obj(
            {
              title: t.str('名字'),
              url: t.str('它自己那一页的完整网址'),
              note: t.str('一句短的，说选它的理由或最要紧的信息，例如「5:54，2 天前」「4.6 分，走路 8 分钟」'),
              price: t.str('可选，连货币一起写，例如「฿1,290」。只写查到的'),
              tag: t.str('可选，最突出的一点，2 到 5 个字，例如「最快」。最多给一两样'),
            },
            ['title', 'url'],
          ),
          '1 到 8 样，最推荐的放最前',
        ),
      },
      ['items'],
    ),
    kind: 'ui',
    free: '只显示链接，由你点开',
    label: () => L('找封面', 'Find cover images'),
    async run(a, c) {
      const asked = (a.items as any[]).slice(0, 8)
      const good: LinkItem[] = []
      const bad: string[] = []
      for (const i of asked) {
        const u = /^https?:\/\//.test(i.url) && URL.canParse(i.url) ? new URL(i.url) : undefined
        // 它自己编的网址点开是空的，还可能把你的信息带出去
        if (!u || u.username || !(hub.demo || c.seen(i.url) || opened.has(i.url))) bad.push(oneLine(i.title, 40))
        else if (!good.some((g) => g.url === i.url))
          good.push({
            id: uid('l'),
            title: oneLine(i.title, 120),
            url: i.url,
            site: u.hostname.replace(/^(www|m)\./, ''),
            ...(i.note ? { note: oneLine(i.note, 80) } : {}),
            ...(i.price ? { price: oneLine(i.price, 24) } : {}),
            ...(i.tag ? { tag: oneLine(i.tag, room(10)) } : {}),
            ...(videoId(i.url) ? { video: true } : {}),
          })
      }
      const why = bad.length ? `这几样的网址没有查到过，没有放上去：${bad.join('、')}。先搜到它们自己的网址再放，或者不提。` : ''
      if (!good.length) throw new Friendly(why || '没有能显示的。')
      const late = await covers(good, (url) => !hub.demo && fromWeb(url), c.signal)
      if (c.signal.aborted) {
        for (const g of good) if (g.image) dropShot(g.image, 0)
        return '用户按了停止。'
      }
      for (const g of good) hideSource(g.url)
      late(c.show({ type: 'links', ...(a.title ? { title: oneLine(a.title, 40) } : {}), items: good.map((g) => ({ ...g })) }))
      return `卡片已经显示：${good.map((g) => g.title).join('、')}。用户看得到名字、说明和价格，接下来只说结论和怎么选，不要再列一遍。${why}`
    },
  },
  {
    name: 'show_basket',
    description: '显示一张清单，每样东西带价格和数量，用户可以加减，点确认后结果里有最终清单和总价。只在知道真实价格时用，价格不能编。',
    parameters: t.obj(
      {
        title: t.str('店名或清单名'),
        currency: t.str('货币符号，例如 ¥、฿、$'),
        items: t.list(t.obj({ name: t.str('名字'), price: t.num('单价'), qty: t.num('数量，可以是 0 表示可选'), note: t.str('可选，补充说明') }, ['name', 'price', 'qty']), '东西'),
        fee: t.num('配送费等，没有就填 0'),
        confirm: t.str('确认按钮上的字，例如「就买这些」'),
      },
      ['title', 'currency', 'items'],
    ),
    kind: 'ui',
    free: '只显示清单，由你确认',
    run(a, c) {
      if (!a.items.length) throw new Friendly('清单是空的。')
      return c.hold({ type: 'basket', title: a.title, currency: a.currency, items: a.items.slice(0, 30).map((i: any) => ({ id: uid('b'), name: i.name, price: Math.max(0, i.price), qty: Math.max(0, Math.round(i.qty)), ...(i.note ? { note: i.note } : {}) })), fee: Math.max(0, a.fee ?? 0), confirm: a.confirm || L('就这些', 'That’s all'), status: 'editing' })
    },
  },
  {
    name: 'hand_off',
    description: '显示一个按钮，点了就打开对应的 App，由用户在那里完成最后一步（下单、付款、叫车、发消息）。这些 App 没有开放接口，只能这样办。',
    parameters: t.obj(
      {
        app: t.str('哪个 App', { enum: apps.map((c) => c.id) }),
        title: t.str('要做的事，例如「去 Grab 下单 · 海边便利店」'),
        note: t.str('一句话说明用户到了那里要做什么'),
        query: t.str('要搜索的词，或要发送的消息内容'),
        to: t.str('目的地地址，或 WhatsApp 收件人的带区号号码'),
      },
      ['app', 'title', 'note'],
    ),
    kind: 'ui',
    free: '只显示按钮，由你点开',
    run(a, c) {
      const e = hub.entry(a.app)!
      c.show({ type: 'handoff', connectorId: a.app, title: a.title, note: a.note, button: L(`打开 ${e.name}`, `Open ${e.name}`), ...handoffUrl(a.app, a.query, a.to, hub.prefs.timezone) })
      return `按钮已经显示在对话里。${e.cannot ?? ''}`
    },
  },
  {
    name: 'connect_service',
    description: '用户明确说要连接某个服务时用。平时办事不需要它，直接调用要用的工具就行。telegram 只是让用户在 Telegram 里和你说话，看不到用户和别人的聊天；要看、要回别人的消息，用浏览器打开 https://web.telegram.org/。',
    parameters: t.obj({ service: t.str('服务编号', { enum: CATALOG.filter((c) => c.route !== 'handoff').map((c) => c.id) }) }, ['service']),
    connectors: (a) => [a.service],
    kind: 'ui',
    free: '只弹出连接卡片，由你连',
    then: (a) => L(`用上 ${hub.entry(a.service)?.name}`, `use ${hub.entry(a.service)?.name}`),
    run: (a) => {
      const c = hub.connector(a.service)!
      return `${c.name} 已经连上了${c.account ? `（${c.account}）` : ''}。能做的事：${c.can.join('；')}。`
    },
  },
]
