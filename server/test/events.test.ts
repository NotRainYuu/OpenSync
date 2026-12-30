import assert from 'node:assert/strict'
import { before, beforeEach, test } from 'node:test'
import { boot, env, fakeAI, listen, read, reply } from './helpers.ts'

const ai = await fakeAI()
const pushed: any[] = []
const bark = await listen(async (req, res) => (pushed.push(JSON.parse(await read(req))), reply(res, { code: 200 })))
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k' })
let s: Awaited<ReturnType<typeof boot>>
const { tick, watchServices } = await import('../src/reminders.ts')
const { gmail, googleCalendar } = await import('../src/connectors/google.ts')
const { isoLocal } = await import('../src/util.ts')
const { Friendly } = await import('../src/hub.ts')
const { onLinked } = await import('../src/agent/hooks.ts')
const MIN = 60_000
const at = (ms: number) => isoLocal(ms)

before(async () => {
  s = await boot()
  await s.api('PATCH', '/v1/prefs', { timezone: 'Asia/Bangkok', bark: bark.url + '/KEY', quiet: false, morning: '' })
})
beforeEach(async () => {
  assert.equal(ai.queue.length, 0)
  await s.api('POST', '/v1/reset')
  for (const r of (await s.state()).reminders) await s.api('DELETE', '/v1/reminders/' + r.id)
  ai.got.length = pushed.length = 0
})
const said = (t: string) => s.until((x) => x.items.findLast((i) => i.text === t))
const settle = () => new Promise((r) => setTimeout(r, 60))

test('定提醒 → 到点原话发出来，推到手机，不花 AI 的钱；重启或多次检查也只响一次', async () => {
  const t = Date.now() + 90 * MIN
  ai.queue.push({ calls: [['create_reminder', { kind: 'time', text: '该出门看牙医了', at: at(t) }]] }, { text: '定好了' })
  await s.say('提醒我')
  await said('定好了')
  assert.equal((await s.card('reminder')).card.type, 'reminder')
  await tick(t - 2 * MIN)
  await settle()
  assert.equal(pushed.length, 0)
  await Promise.all([tick(t + 1000), tick(t + 1000)])
  const i = await said('该出门看牙医了')
  assert.equal(i.event!.label, '提醒')
  await settle()
  assert.deepEqual(pushed.map((p) => [p.device_key, p.title, p.body]), [['KEY', '提醒', '该出门看牙医了']])
  assert.equal(ai.got.length, 2)
  assert.equal((await s.state()).reminders.length === 0 || (await s.state()).reminders[0]!.done, true)
  // 之后它知道自己提醒过
  ai.queue.push({ text: '嗯' })
  await s.say('知道了')
  await said('嗯')
  assert.match(JSON.stringify(ai.got.at(-1).messages), /提醒到点了/)
})

test('安静时段：自己定的提醒照样响，它主动说的不推', async () => {
  const { push } = await import('../src/push.ts')
  await s.api('PATCH', '/v1/prefs', { quiet: true, quietFrom: '00:00', quietTo: '23:59' })
  await push('x', '主动说的')
  await push('提醒', '自己定的', undefined, true)
  await s.api('PATCH', '/v1/prefs', { quiet: false })
  assert.deepEqual(pushed.map((p) => p.body), ['自己定的'])
})

test('每天的定时任务：去做事再说；错过的补上并说明；下一次时间对', async () => {
  const t = Date.now() + 10 * MIN
  ai.queue.push({ calls: [['create_reminder', { kind: 'task', text: '早报', at: at(t), repeat: 'daily', task: '看天气' }]] }, { text: '好' })
  await s.say('每天')
  await said('好')
  ai.queue.push({ text: '今天晴' })
  await tick(t + 3 * 3600_000)
  const i = await said('今天晴')
  assert.equal(i.event!.label, '定时任务')
  assert.match(ai.got.at(-1).messages.at(-1).content, /原定[\s\S]*看天气/)
  const r = (await s.state()).reminders[0]!
  assert.ok(r.at > t + 23 * 3600_000 && r.at < t + 25 * 3600_000)
  await settle()
  assert.equal(pushed.at(-1).body, '今天晴')
  // 没什么好说的可以不出声
  ai.queue.push({ text: '<silent/>' })
  const count = (await s.state()).items.length
  await tick(r.at + 1000)
  await s.until(() => ai.queue.length === 0)
  await settle()
  assert.equal((await s.state()).items.length, count)
})

test('盯着一件事：没满足不出声，满足了才说，然后停', async () => {
  ai.queue.push({ calls: [['create_reminder', { kind: 'watch', text: '机票降价', condition: '曼谷到东京低于 3000', every_minutes: 1 }]] }, { text: '盯着了' })
  await s.say('盯机票')
  await said('盯着了')
  let r = (await s.state()).reminders[0]!
  assert.ok(r.at - Date.now() > 14 * MIN, '最少 15 分钟一次')
  ai.queue.push({ calls: [['create_reminder', { kind: 'time', text: 'x', at: 'y' }]] }, { text: 'NO' })
  await tick(r.at + 1000)
  await s.until(() => ai.queue.length === 0)
  await settle()
  assert.match(ai.got.at(-1).messages.at(-1).content, /后台检查不能用/)
  assert.equal((await s.state()).items.at(-1)!.text, '盯着了')
  r = (await s.state()).reminders[0]!
  ai.queue.push({ text: 'YES\n2800，来源 x' }, { text: '降到 2800 了' })
  await tick(r.at + 1000)
  const i = await said('降到 2800 了')
  assert.equal(i.event!.label, '盯着的事')
  assert.match(ai.got.at(-1).messages.at(-1).content, /2800，来源 x/)
  r = (await s.state()).reminders[0]!
  assert.equal(!r || r.done, true)
})

test('新邮件：旧的不报，广告不进对话，重要的才说；每封只报一次', async () => {
  const list: any[] = [{ id: 'old', at: Date.now() - 86400_000, subject: '旧' }]
  const full = (m: any) => ({ from: 'a@x.com', to: '', unread: true, snippet: '', body: m.subject + '正文', files: [], ...m })
  gmail.search = async ({ after }) => list.filter((m) => m.at > after!).map(full)
  gmail.read = async (id) => full(list.find((m) => m.id === id))
  s.hub.setLink('gmail', { status: 'on', granted: ['read'] })
  for (const f of onLinked) f('gmail')
  await watchServices()
  assert.equal(ai.got.length, 0)
  list.push({ id: 'ad', at: Date.now(), subject: '打折', bulk: true }, { id: 'boss', at: Date.now(), subject: '方案今晚要' }, { id: 'meh', at: Date.now(), subject: '通知' })
  ai.queue.push({ text: '1' }, { text: '老板要方案' })
  await watchServices()
  const i = await said('老板要方案')
  assert.deepEqual([i.event!.label, i.event!.connectorId], ['新邮件', 'gmail'])
  assert.doesNotMatch(ai.got[0].messages.at(-1).content, /打折/)
  const last = ai.got[1].messages.at(-1).content
  assert.match(last, /方案今晚要/)
  assert.doesNotMatch(last, /通知正文/)
  await watchServices()
  assert.equal(ai.got.length, 2)
  // 关掉主动提醒就不看了
  await s.api('PATCH', '/v1/prefs', { proactive: 'off' })
  list.push({ id: 'n2', at: Date.now(), subject: '又一封' })
  await watchServices()
  assert.equal(ai.got.length, 2)
  // 但你点名要盯的照样盯
  ai.queue.push({ calls: [['create_reminder', { kind: 'event', text: '房东来信', condition: '房东来信', service: 'gmail' }]] }, { text: '好的' })
  await s.say('房东来信告诉我')
  await said('好的')
  list.push({ id: 'll', at: Date.now() + 1000, subject: '房东说修空调' })
  ai.queue.push({ text: '【1】' }, { text: '房东来信了' })
  await watchServices()
  await said('房东来信了')
  await s.api('PATCH', '/v1/prefs', { proactive: 'important' })
  s.hub.setLink('gmail', { status: 'off' })
})

test('日程变动：改时间和取消会说，刚连上时不说', async () => {
  const h = 3600_000
  let elsewhere: any[] = []
  let failed: any[] = []
  let list: any[] = [{ id: 'a', title: '开会', start: Date.now() + 30 * h, end: Date.now() + 31 * h }, { id: 'b', title: '吃饭', start: Date.now() + 40 * h, end: Date.now() + 41 * h }]
  googleCalendar.list = async () => ({ events: list, failed, read: ['primary'] })
  googleCalendar.get = async (id) => {
    const e = [...list, ...elsewhere].find((e) => e.id === id)
    if (e) return e
    throw new Friendly('没有找到', 'gone')
  }
  s.hub.setLink('googlecalendar', { status: 'on', granted: ['read'] })
  for (const f of onLinked) f('googlecalendar')
  await watchServices()
  assert.equal(ai.got.length, 0)
  list = [{ ...list[0], start: list[0].start + h, end: list[0].end + h }]
  ai.queue.push({ text: '会改了' })
  await watchServices()
  await said('会改了')
  assert.match(ai.got[0].messages.at(-1).content, /「开会」从[\s\S]*改到了[\s\S]*「吃饭」[\s\S]*取消了/)
  await watchServices()
  assert.equal(ai.got.length, 1)
  // 改到 7 天以后的、改成全天的，不能说成取消；一个日历没读到，也不能说成取消
  list = [{ ...list[0] }, { id: 'c', title: '体检', start: Date.now() + 50 * h, end: Date.now() + 51 * h }, { id: 'd@@home', title: '家庭聚餐', start: Date.now() + 60 * h, end: Date.now() + 61 * h }]
  ai.queue.push({ text: '加了两件' })
  await watchServices()
  await said('加了两件')
  elsewhere = [{ ...list[1], start: Date.now() + 300 * h, end: Date.now() + 301 * h }]
  failed = [{ id: 'home', name: '家' }]
  list = [list[0]]
  ai.queue.push({ text: '体检改了' })
  await watchServices()
  await said('体检改了')
  const told = ai.got.at(-1).messages.at(-1).content
  assert.match(told, /「体检」从[\s\S]*改到了/)
  assert.doesNotMatch(told, /取消|聚餐/)
  // 自己改的不用再报告
  const { ownChange } = await import('../src/connectors/seen.ts')
  list = [{ ...list[0], start: list[0].start + h, end: list[0].end + h }, { id: 'd@@home', title: '家庭聚餐', start: Date.now() + 60 * h, end: Date.now() + 61 * h }]
  failed = []
  ownChange('a', list[0])
  const n = ai.got.length
  await watchServices()
  assert.equal(ai.got.length, n + 0)
  s.hub.setLink('googlecalendar', { status: 'off' })
})

test('在界面上加、改、暂停、删提醒', async () => {
  const t = Date.now() + 60 * MIN
  const r = await s.api('POST', '/v1/reminders', { text: '喝水', at: t, repeat: 'daily' })
  await assert.rejects(s.api('POST', '/v1/reminders', { text: '过去', at: Date.now() - 3600_000 }), /过去/)
  assert.equal((await s.api('PATCH', '/v1/reminders/' + r.id, { paused: true })).paused, true)
  await tick(t + 1000)
  await settle()
  assert.equal(pushed.length, 0)
  const on = await s.api('PATCH', '/v1/reminders/' + r.id, { paused: false, repeat: null, at: t + MIN })
  assert.deepEqual([on.paused, on.repeat, on.at], [undefined, undefined, t + MIN])
  assert.equal(on.task, undefined)
  await s.api('DELETE', '/v1/reminders/' + r.id)
  assert.equal((await s.state()).reminders.length, 0)
})
