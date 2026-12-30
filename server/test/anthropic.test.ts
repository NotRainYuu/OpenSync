import assert from 'node:assert/strict'
import { before, test } from 'node:test'
import { boot, env, listen, read, reply } from './helpers.ts'

const got: any[] = []
const queue: any[] = []
const claude = await listen(async (req, res) => {
  if (req.headers['x-api-key'] !== 'sk') return reply(res, { type: 'error', error: { type: 'authentication_error', message: 'invalid x-api-key' } }, 401)
  if (req.url!.startsWith('/v1/models')) return reply(res, { data: [{ id: 'claude-opus-5-6' }, { id: 'claude-haiku-5-5' }] })
  const body = JSON.parse(await read(req))
  got.push(body)
  const t = queue.shift()
  if (t.status) return reply(res, { type: 'error', error: { type: 'invalid_request_error', message: t.error } }, t.status)
  res.writeHead(200, { 'content-type': 'text/event-stream' })
  const send = (e: any) => res.write(`event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`)
  send({ type: 'message_start', message: { usage: { input_tokens: 5, cache_read_input_tokens: 10 } } })
  let i = 0
  if (t.thinking) {
    send({ type: 'content_block_start', index: i, content_block: { type: 'thinking', thinking: '', signature: '' } })
    send({ type: 'content_block_delta', index: i, delta: { type: 'thinking_delta', thinking: t.thinking } })
    send({ type: 'content_block_delta', index: i, delta: { type: 'signature_delta', signature: 'sig' } })
    send({ type: 'content_block_stop', index: i++ })
  }
  if (t.text) {
    send({ type: 'content_block_start', index: i, content_block: { type: 'text', text: '' } })
    for (const p of t.text) send({ type: 'content_block_delta', index: i, delta: { type: 'text_delta', text: p } })
    send({ type: 'content_block_stop', index: i++ })
  }
  for (const [name, args] of t.calls ?? []) {
    send({ type: 'content_block_start', index: i, content_block: { type: 'tool_use', id: 'toolu_' + i, name, input: {} } })
    for (const p of JSON.stringify(args).match(/.{1,4}/g)!) send({ type: 'content_block_delta', index: i, delta: { type: 'input_json_delta', partial_json: p } })
    send({ type: 'content_block_stop', index: i++ })
  }
  if (t.raw) {
    send({ type: 'content_block_start', index: i, content_block: { type: 'tool_use', id: 'toolu_' + i, name: t.raw[0], input: {} } })
    send({ type: 'content_block_delta', index: i, delta: { type: 'input_json_delta', partial_json: t.raw[1] } })
    send({ type: 'content_block_stop', index: i++ })
  }
  send({ type: 'message_delta', delta: { stop_reason: t.stop ?? (t.calls ? 'tool_use' : 'end_turn') }, usage: { output_tokens: 3 } })
  send({ type: 'message_stop' })
  res.end()
})
env()
let s: Awaited<ReturnType<typeof boot>>
before(async () => {
  s = await boot()
})

test('没填密钥：说清楚去哪里填；填好后重试就行', async () => {
  await s.say('你好')
  const st = await s.idle()
  assert.equal(st.ai.configured, false)
  assert.deepEqual(st.items.at(-1)!.error, { code: 'config', action: 'settings' })
  await assert.rejects(s.api('POST', '/v1/ai/models', { preset: 'anthropic', baseUrl: claude.url, apiKey: 'bad' }), (e: any) => e.code === 'auth')
  assert.deepEqual((await s.api('POST', '/v1/ai/models', { preset: 'anthropic', baseUrl: claude.url, apiKey: 'sk' })).models, ['claude-haiku-5-5', 'claude-opus-5-6'])
})

test('检查连接：真的让它用一次工具', async () => {
  queue.push({ thinking: '想', calls: [['get_price', { item: '苹果' }]] }, { text: '苹果 7.35 元。' })
  const r = await s.api('POST', '/v1/ai/test', { preset: 'anthropic', baseUrl: claude.url, apiKey: 'sk', model: 'claude-opus-5-6' })
  assert.equal(r.ok, true, JSON.stringify(r))
  assert.equal(r.checks.length, 4)
  // 检查不会改掉现在的设置
  assert.equal((await s.state()).ai.configured, false)
  queue.push({ text: '苹果大概 5 元。' })
  const bad = await s.api('POST', '/v1/ai/test', { preset: 'anthropic', baseUrl: claude.url, apiKey: 'sk', model: 'claude-opus-5-6' })
  assert.equal(bad.ok, false)
  assert.match(bad.message, /工具/)
  const no = await s.api('POST', '/v1/ai/test', { preset: 'anthropic', baseUrl: claude.url, apiKey: 'nope', model: 'claude-opus-5-6' })
  assert.equal(no.checks[0].ok, false)
})

test('用 Claude：格式对，思考内容原样传回，角色交替，密钥不外露', async () => {
  const a = await s.api('PUT', '/v1/ai', { preset: 'anthropic', baseUrl: claude.url, apiKey: 'sk', model: 'claude-opus-5-6', effort: 'high' })
  assert.equal(a.configured, true)
  assert.doesNotMatch(JSON.stringify(await s.state()), /"sk"/)
  got.length = 0
  queue.push({ thinking: '要查', text: '看看。', calls: [['list_reminders', {}], ['list_reminders', {}]] }, { text: '没有提醒。' })
  await s.say('有提醒吗')
  await s.until((x) => x.items.at(-1)!.text === '没有提醒。')
  assert.equal(got[0].thinking, undefined)
  assert.deepEqual(got[0].output_config, { effort: 'high' })
  assert.equal(got[0].messages[0].role, 'user')
  const m = got[1].messages
  assert.deepEqual(m.map((x: any) => x.role), ['user', 'assistant', 'user'])
  assert.deepEqual(m[1].content.map((x: any) => x.type), ['thinking', 'text', 'tool_use', 'tool_use'])
  assert.equal(m[1].content[0].signature, 'sig')
  assert.deepEqual(m[2].content.map((x: any) => [x.type, x.tool_use_id]), [['tool_result', 'toolu_2'], ['tool_result', 'toolu_3']])
  assert.equal(m[2].content.at(-1).cache_control.type, 'ephemeral')
})

test('系统提示变了以后，旧的思考不再传；对方不认时去掉再试', async () => {
  await s.api('POST', '/v1/memories', { text: '喜欢安静' })
  queue.push({ text: '好' })
  await s.say('嗯')
  await s.until((x) => x.items.at(-1)!.text === '好')
  assert.equal(JSON.stringify(got.at(-1).messages).includes('"thinking"'), false)
  assert.ok(got.at(-1).messages.some((m: any) => m.content.some((c: any) => c.type === 'tool_use')))
  queue.push({ thinking: 'x', calls: [['list_reminders', {}]] }, { status: 400, error: 'messages.5: Invalid `signature` in `thinking` block' }, { text: '行' })
  await s.say('再看')
  await s.until((x) => x.items.at(-1)!.text === '行')
  assert.equal(JSON.stringify(got.at(-2).messages).includes('"thinking"'), true)
  assert.equal(JSON.stringify(got.at(-1).messages).includes('"thinking"'), false)
})

test('拒绝回答、说到一半到了上限，都有交代', async () => {
  queue.push({ stop: 'refusal' })
  await s.say('x')
  let st = await s.idle()
  assert.match(st.items.at(-1)!.text!, /换个说法/)
  queue.push({ text: '前半', stop: 'max_tokens' }, { text: '后半' })
  await s.say('写长的')
  st = await s.until((x) => x.run.state === 'idle' && x)
  assert.match(st.items.slice(-2).map((i) => i.text).join(''), /前半/)
  queue.length = 0
})

test('换地址不会把旧密钥带过去', async () => {
  await assert.rejects(s.api('PUT', '/v1/ai', { preset: 'anthropic', baseUrl: 'https://evil.example', model: 'x' }), /密钥/)
})

test('写到一半到了长度上限：说清楚是太长了，不说成参数没填', async () => {
  await s.api('POST', '/v1/reset')
  const n = got.length
  queue.push({ raw: ['make_app', '{"title":"记账","html":"<!doctype html><html>很长很长'], stop: 'max_tokens' }, { text: '好，我分几次做。' })
  await s.say('做一个记账小工具')
  await s.idle()
  assert.match(JSON.stringify(got[n + 1].messages.at(-1)), /太长了，写到一半/)
})
