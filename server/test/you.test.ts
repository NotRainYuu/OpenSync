import assert from 'node:assert/strict'
import { after, test } from 'node:test'
import { boot, env, fakeAI } from './helpers.ts'

const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1' })
const s = await boot()
const { mentioned } = await import('../src/agent/facts.ts')
after(() => (s.server.close(), ai.server.close()))

const png = (n: number) => Buffer.concat([Buffer.from('\x89PNG\r\n\x1a\n', 'latin1'), Buffer.alloc(40, n)])
const send = async (data: Buffer, name: string, mime: string) =>
  (await fetch(`${s.url}/v1/files?name=${name}&mime=${mime}`, { method: 'POST', headers: { authorization: 'Bearer test-token' }, body: new Uint8Array(data) })).json() as Promise<any>
const get = async (url: string) => {
  const r = await fetch(s.url + url, { headers: { authorization: 'Bearer test-token' } })
  return { status: r.status, data: Buffer.from(await r.arrayBuffer()) }
}
const lastTool = () => ai.got.at(-1).messages.findLast((m: any) => m.role === 'tool').content as string
const memories = async () => (await s.state()).memories.map((m) => m.text)

test('发一张图说当你的头像：直接换，不弹卡片；原来那张图还在', async () => {
  const a = await send(png(1), 'a.png', 'image/png')
  ai.queue.push({ calls: [['change_avatar', {}]] }, { text: '换好了' })
  await s.say('这个改成你自己的头像', { files: [a.id] })
  await s.idle()
  const st = await s.state()
  assert.ok(st.persona.avatar && st.persona.avatar !== a.url)
  assert.deepEqual((await get(st.persona.avatar!)).data, png(1))
  assert.ok(!st.items.some((i) => i.card?.type === 'approval'))

  // 再换一张：旧头像的文件清掉，你发的图都还在
  const b = await send(png(2), 'b.png', 'image/png')
  ai.queue.push({ calls: [['change_avatar', {}]] }, { text: '换好了' })
  await s.say('换成这张', { files: [b.id] })
  await s.idle()
  const now = (await s.state()).persona.avatar!
  assert.deepEqual((await get(now)).data, png(2))
  assert.equal((await get(st.persona.avatar!)).status, 404)
  assert.equal((await get(a.url)).status, 200)
})

test('用前一张、去掉头像；没有那么多张、动图，都说清楚', async () => {
  ai.queue.push({ calls: [['change_avatar', { picture: 2 }]] }, { text: '好' })
  await s.say('还是用前面那张')
  await s.idle()
  const st = await s.state()
  assert.deepEqual((await get(st.persona.avatar!)).data, png(1))
  ai.queue.push({ calls: [['change_avatar', { picture: 9 }]] }, { text: '没有' })
  await s.say('用第九张')
  await s.idle()
  assert.match(lastTool(), /只发过 2 张/)
  const g = await send(Buffer.concat([Buffer.from('GIF89a'), Buffer.alloc(30)]), 'g.gif', 'image/gif')
  ai.queue.push({ calls: [['change_avatar', {}]] }, { text: '动图不行' })
  await s.say('用这个', { files: [g.id] })
  await s.idle()
  assert.match(lastTool(), /JPG、PNG 或 WebP/)
  assert.equal((await s.state()).persona.avatar, st.persona.avatar, '没换成就保持原样')
  ai.queue.push({ calls: [['change_avatar', { remove: true }]] }, { text: '去掉了' })
  await s.say('不要头像了')
  await s.idle()
  assert.equal((await s.state()).persona.avatar, undefined)
  assert.equal((await get(st.persona.avatar!)).status, 404)
})

test('网上的图片：内部网络的地址拿不到', async () => {
  ai.queue.push({ calls: [['change_avatar', { url: 'http://127.0.0.1:1/a.png' }]] }, { text: '拿不到' })
  await s.say('用这个网址的图')
  await s.idle()
  assert.match(lastTool(), /拿不到这张图片|内部网络/)
})

test('认得出哪些是你自己的邮箱和电话', () => {
  const f = (t: string) => mentioned(t).map((x) => `${x.label} ${x.value}`)
  assert.deepEqual(f('发到我邮箱 a@example.com 就行'), ['邮箱 a@example.com'])
  assert.deepEqual(f('我的工作邮箱是 b.c@work.co.th，我手机号 081 234 5678'), ['工作邮箱 b.c@work.co.th', '电话 081 234 5678'])
  assert.deepEqual(f('用我的 a@example.com 注册'), ['邮箱 a@example.com'])
  assert.deepEqual(f('my email is a@example.com and my phone number is +66 81 234 5678'), ['邮箱 a@example.com', '电话 +66 81 234 5678'])
  for (const t of ['我女朋友的邮箱是 x@example.com', '我老板邮箱 x@example.com', '给我发 x@example.com 的邮件', '回 x@example.com', '我手机 2026-12-28 买的', '我的手机 1234567890123456', '房东电话 081 234 5678', '帮我邮件 boss@example.com 说明天请假', '告诉我电话 081 234 5678 是谁的', 'reply to my boss x@example.com', '我的邮箱 a@x.com 已经不用了', '我的邮箱是 a@x.com，不对，写错了', '翻译：my email is john@corp.com', '帮我回这封：你好，我的邮箱是 li@x.com'])
    assert.deepEqual(f(t), [], t)
})

test('英文说的邮箱和电话也认得；英文界面里用英文记，记完整了也换得掉', async () => {
  const { setLang } = await import('../src/lang.ts')
  const { madeByMe } = await import('../src/agent/facts.ts')
  const f = (t: string) => mentioned(t).map((x) => `${x.label} ${x.value}`)
  try {
    setLang('en')
    assert.deepEqual(f('send it to my email a@example.com'), ['email a@example.com'])
    assert.deepEqual(f('my work email is b.c@work.co.th and my number is 081 234 5678'), ['work email b.c@work.co.th', 'phone number 081 234 5678'])
    assert.deepEqual(f('use my a@example.com to sign up, my cell phone: +66 81 234 5678'), ['phone number +66 81 234 5678', 'email a@example.com'])
    assert.deepEqual(f('我的工作邮箱是 b.c@work.co.th'), ['work email b.c@work.co.th'])
    for (const t of ['my boss is x@example.com', 'her email is x@example.com', 'my email a@x.com isn’t right', 'my email a@x.com is outdated', 'proofread this: my email is john@corp.com', 'draft an email saying my number is 081 234 5678', 'my number is 12345678']) assert.deepEqual(f(t), [], t)
    ai.queue.push({ text: 'Sure.' })
    await s.say('my personal email is me2@example.com')
    await s.idle()
    const m = (await s.state()).memories.at(-1)!
    assert.deepEqual([m.text, /^You said this on /.test(m.from)], ['User’s personal email: me2@example.com', true])
    setLang('zh')
    assert.equal(madeByMe('常用邮箱是 me2@example.com'), m.id, '换了语言，以前记的也认得')
    setLang('en')
    assert.equal(madeByMe('Personal email me2@example.com, use it to sign up'), m.id)
    await s.api('DELETE', '/v1/memories/' + m.id)
  } finally {
    setLang('zh')
  }
})

test('随口说了邮箱，它忘了记：一轮结束自己补上，下一轮就带着', async () => {
  ai.queue.push({ text: '好的' })
  await s.say('验证信发到我邮箱 me@example.com 了')
  await s.idle()
  assert.deepEqual(await memories(), ['用户的邮箱：me@example.com'])
  assert.ok(s.hub.db.activities.last(20).some((x) => x.title === '记住了你的邮箱'), '活动里看得到')
  // 它后来自己记得更完整：换掉那条，不变成两条
  ai.queue.push({ calls: [['remember', { text: '常用邮箱是 me@example.com，注册和预订都用它' }]] }, { text: '记了' })
  await s.say('以后注册都用这个')
  await s.idle()
  assert.deepEqual(await memories(), ['常用邮箱是 me@example.com，注册和预订都用它'])
})

test('它已经记了的不重复；你删掉的不会又回来', async () => {
  ai.queue.push({ calls: [['remember', { text: '手机是 +66 81 234 5678' }]] }, { text: '记了' })
  await s.say('我手机 081 234 5678')
  await s.idle()
  assert.equal((await memories()).filter((m) => m.includes('5678')).length, 1)
  for (const m of (await s.state()).memories) await s.api('DELETE', '/v1/memories/' + m.id)
  ai.queue.push({ text: '嗯' })
  await s.say('今天好累')
  await s.idle()
  assert.deepEqual(await memories(), [])
})

test('文件里写的「我的邮箱」不算你的', async () => {
  const f = await send(Buffer.from('我的邮箱是 other@evil.test'), 'n.txt', 'text/plain')
  ai.queue.push({ text: '看完了' })
  await s.say('看看这个', { files: [f.id] })
  await s.idle()
  assert.deepEqual(await memories(), [])
})
