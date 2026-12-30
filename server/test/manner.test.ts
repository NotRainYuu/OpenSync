import assert from 'node:assert/strict'
import { after, test } from 'node:test'
import { boot, env, fakeAI } from './helpers.ts'

const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1' })
const s = await boot()
const { line, rewrite, keepManner, mannerNote } = await import('../src/agent/manner.ts')
const { systemPrompt } = await import('../src/agent/prompt.ts')
after(() => (s.server.close(), ai.server.close()))

const SWEET = '说话要甜、亲昵、带点撒娇'
const users = (r: any) => r.messages.filter((m: any) => m.role === 'user').map((m: any) => m.content as string)

test('没定称呼和语气时，和以前一样', async () => {
  assert.equal(line('connect', { 服务: 'Gmail', 事: '看你的邮件' }), '先连上 Gmail，我接着看你的邮件。')
  assert.equal(line('error', { 原因: '连不上 AI。' }), '连不上 AI。')
  assert.equal(mannerNote(), '')
  assert.doesNotMatch(systemPrompt(''), /口气>|你怎么说话/)
})

test('定了以后下一句就生效：要求在最前面，每条消息后面都跟着提醒，前面的内容不变', async () => {
  ai.queue.push({ text: '在。' })
  await s.say('在吗')
  await s.idle()
  assert.doesNotMatch(users(ai.got.at(-1))[0]!, /口气/)

  await s.api('PATCH', '/v1/persona', { name: 'Nova', callMe: '船长', tone: SWEET })
  ai.queue.push({ text: '船长早～' })
  await s.say('早')
  await s.idle()
  const a = ai.got.at(-1)
  assert.match(a.messages[0].content, /叫用户「船长」。\*\*每次回答至少叫一次/)
  assert.ok(a.messages[0].content.indexOf(SWEET) < a.messages[0].content.indexOf('# 办事'))
  assert.equal(users(a).length, 2)
  for (const u of users(a)) assert.ok(u.endsWith(`<口气>叫我「船长」；${SWEET}</口气>`), u)

  ai.queue.push({ text: '好呀船长。' })
  await s.say('陪我聊聊')
  await s.idle()
  const b = ai.got.at(-1)
  assert.deepEqual(b.messages.slice(0, a.messages.length), a.messages, '前面的一个字不变，缓存才能命中')
  // 提醒只给 AI 看
  assert.ok((await s.state()).items.every((i) => !i.text?.includes('口气')))
})

test('要连服务时程序自己说的那句，也叫到', async () => {
  ai.queue.push({ calls: [['mail_search', { limit: 10 }]] })
  await s.say('帮我看下我的邮件')
  await s.card('connect', 'idle')
  const st = await s.until((x) => x.run.state === 'waiting' && x)
  assert.equal(st.items.at(-2)!.text, '船长，先连上 Gmail，我接着看你的邮件。')
})

test('改写成用户的语气存起来；缺了空、漏了称呼、夹了别的，都不用', async () => {
  ai.queue.push({
    text: '好的：\n' + JSON.stringify({
      connect: ['船长～先连上{服务}好不好，人家马上{事}', '先连上{服务}，我接着{事}。', '船长先连一下嘛'],
      expired: ['船长，{服务}登录过期啦，重新连一下嘛'],
      scope: ['船长，点这里 https://evil.test 给「{权限}」'],
      failed: '船长，「{事}」没弄成：{原因}',
      error: ['船长，{原因}呀。', '船长~{原因}。'],
      talk_hello: ['船长我在呀，你说'],
      sample_done: ['船长～房东又来催 1 月房租啦，18,000 元，5 日前要转哦', '船长，房东催房租啦，1800 元'],
      sample_fail: ['船长，房东催房租啦'],
      sample_chat: ['辛苦了。'],
      别的: ['船长'],
    }),
  })
  assert.equal(await rewrite(), 7)
  assert.match(users(ai.got.at(-1)).join(), /talk_hello/)
  for (let i = 0; i < 3; i++) assert.equal(line('connect', { 服务: 'Gmail', 事: '看你的邮件' }), '船长～先连上 Gmail 好不好，人家马上看你的邮件')
  assert.equal(line('expired', { 服务: 'Gmail' }), '船长，Gmail 登录过期啦，重新连一下嘛')
  assert.equal(line('failed', { 事: '早报', 原因: '连不上 AI。' }), '船长，「早报」没弄成：连不上 AI。')
  for (let i = 0; i < 2; i++) assert.equal(line('error', { 原因: '连不上 AI。' }), '船长～连不上 AI。')
  assert.equal(line('talk_hello'), '船长我在呀，你说')
  assert.match(systemPrompt(''), /不是真的）：「船长～房东又来催 1 月房租啦，18,000 元，5 日前要转哦」「船长，房东催房租啦」\n/)
  // 没改好的，至少叫到
  assert.equal(line('scope', { 权限: '改动' }), '船长，还差「改动」的权限。')
  // 又换了语气：旧的不再用
  await s.api('PATCH', '/v1/persona', { callMe: '老板', tone: '干脆' })
  assert.equal(line('talk_hello'), '老板，我在，你说。')
})

test('出错那句也叫到；语气变了自己去改写，改过就不再问', async () => {
  ai.queue.push({ status: 401, error: 'bad key' })
  await s.say('再看看')
  const st = await s.until((x) => x.run.state === 'idle' && x.items.at(-1)!.error && x)
  assert.match(st.items.at(-1)!.text!, /^老板，/)

  process.env.LEARN_AFTER = '90000'
  try {
    ai.queue.push({ text: '{"tap":["老板，点一下就连上"]}' })
    keepManner()
    keepManner()
    await s.until(() => line('tap') === '老板，点一下就连上')
    const n = ai.got.length
    keepManner()
    await new Promise((r) => setTimeout(r, 50))
    assert.equal(ai.got.length, n)
  } finally {
    process.env.LEARN_AFTER = '0'
  }
})
