import { getMeta, setMeta } from '../db.ts'
import { Friendly } from '../hub.ts'
import { L, lang } from '../lang.ts'
import { DAY, dayStart, HOUR, MIN } from '../util.ts'
import type { Device } from './home.ts'
import { type CalendarApi, type CalendarEvent, guardMail, type Mail, type MailApi } from './types.ts'

/** 演示模式的假数据。界面上一直写着「演示模式」，不会和真的混在一起 */

/** 换了语言就是另一本日历 */
const book = () => 'demo:calendar' + (lang() === 'en' ? ':en' : '')
function events(): CalendarEvent[] {
  const saved = getMeta<CalendarEvent[]>(book(), [])
  if (saved.some((e) => e.start > Date.now())) return saved
  const d = dayStart(Date.now(), 1)
  const fresh: CalendarEvent[] = [
    { id: 'd1', title: L('和设计师过方案', 'Design review'), start: d + 10 * HOUR, end: d + 11 * HOUR + 15 * MIN, location: L('线上', 'Online') },
    { id: 'd2', title: L('牙医', 'Dentist'), start: d + 11 * HOUR, end: d + 11 * HOUR + 40 * MIN, location: L('微笑牙科，过去要 25 分钟', 'Bright Smile Dental, 25 minutes away') },
    { id: 'd3', title: L('和朋友吃饭', 'Dinner with Maya'), start: d + 19 * HOUR, end: d + 21 * HOUR, location: L('海边', 'Pier 9') },
    { id: 'd4', title: L('交季度总结', 'Quarterly summary is due'), start: d + DAY + 9 * HOUR, end: d + DAY + 10 * HOUR },
  ]
  setMeta(book(), fresh)
  return fresh
}
const one = (id: string) => {
  const e = events().find((e) => e.id === id)
  if (!e) throw new Friendly(L('没有找到这个日程。', 'That event is gone.'), 'gone')
  return e
}
export const demoCalendar: CalendarApi = {
  list: async (from, to, q) => ({ events: events().filter((e) => e.end > from && e.start < to && (!q || e.title.includes(q))).sort((a, b) => a.start - b.start), failed: [], read: ['primary'] }),
  get: async (id) => one(id),
  async create(e) {
    const v = { ...e, id: 'd' + Date.now() }
    setMeta(book(), [...events(), v])
    return v
  },
  async update(id, p) {
    const v = { ...one(id), ...p }
    setMeta(book(), events().map((e) => (e.id === id ? v : e)))
    return v
  },
  async remove(id) {
    one(id)
    setMeta(book(), events().filter((e) => e.id !== id))
  },
}

const mails = (): Mail[] =>
  [
    { id: 'm1', from: L('房东 <landlord@example.com>', 'Landlord <landlord@example.com>'), subject: L('周四修空调', 'Air conditioner on Thursday'), at: Date.now() - 2 * HOUR, unread: true, body: L('你好，空调师傅周四上午 9 点到 11 点过来，你在家吗？', 'Hi, the air conditioner gets fixed on Thursday between 9 and 11. Are you home?'), files: [] },
    { id: 'm2', from: L('微笑牙科 <hello@example.com>', 'Bright Smile Dental <hello@example.com>'), subject: L('预约提醒', 'Your appointment'), at: Date.now() - 5 * HOUR, unread: true, body: L('您明天 11:00 有一次洁牙预约。需要改时间请致电 +1 202 555 0118。', 'You have a cleaning tomorrow at 11:00. To change it, call +1 202 555 0118.'), files: [] },
    { id: 'm3', from: L('某网站 <noreply@example.com>', 'Some site <noreply@example.com>'), subject: L('你的登录验证码', 'Your sign-in code'), at: Date.now() - 6 * HOUR, unread: false, body: L('验证码 482913，5 分钟内有效。', 'Your code is 482913. It works for 5 minutes.'), files: [] },
    { id: 'm4', from: L('阿明 <ming@example.com>', 'Sam <sam@example.com>'), subject: L('周末去爬山吗', 'Hiking this weekend?'), at: Date.now() - 26 * HOUR, unread: false, body: L('周六早上 6 点出发，来的话回我一声。', 'We leave on Saturday at 6. Tell me if you’re coming.'), files: [L('路线.pdf', 'Route.pdf')] },
  ].map((m) => guardMail({ ...m, to: L('你', 'you'), snippet: m.body.slice(0, 60) }))
export const demoMail: MailApi = {
  search: async ({ query, from, unread, limit = 10 }) => mails().filter((m) => (!unread || m.unread) && (!from || m.from.toLowerCase().includes(from.toLowerCase())) && (!query || (m.from + m.subject + m.body).includes(query))).slice(0, limit),
  async read(id) {
    const m = mails().find((m) => m.id === id)
    if (!m) throw new Friendly(L('没有找到这封邮件。', 'That email is gone.'), 'gone')
    return m
  },
  send: async () => {},
}

export const demoDrive = '[f1] 搬家清单，昨天 21:10 改过\n[f2] 2027 年预算表，12 月 20 日 改过（演示数据）'
export const demoDevices = (): Device[] => [
  { id: 'light.living_room', name: L('客厅灯', 'Living room light'), state: '开着', detail: '亮度 80%' },
  { id: 'climate.bedroom', name: L('卧室空调', 'Bedroom air conditioner'), state: '关着', detail: '现在 28°，设定 26°' },
  { id: 'lock.front_door', name: L('大门', 'Front door'), state: '锁着', detail: '' },
]
export const demoService = (id: string) => `- search(query: string)：搜索内容\n- create_page(title: string, content?: string) [会改动]：新建一页\n（${id} 的演示功能）`

export const demoSearch = (q: string) =>
  /店|吃|外卖|食|超市|饮料|餐|shop|food|deliver/i.test(q)
    ? [
        { title: L('附近 24 小时便利店（演示）', 'Open now near you (demo)'), url: 'https://example.com/shops', site: 'example.com', text: '海边便利店，约 20 分钟送到，4.9 分，24 小时营业；鲜市超市，约 30 分钟，4.9 分；大仓量贩，约 45 分钟，4.8 分。' },
        { title: L('海边便利店价目（演示）', 'Corner Store prices (demo)'), url: 'https://example.com/prices', site: 'example.com', text: '无糖冰咖啡 ¥9，气泡水 ¥5，海苔薯片 ¥12，芒果干 ¥19，配送费 ¥4。' },
      ]
    : [{ title: L(`关于「${q}」（演示）`, `About “${q}” (demo)`), url: 'https://example.com/', site: 'example.com', text: '这是演示用的搜索结果，不是真的。' }]
