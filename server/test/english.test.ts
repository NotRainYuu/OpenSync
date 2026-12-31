import assert from 'node:assert/strict'
import { after, before, test } from 'node:test'
import { hostname } from 'node:os'
import type { State } from '../src/protocol.ts'
import { boot, env } from './helpers.ts'

env()
let s: Awaited<ReturnType<typeof boot>>
before(async () => {
  s = await boot()
  assert.equal((await s.api('PATCH', '/v1/prefs', { lang: 'en' })).lang, 'en')
})
// 和别的测试放在一个进程里跑时，不把英文留给它们
after(async () => (await import('../src/lang.ts')).setLang('zh'))

/** 汉字，还有中文的标点 */
const HAN = /[\u3000-\u303f\u3400-\u9fff\uff00-\uffef]/
/** 哪几处还有中文 */
function left(v: unknown, at = ''): string[] {
  if (typeof v === 'string') return HAN.test(v) ? [`${at}: ${v}`] : []
  return v && typeof v === 'object' ? Object.entries(v).flatMap(([k, x]) => left(x, `${at}.${k}`)) : []
}
const english = (v: unknown, what = '') => assert.deepEqual(left(v, what), [])
const page = async (path: string, init?: RequestInit) => {
  const html = await (await fetch(s.url + path, init)).text()
  assert.match(html, /<html lang="en">/)
  english(html, path)
  return html
}
/** 电脑连上来，它才说得出「让它自己连」会做什么 */
async function withPc(name: string, f: () => Promise<void>) {
  const stop = new AbortController()
  await fetch(s.url + '/v1/pc/jobs?' + new URLSearchParams({ name, allow: '1' }), { headers: { authorization: 'Bearer test-token' }, signal: stop.signal })
  s.hub.setLink('pc', { status: 'on', granted: ['read', 'write', 'run'] })
  await f()
  s.hub.setLink('pc', { status: 'off', granted: [] })
  stop.abort()
}

test('每个连接器的英文一条不少，编号、网址和权限不变', async () => {
  const { CATALOG, entry } = await import('../src/catalog.ts')
  const { EN } = await import('../src/catalog.en.ts')
  assert.deepEqual(Object.keys(EN).sort(), CATALOG.map((c) => c.id).sort())
  for (const zh of CATALOG) {
    const en = entry(zh.id)!
    const t = EN[zh.id]!
    english(en, zh.id)
    assert.equal(!!t.cannot, !!zh.cannot, zh.id)
    assert.equal(!!t.event, !!zh.event, zh.id)
    assert.equal(en.can.length, zh.can.length, zh.id)
    assert.deepEqual(Object.keys(t.scopes), zh.scopes.map((x) => x.id), zh.id)
    assert.deepEqual(Object.keys(t.setup?.fields ?? {}), (zh.setup?.fields ?? []).map((x) => x.id), zh.id)
    assert.equal(en.setup?.steps.length, zh.setup?.steps.length, zh.id)
    assert.equal(!!t.setup?.link, !!zh.setup?.link, zh.id)
    // 只有给人看的字不一样
    const same = (e: typeof zh) => ({ ...e, name: 0, category: 0, blurb: 0, can: 0, cannot: 0, event: 0, scopes: e.scopes.map((x) => ({ ...x, label: 0 })), setup: e.setup && { link: e.setup.link?.url, fields: e.setup.fields.map((x) => ({ ...x, label: 0, placeholder: 0 })) } })
    assert.deepEqual(same(en), same(zh), zh.id)
  }
})

test('整个状态、声音、点子的例子', async () => {
  const st: State = await s.state()
  assert.equal(st.prefs.lang, 'en')
  english(st, 'state')
  const pick = (id: string) => st.connectors.find((c) => c.id === id)!
  assert.equal(pick('googlecalendar').name, 'Google Calendar')
  assert.match(pick('gmail').setup!.steps[0]!, /App passwords/)
  assert.match(pick('github').setup!.auto![0]!, /repositories/)
  english(await s.api('GET', '/v1/voices'), 'voices')
  english(await s.api('GET', '/v1/ideas'), 'ideas')
  // 服务器就在这台电脑上，和放在别处，说的不一样
  for (const [name, ids] of [[hostname().toUpperCase().slice(0, 15), ['gmail', 'googlecalendar', 'spotify', 'telegram', 'elevenlabs']], ['OTHER', ['gmail', 'github']]] as const)
    await withPc(name, async () => {
      const all = (await s.state()).connectors
      for (const id of ids) assert.ok(all.find((c) => c.id === id)!.setup!.auto?.length, id)
      english(all, 'connectors')
    })
  await s.api('POST', '/v1/demo', { on: true })
  const ideas = await s.api('GET', '/v1/ideas')
  assert.ok(ideas.ideas.length)
  english(ideas, 'ideas')
  await s.api('POST', '/v1/demo', { on: false })
})

test('网页：配对、首页、短信、演示授权页、登录失败、小工具不在了', async () => {
  // 只有演示模式里才不会真的去找 Notion
  await s.api('POST', '/v1/demo', { on: true })
  assert.equal(s.hub.demo, true)
  const r = await s.api('POST', '/v1/connectors/notion/connect', {})
  assert.ok(r.authUrl.startsWith(s.url + '/demo/'), r.authUrl)
  assert.match(await page(r.authUrl.slice(s.url.length)), /Allow access to Notion\?/)
  const state = new URL(r.authUrl).searchParams.get('state')!
  assert.match(await page('/oauth/callback?' + new URLSearchParams({ state, code: 'demo' })), /Notion is connected/)
  await s.api('POST', '/v1/demo', { on: false })

  assert.match(await page('/pair'), /Open on your phone/)
  assert.match(await page('/'), /<title>OpenSync<\/title>/)
  await page('/pair', { headers: { 'x-forwarded-for': '1.2.3.4' } })
  await page('/oauth/callback?state=nope')
  await page('/a/m0000000000000000/' + 'a'.repeat(32))
  await page('/sms/how/' + 'a'.repeat(16))
  const sms = await s.api('POST', '/v1/connectors/sms/connect', {})
  const how = new URL(sms.authUrl).pathname
  await page(how)
  assert.match(await page(how + '?phone'), /Get Contents of URL/)
  await s.api('POST', '/v1/connectors/sms/cancel')
})

test('没做成的请求', async () => {
  const bad: [method: string, path: string, body?: unknown][] = [
    ['GET', '/v1/nope'],
    ['POST', '/v1/pair', { code: '1' }],
    ['POST', '/v1/messages', { text: ' ' }],
    ['POST', '/v1/messages', { text: 'hi', files: ['nope'] }],
    ['POST', '/v1/reminders', { text: 'x' }],
    ['POST', '/v1/reminders', { text: 'x', at: 1000 }],
    ['POST', '/v1/memories', {}],
    ['PATCH', '/v1/memories/nope', { text: 'x' }],
    ['PATCH', '/v1/prefs', { timezone: 'Mars/Base' }],
    ['POST', '/v1/connectors', { name: 'x', url: 'nope' }],
    ['POST', '/v1/connectors/nope/connect', {}],
    ['POST', '/v1/connectors/grab/disconnect'],
    ['DELETE', '/v1/connectors/gmail'],
    ['POST', '/v1/oauth/complete', { query: 'state=x' }],
    ['POST', '/v1/ideas/nope/use'],
    ['GET', '/v1/files/nope'],
    ['DELETE', '/v1/devices/0123456789abcdef'],
    ['PUT', '/v1/ai', { preset: 'deepseek' }],
    ['PUT', '/v1/ai', { preset: 'nope' }],
    ['POST', '/v1/ai/models', { preset: 'custom', baseUrl: 'http://127.0.0.1:1' }],
    ['POST', '/v1/voice/sample', {}],
    ['POST', '/v1/browser/input', { events: [] }],
  ]
  for (const [method, path, body] of bad) {
    const e = await s.api(method, path, body).then(() => assert.fail(`${method} ${path} 应该不行`), (e: Error & { status: number }) => e)
    assert.ok(e.status >= 400 && e.message, path)
    english(e.message, `${method} ${path}`)
  }
  // 连接失败不是报错，写在回答里
  const fields: [id: string, fields: Record<string, string>][] = [
    ['gmail', {}],
    ['gmail', { email: 'x', password: 'y' }],
    ['googlecalendar', { clientId: 'x' }],
    ['mailbox', { email: 'x@outlook.com', password: 'y' }],
    ['mailbox', {}],
    ['homeassistant', { url: 'http://127.0.0.1:1', token: 'x' }],
    ['phone', { accountSid: 'x', authToken: 'x', from: 'x' }],
    ['spotify', { clientId: 'x' }],
    ['telegram', { token: 'x' }],
    ['github', {}],
    ['elevenlabs', {}],
    ['pc', {}],
    ['notices', {}],
    ['mycall', {}],
  ]
  for (const [id, f] of fields) {
    const r = await s.api('POST', `/v1/connectors/${id}/connect`, { fields: f })
    assert.equal(r.ok, false, id)
    assert.ok(r.error, id)
    english(r.error, id)
  }
  const t = await s.api('POST', '/v1/ai/test', { preset: 'custom', baseUrl: 'http://127.0.0.1:1', model: 'x' })
  assert.equal(t.ok, false)
  english(t, 'test')
  assert.match((await s.api('POST', '/v1/connectors/gmail/connect', { fields: {} })).error, /Gmail address/)
})

test('日期、通知，和换语言以后要重新取', async () => {
  const { dayText, DAY } = await import('../src/util.ts')
  const now = Date.UTC(2026, 11, 28, 12)
  await s.api('PATCH', '/v1/prefs', { timezone: 'UTC' })
  assert.deepEqual([-2, -1, 0, 1, 2].map((d) => dayText(now + d * DAY, now)), ['Dec 26', 'Yesterday', 'Today', 'Tomorrow', 'Dec 30'])
  const got: any[] = []
  const off = s.hub.subscribe(s.hub.seq, (e) => got.push(e))
  s.hub.waitFor()
  await s.api('PATCH', '/v1/prefs', { lang: 'en' })
  assert.ok(!got.some((e) => e.type === 'reset'), '语言没变就不用')
  english(got, 'event')
  await s.api('PATCH', '/v1/prefs', { lang: 'zh' })
  assert.equal(got.at(-1).type, 'reset')
  off()
  assert.equal((await s.state()).connectors.find((c) => c.id === 'googlecalendar')!.name, 'Google 日历')
  assert.equal(dayText(now + 2 * DAY, now), '后天')
  // 下次启动还记得
  assert.equal(s.hub.prefs.lang, 'zh')
})

test('没人定过语言：平时是英文，电脑是中文环境才用中文', async () => {
  const { guess, told } = await import('../src/lang.ts')
  for (const l of ['en-US', 'de-DE', 'ja-JP', 'en-US-u-va-posix', '']) assert.equal(guess(l), 'en', l)
  for (const l of ['zh-CN', 'zh-Hant-TW', 'zh']) assert.equal(guess(l), 'zh', l)
  const was = process.env.AGENT_LANG
  for (const [v, want] of [['en', 'en'], ['zh', 'zh'], ['fr', undefined], ['', undefined]] as const) {
    process.env.AGENT_LANG = v
    assert.equal(told(), want)
  }
  process.env.AGENT_LANG = was
})
