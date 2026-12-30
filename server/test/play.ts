/**
 * 不花钱试浏览器：真的服务器、真的 Chrome、假的 AI、假的网站。给两端界面试手用。
 *   node test/play.ts 8790      令牌是 uitest
 * 对它说：「登录」（邮箱随便，密码 right，验证码 123456）、「验证」（六个格子，随便填）、「下单」（会弹确认）、「逛逛」（普通网页，能滚动、有下拉框和确认框）、「去东京」（列计划，做到第二步停下来等你选，再说「第一家」就办完）
 */
import { boot, env, fakeAI } from './helpers.ts'
import { fakeSite } from './site.ts'

const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k', AGENT_TOKEN: 'uitest' })
const { allowed } = await import('../src/browser/guard.ts')
const { browser } = await import('../src/browser/index.ts')
const site = await fakeSite()
const port = new URL(site.url).port
allowed.add(`127.0.0.1:${port}`).add(`localhost:${port}`)
const open = (path: string, goal: string) => ({ calls: [['browser_open', { url: site.url + path, goal }]] as [string, object][] })
ai.queue.shift = () => (body: any) => {
  const m = body.messages.at(-1)
  const s = String(m.content)
  const goal = () => /\[(g\w{5,})\]/.exec(JSON.stringify(body.messages))?.[1]
  const plan = (...steps: object[]) => ({ calls: [['plan_update', { goal: goal(), steps }]] as [string, object][] })
  if (m.role === 'tool') {
    if (/点了开始/.test(s)) return plan({ id: 's1', state: 'done', note: '亚航 9,200 泰铢，上午 10:40 飞' }, { id: 's2', state: 'waiting', you: true, note: '3 家都在新宿，选一家' })
    if (/全部办完/.test(s)) return { text: '都**办好了**。' }
    if (/^记下了/.test(s)) return { text: '机票查好了，酒店等你选。' }
    if (/标题：登录/.test(s) && !/^用户/.test(s)) return { calls: [['browser_ask', { kind: 'login', what: '登录小店' }]] }
    const buy = /\[(\w+) 提交订单\]/.exec(s)
    if (buy) return { calls: [['browser_act', { steps: [{ do: 'click', ref: buy[1] }] }]] }
    return { text: /欢迎回来/.test(s) ? '订单 **A-1024** **明天**送到。' : /下单成功/.test(s) ? '**下好了**，฿190。' : '看好了。', slow: 20 }
  }
  if (s.includes('去东京') && !s.includes('手上的目标')) return { text: '先列个计划。', calls: [['plan_create', { title: '1 月去东京 5 天', aim: '4 万泰铢以内', steps: ['查机票', '选酒店', '排行程'] }]] }
  if (s.includes('第一家')) return plan({ id: 's2', state: 'done', note: '新宿那家' }, { id: 's3', state: 'done' })
  if (s.includes('登录')) return open('/signin', '查订单')
  if (s.includes('验证')) return open('/six', '验证手机')
  if (s.includes('下单')) return open('/order', '下单')
  if (s.includes('逛')) return open('/', '看看小店')
  return { text: '好。' }
}
const s = await boot()
const want = Number(process.argv[2] || 8790)
s.server.close()
s.server.listen(want, '127.0.0.1', () => console.log(`http://127.0.0.1:${want} 令牌 uitest`))
s.server.ref()
for (const sig of ['SIGINT', 'SIGTERM'] as const) process.on(sig, () => void browser.close().finally(() => process.exit(0)))
