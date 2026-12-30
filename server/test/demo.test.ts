import assert from 'node:assert/strict'
import { before, test } from 'node:test'
import { boot, env } from './helpers.ts'

env({ AGENT_DEMO: '1' })
let s: Awaited<ReturnType<typeof boot>>
before(async () => {
  s = await boot()
})
const last = (re: RegExp, ms = 15_000) => s.until((x) => x.run.state === 'idle' && x.items.findLast((i) => i.kind === 'agent' && !i.streaming && re.test(i.text ?? '')), ms)
/** 像真的用户一样，在演示授权页上点「允许」 */
async function allow(authUrl: string, button = '允许') {
  const html = await (await fetch(authUrl)).text()
  assert.match(html, /不是真的/)
  const form = [...html.matchAll(/<form action="([^"]+)"[^>]*>([\s\S]*?)<\/form>/g)].find((f) => f[2]!.includes(`>${button}<`))!
  const q = new URLSearchParams([...form[2]!.matchAll(/name="(\w+)" value="([^"]*)"/g)].map((m) => [m[1]!, m[2]!]))
  return fetch(form[1]!.replace(/&#(\d+);/g, (_, n) => String.fromCharCode(n)) + '?' + q)
}

test('整段演示：日程 → 连接 → 改时间 → 打电话 → 提醒', async () => {
  await s.say('看看我明天有什么安排')
  const c = await s.card('connect', 'idle')
  const r = await s.api('POST', '/v1/connectors/googlecalendar/connect', {})
  assert.equal(r.status, 'connecting', r.error)
  const page = await allow(r.authUrl)
  assert.match(await page.text(), /连上了/)
  assert.deepEqual((await last(/撞上/)).replies, ['把牙医改到下午 3 点半', '把会提前半小时', '先放着'])
  assert.equal((await s.state()).items.find((i) => i.id === c.id)!.card!.type, 'connect')

  await s.say('把牙医改到下午 3 点半')
  const a = await s.card('approval', 'waiting')
  assert.match(a.card.rows.map((x) => x.value).join(), /15:30/)
  await s.act(a.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)!.card?.type === 'connect' && x.run.state === 'waiting')
  assert.equal((await s.api('POST', '/v1/connectors/phone/connect', { fields: { accountSid: 'x', authToken: 'y', from: 'z' } })).status, 'on')
  const call = await s.card('call', 'waiting')
  assert.equal(call.card.simulated, true)
  await s.act(call.id, { type: 'call' })
  await last(/诊所也同意了/)
  const over = (await s.card('call')).card
  assert.deepEqual([over.status, over.lines.length], ['ended', 4])

  await s.say('14:55 提醒我')
  await last(/定好了/)
  assert.equal((await s.state()).reminders.length, 1)
  assert.equal((await s.state()).reminders[0]!.text, '该出门去看牙医了')
  await s.say('改成早 10 分钟')
  await last(/早 10 分钟叫你/)
  await s.say('看看都有哪些提醒')
  await last(/该出门去看牙医了[\s\S]*14:45/)
  // 说到牙医，但要的是提醒，不是改预约
  await s.say('明早 9:30 提醒我去看牙医')
  await s.until((x) => x.reminders.length === 2 && x.run.state === 'idle')
  assert.ok((await s.state()).reminders.some((r) => r.text === '去看牙医'))
})

test('买东西：选店 → 定数量 → 跳到 Grab', async () => {
  await s.say('给我点个食物')
  const c = await s.card('choices')
  await s.act(c.id, { type: 'pick', id: c.card.options[0]!.id })
  const b = await s.card('basket')
  await s.until((x) => x.run.state === 'waiting')
  await s.act(b.id, { type: 'confirm' })
  await last(/Grab 里付款/)
  assert.equal((await s.card('handoff')).card.connectorId, 'grab')
})

test('邮件、Notion、家里、天气，都走得通；点拒绝也接得住', async () => {
  await s.say('看看我的邮件')
  await s.card('connect', 'idle')
  let r = await s.api('POST', '/v1/connectors/gmail/connect', {})
  assert.equal((await allow(r.authUrl, '拒绝')).status, 400)
  assert.equal((await s.card('connect')).card.status, 'failed')
  r = await s.api('POST', '/v1/connectors/gmail/connect', {})
  await allow(r.authUrl)
  assert.doesNotMatch((await last(/要紧的有两封/)).text!, /验证码/)

  await s.say('回房东说周四在家')
  const a = await s.card('approval', 'waiting')
  assert.equal(a.card.editable, true)
  await s.act(a.id, { type: 'approve', body: '在家' })
  await last(/发出去了/)

  await s.say('把灯关了')
  await s.until((x) => x.run.state === 'waiting')
  await s.api('POST', '/v1/connectors/homeassistant/connect', { fields: {} })
  const h = await s.until((x) => x.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting'))
  await s.act(h.id, { type: 'approve' })
  await last(/客厅灯关了/)
  await s.say('今天天气怎么样')
  await last(/多云/)
})

test('关掉演示：对话分开，不会混在一起；再打开还在', async () => {
  const n = (await s.state()).items.length
  await s.api('POST', '/v1/demo', { on: false })
  const st = await s.state()
  assert.deepEqual([st.demo, st.items.length, st.connectors.filter((c) => c.status === 'on' && c.route !== 'handoff').length], [false, 0, 0])
  await s.api('POST', '/v1/demo', { on: true })
  assert.equal((await s.state()).items.length, n)
})

test('正在回答时存了填错的 AI 设置：原来的回答照常说完，不会停在「正在写」', async () => {
  await s.api('POST', '/v1/reset')
  await s.say('你能做什么')
  await s.until((x) => x.run.state !== 'idle')
  await assert.rejects(s.api('PUT', '/v1/ai', { preset: 'deepseek' }), /密钥/)
  await assert.rejects(s.api('PUT', '/v1/ai', { preset: 'nope' }))
  await last(/./)
  const x = await s.state()
  assert.ok(x.items.every((i) => !i.streaming))
  assert.equal(x.items.filter((i) => i.kind === 'agent').length, 1)
})
