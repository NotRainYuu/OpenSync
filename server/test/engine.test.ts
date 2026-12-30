import assert from 'node:assert/strict'
import { before, beforeEach, test } from 'node:test'
import { boot, env, fakeAI, listen, read, reply } from './helpers.ts'

const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k' })
let s: Awaited<ReturnType<typeof boot>>

/** 假的 Home Assistant */
const calls: any[] = []
const lights: Record<string, string> = { 'light.living': 'on', 'lock.door': 'locked' }
const home = await listen(async (req, res) => {
  if (req.headers.authorization !== 'Bearer good') return reply(res, {}, 401)
  if (req.url === '/api/') return reply(res, { message: 'ok' })
  if (req.url === '/api/states') return reply(res, Object.entries(lights).map(([k, v]) => ({ entity_id: k, state: v, attributes: { friendly_name: k === 'light.living' ? '客厅灯' : '大门' } })))
  const m = /^\/api\/states\/(.+)$/.exec(req.url!)
  if (m) return reply(res, { entity_id: m[1], state: lights[m[1]!], attributes: { friendly_name: '客厅灯' } })
  const b = JSON.parse(await read(req))
  calls.push([req.url, b])
  lights[b.entity_id] = req.url!.endsWith('off') ? 'off' : 'on'
  reply(res, [])
})
const connectHome = () => s.api('POST', '/v1/connectors/homeassistant/connect', { fields: { url: home.url, token: 'good' } })

before(async () => {
  s = await boot()
})
beforeEach(async () => {
  assert.equal(ai.queue.length, 0, '上一个测试还有没用掉的回答')
  await s.api('POST', '/v1/reset')
  if (s.hub.isOn('homeassistant')) await s.api('POST', '/v1/connectors/homeassistant/disconnect')
  ai.got.length = calls.length = 0
  lights['light.living'] = 'on'
})
const roles = (b: any) => b.messages.map((m: any) => m.role)

test('普通聊天：流式、建议回答、时间戳', async () => {
  ai.queue.push({ text: '你好呀。\n<replies>["看日程", "定提醒"]</replies>', reasoning: '想' })
  await s.say('你好')
  const st = await s.idle()
  const [u, a] = st.items.slice(-2)
  assert.equal(u!.text, '你好')
  assert.equal(a!.text, '你好呀。')
  assert.deepEqual(a!.replies, ['看日程', '定提醒'])
  assert.equal(a!.streaming, undefined)
  assert.match(ai.got[0].messages[1].content, /^\[\d{4}-\d\d-\d\d \d\d:\d\d 周.\]\n你好$/)
  // 思考内容要原样传回去
  ai.queue.push({ text: '好' })
  await s.say('再来')
  await s.idle()
  assert.equal(ai.got[1].messages[2].reasoning_content, '想')
  assert.equal(ai.got[1].messages[0].content, ai.got[0].messages[0].content, '系统提示没变，才能命中缓存')
})

test('没连接也直接调用：弹卡片 → 连上 → 接着做完，不用再说一遍', async () => {
  ai.queue.push({ calls: [['home_devices', { query: '客厅' }]] })
  await s.say('客厅灯开着吗')
  const c = await s.card('connect', 'idle')
  assert.equal(c.card.connectorId, 'homeassistant')
  const st = await s.until((x) => x.run.state === 'waiting' && x)
  assert.equal(st.run.waitingItemId, c.id)
  assert.match(st.items.at(-2)!.text!, /^先连上 Home Assistant，我接着/)

  const bad = await s.api('POST', '/v1/connectors/homeassistant/connect', { fields: { url: home.url, token: 'bad' } })
  assert.equal(bad.ok, false)
  assert.equal(bad.field, 'token')
  assert.equal((await s.card('connect')).card.status, 'failed')

  ai.queue.push({ text: '开着。' })
  assert.deepEqual(await connectHome(), { ok: true, status: 'on' })
  const done = await s.idle()
  assert.equal(done.items.at(-1)!.text, '开着。')
  assert.equal((await s.card('connect')).card.status, 'on')
  const last = ai.got.at(-1).messages
  assert.equal(last.at(-1).role, 'tool')
  assert.match(last.at(-1).content, /客厅灯：开着/)
  assert.equal(last.at(-1).tool_call_id, last.at(-2).tool_calls[0].id)
})

test('不想连：告诉 AI，卡片还能点', async () => {
  ai.queue.push({ calls: [['home_devices', {}]] })
  await s.say('看设备')
  const c = await s.card('connect', 'idle')
  ai.queue.push({ text: '好，那先不看。' })
  await s.act(c.id, { type: 'declined' })
  await s.idle()
  assert.match(ai.got.at(-1).messages.at(-1).content, /用户说先不连/)
})

test('同时有两件事等同一个服务，只弹一张卡片', async () => {
  ai.queue.push({ calls: [['home_devices', { query: '客厅' }], ['home_devices', { query: '卧室' }]] })
  await s.say('看两个地方')
  await s.until((x) => x.run.state === 'waiting' && x)
  assert.equal((await s.state()).items.filter((i) => i.card?.type === 'connect').length, 1)
  ai.queue.push({ text: '看完了' })
  await connectHome()
  await s.idle()
  assert.deepEqual(roles(ai.got.at(-1)).slice(-3), ['assistant', 'tool', 'tool'])
})

test('改动东西要点头；勾了「以后都允许」就不再问，门锁除外', async () => {
  await connectHome()
  ai.queue.push({ text: '好。', calls: [['home_control', { id: 'light.living', action: 'off', name: '客厅灯' }]] })
  await s.say('关灯')
  const c = await s.card('approval', 'waiting')
  assert.equal(calls.length, 0, '点头之前不能动')
  ai.queue.push({ text: '关了。' })
  await s.act(c.id, { type: 'approve', always: true })
  await s.idle()
  assert.equal(calls[0][0], '/api/services/light/turn_off')
  assert.equal((await s.card('approval')).card.status, 'done')
  await assert.rejects(s.act(c.id, { type: 'approve' }), /已经处理过/)

  ai.queue.push({ calls: [['home_control', { id: 'light.living', action: 'on', name: '客厅灯' }]] }, { text: '开了。' })
  await s.say('开灯')
  await s.until((x) => x.items.at(-1)!.text === '开了。')
  const auto = await s.card('approval', 'done')
  assert.equal(auto.card.auto, true)
  assert.equal(calls.length, 2)

  ai.queue.push({ calls: [['home_control', { id: 'lock.door', action: 'unlock', name: '大门' }]] })
  await s.say('开门')
  const lock = await s.card('approval', 'waiting')
  assert.equal(lock.card.danger, true)
  assert.equal(lock.card.always, undefined)
  ai.queue.push({ text: '那就不开。' })
  await s.act(lock.id, { type: 'deny' })
  await s.idle()
  assert.equal(calls.length, 2)
  assert.match(ai.got.at(-1).messages.at(-1).content, /用户不同意/)
  for (const g of (await s.state()).grants) await s.api('DELETE', '/v1/grants/' + encodeURIComponent(g.key))
  assert.equal((await s.state()).grants.length, 0)
})

test('卡片还在等时先说了别的：照常回答，之后点了照样做', async () => {
  await connectHome()
  ai.queue.push({ calls: [['home_control', { id: 'light.living', action: 'off', name: '客厅灯' }]] })
  await s.say('关灯')
  const c = await s.card('approval', 'waiting')
  ai.queue.push({ text: '现在三点。' })
  await s.say('几点了')
  await s.idle()
  assert.match(ai.got.at(-1).messages.at(-2).content, /卡片还在/)
  assert.deepEqual(roles(ai.got.at(-1)).slice(-3), ['assistant', 'tool', 'user'])

  ai.queue.push({ text: '灯也关了。' })
  await s.act(c.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)!.text === '灯也关了。')
  assert.equal(calls.length, 1)
  assert.match(ai.got.at(-1).messages.at(-1).content, /<event[\s\S]*有结果了[\s\S]*用户同意了/)
})

test('选项和清单：点了接着走，点两次只算一次', async () => {
  ai.queue.push({ text: '选一家：', calls: [['show_choices', { title: '选店', options: [{ title: '甲', meta: ['近'] }, { title: '乙' }] }]] })
  await s.say('买水')
  const c = await s.card('choices')
  ai.queue.push({ text: '定数量：', calls: [['show_basket', { title: '甲', currency: '¥', items: [{ name: '水', price: '2.5', qty: 1 }], fee: 3 }]] })
  await s.act(c.id, { type: 'pick', id: c.card.options[0]!.id })
  await assert.rejects(s.act(c.id, { type: 'pick', id: c.card.options[1]!.id }), /已经处理过/)
  const b = await s.card('basket')
  await s.act(b.id, { type: 'qty', id: b.card.items[0]!.id, qty: 4 })
  ai.queue.push({ calls: [['hand_off', { app: 'grab', title: '去下单', note: '在 Grab 里付款' }]] }, { text: '去付款吧。' })
  await s.act(b.id, { type: 'confirm' })
  const st = await s.idle()
  assert.match(ai.got.at(-2).messages.at(-1).content, /水 ×4。合计 ¥13/)
  assert.equal((st.items.at(-2)!.card as any).url, 'grab://')
})

test('模型写错了参数、工具名或 JSON：告诉它哪里错，让它改', async () => {
  ai.queue.push({ calls: [['nope', {}], ['weather', { days: 3 }], ['web_search', '{"query": "x']] }, { text: '好了' })
  await s.say('试试')
  await s.idle()
  const t = ai.got.at(-1).messages.slice(-3).map((m: any) => m.content)
  assert.match(t[0], /没有叫 nope 的工具/)
  assert.match(t[1], /少了 place/)
  assert.match(t[2], /不是合法的 JSON/)
  // 传回去的历史里必须是合法 JSON
  for (const c of ai.got.at(-1).messages.at(-4).tool_calls) JSON.parse(c.function.arguments)
})

test('停止：正在说的停下，之后还能接着聊', async () => {
  ai.queue.push({ text: '一二三四五六七八九十'.repeat(20), slow: 15 })
  await s.say('讲个长的')
  await s.until((x) => (x.items.at(-1)!.text?.length ?? 0) > 6 && x.items.at(-1)!.kind === 'agent')
  await s.api('POST', '/v1/run/stop')
  const st = await s.idle()
  assert.equal(st.items.at(-1)!.streaming, undefined)
  assert.ok(st.items.at(-1)!.text!.length < 150)
  assert.equal(ai.got.length, 1)
  ai.queue.push({ text: '在。' })
  await s.say('还在吗')
  await s.idle()
  assert.match(ai.got.at(-1).messages.at(-2).content, /用户按了停止/)
})

test('停止：等点卡片时也能停，不会再去问 AI', async () => {
  ai.queue.push({ calls: [['home_devices', {}]] })
  await s.say('看设备')
  await s.until((x) => x.run.state === 'waiting')
  await s.api('POST', '/v1/run/stop')
  await s.idle()
  assert.equal(ai.got.length, 1)
  ai.queue.push({ text: '在。' })
  await s.say('你好')
  await s.idle()
  assert.deepEqual(roles(ai.got.at(-1)).slice(-5), ['user', 'assistant', 'tool', 'assistant', 'user'])
})

test('回答到一半你又说了一句：接着处理，不丢', async () => {
  ai.queue.push({ text: '第一个回答比较长一些', slow: 20 }, { text: '第二个' })
  await s.say('一')
  await s.until((x) => x.items.at(-1)!.kind === 'agent')
  await s.say('二')
  const st = await s.until((x) => x.items.at(-1)!.text === '第二个' && x.run.state === 'idle' && x)
  assert.deepEqual(st.items.map((i) => i.text), ['一', '第一个回答比较长一些', '二', '第二个'])
})

test('出错：说清楚原因，余额和密钥问题去设置，其他的能重试', async () => {
  ai.queue.push({ status: 402, error: 'Insufficient Balance' })
  await s.say('你好')
  let st = await s.idle()
  assert.deepEqual(st.items.at(-1)!.error, { code: 'balance', action: 'settings' })
  assert.equal(st.ai.lastError!.code, 'balance')
  ai.queue.push({ text: '好了' })
  await s.api('POST', `/v1/items/${st.items.at(-1)!.id}/retry`)
  st = await s.until((x) => x.items.at(-1)!.text === '好了' && x.run.state === 'idle' && x)
  assert.deepEqual(st.items.map((i) => i.text), ['你好', '好了'])
  assert.equal(st.ai.lastError, undefined)

  ai.queue.push({ status: 401, error: 'bad key' })
  await s.say('再来')
  st = await s.idle()
  assert.equal(st.items.at(-1)!.error!.code, 'auth')
})

test('对方不认识某个参数：去掉再试，并且记住', async () => {
  ai.queue.push({ status: 400, error: 'Unknown parameter: stream_options' }, { text: '行' }, { text: '行二' })
  await s.say('你好')
  await s.idle()
  assert.ok(ai.got[0].stream_options)
  assert.equal(ai.got[1].stream_options, undefined)
  await s.say('再来')
  await s.idle()
  assert.equal(ai.got[2].stream_options, undefined)
})

test('服务器忙会自动重试', async () => {
  ai.queue.push({ status: 503, error: 'busy' }, { text: '行' })
  await s.say('你好')
  const st = await s.until((x) => x.items.at(-1)!.text === '行' && x, 8000)
  assert.equal(st.items.length, 2)
})

test('太长了：先整理成摘要再继续，你看到的对话不变', async () => {
  for (let i = 0; i < 5; i++) {
    ai.queue.push({ text: `回答${i}` })
    await s.say(`问题${i} ` + '字'.repeat(200))
    await s.idle()
  }
  ai.queue.push({ status: 400, error: "This model's maximum context length is 100 tokens" }, { text: '用户问过几个问题' }, { text: '接上了' })
  await s.say('最后一个')
  const st = await s.until((x) => x.items.at(-1)!.text === '接上了' && x)
  assert.equal(st.items.length, 12)
  const m = ai.got.at(-1).messages
  assert.match(m[0].content, /之前聊过的[\s\S]*用户问过几个问题/)
  assert.ok(m.length < 8, String(m.length))
  assert.equal(m[1].role, 'user')
  assert.match(m.at(-1).content, /最后一个/)
})

test('它自己记的事不换系统提示（前面的不用重读）；你改了就换', async () => {
  ai.queue.push({ calls: [['remember', { text: '咖啡喝无糖的' }]] }, { text: '记住了' }, { text: '好' })
  await s.say('我喝咖啡不加糖')
  await s.idle()
  assert.equal(ai.got[0].messages[0].content, ai.got[1].messages[0].content)
  await s.say('嗯')
  let st = await s.idle()
  assert.equal(ai.got[2].messages[0].content, ai.got[0].messages[0].content, '对话里已经有了，不用换')
  assert.match(JSON.stringify(ai.got[2].messages), /咖啡喝无糖的/)
  assert.equal(st.memories.length, 1)
  // 你自己写了一条：下一次就全在提示里
  await s.api('POST', '/v1/memories', { text: '不吃香菜' })
  ai.queue.push({ text: '好' })
  await s.say('嗯嗯')
  st = await s.idle()
  assert.match(ai.got[3].messages[0].content, /咖啡喝无糖的[\s\S]*不吃香菜/)
  for (const m of st.memories) await s.api('DELETE', '/v1/memories/' + m.id)
})

test('每次都问我：看一眼也要点头', async () => {
  await connectHome()
  await s.api('PATCH', '/v1/connectors/homeassistant', { ask: 'always' })
  ai.queue.push({ calls: [['home_devices', {}]] })
  await s.say('看设备')
  const c = await s.card('approval', 'waiting')
  ai.queue.push({ text: '看了' })
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.match(ai.got.at(-1).messages.at(-1).content, /客厅灯/)
  await s.api('PATCH', '/v1/connectors/homeassistant', { ask: 'some' })
})

test('只给了查看权限：要改动时再要一次权限', async () => {
  await s.api('POST', '/v1/connectors/homeassistant/connect', { granted: ['read'], fields: { url: home.url, token: 'good' } })
  ai.queue.push({ calls: [['home_control', { id: 'light.living', action: 'off' }]] })
  await s.say('关灯')
  await s.card('connect', 'idle')
  assert.equal(calls.length, 0)
  await s.api('POST', '/v1/run/stop')
  await s.idle()
})

test('连着发几条，合起来答一次；它也能分几条说', async () => {
  await s.api('POST', '/v1/reset')
  const n = ai.got.length
  // 第一条还在想，第二条就来了
  ai.queue.push({ text: '不该看到这句', wait: 500 }, { text: '两件都好了。\n<next/>\n命令在这：`npm start`<next/>还要别的吗？\n<replies>["不用了"]</replies>' })
  await s.say('第一件')
  await s.until(() => ai.got.length === n + 1)
  await s.say('第二件')
  const st = await s.until((x) => x.run.state === 'idle' && x.items.some((i) => i.text === '还要别的吗？') && x)
  const said = st.items.filter((i) => i.kind === 'agent').map((i) => i.text)
  assert.deepEqual(said.slice(-3), ['两件都好了。', '命令在这：`npm start`', '还要别的吗？'])
  assert.deepEqual(st.items.at(-1)!.replies, ['不用了'])
  assert.ok(st.items.every((i) => !i.text?.includes('<next')))
  const users = ai.got.at(-1).messages.filter((m: any) => m.role === 'user').map((m: any) => m.content).join('\n')
  assert.match(users, /第一件[\s\S]*第二件/)
  assert.equal(ai.got.length, n + 2)
  assert.ok(!said.includes('不该看到这句'))
})

test('隔了几次才连上：同一件事只做最近那次，不会一下冒出好几条', async () => {
  for (const [i, q] of ['客厅', '厨房', '门'].entries()) {
    ai.queue.push({ calls: [['home_devices', { query: q }]] })
    await s.say(`看看${q}`)
    await s.until((x) => x.run.state === 'waiting' && x)
    if (i < 2) {
      ai.queue.push({ text: '好。' })
      await s.say('先不管')
      await s.idle()
    }
  }
  const got = ai.got.length
  ai.queue.push({ text: '门锁着。' })
  await connectHome()
  await s.idle()
  await new Promise((r) => setTimeout(r, 80))
  assert.equal(ai.got.length, got + 1, '只接着答最近问的')
  assert.match(ai.got.at(-1).messages.at(-1).content, /大门/)
  const st = await s.state()
  assert.equal(st.items.filter((i) => i.card?.type === 'connect' && i.card.status !== 'on').length, 0, '卡片都写着连上了')
  assert.equal(s.hub.db.calls.all().length, 0)
})
