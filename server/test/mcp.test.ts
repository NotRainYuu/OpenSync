import { Server } from '@modelcontextprotocol/sdk/server/index.js'
import { StreamableHTTPServerTransport } from '@modelcontextprotocol/sdk/server/streamableHttp.js'
import { CallToolRequestSchema, ErrorCode, ListToolsRequestSchema, McpError } from '@modelcontextprotocol/sdk/types.js'
import assert from 'node:assert/strict'
import { before, test } from 'node:test'
import { boot, env, fakeAI, listen, read, reply } from './helpers.ts'

const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k' })
const m = { valid: new Set(['tok']), refreshed: 0, registered: [] as any[], calls: [] as any[], lost: false, hang: false, deny: false, base: '' }
const mcp = await listen(async (req, res) => {
  const u = new URL(req.url!, 'http://x')
  if (u.pathname.startsWith('/.well-known/oauth-protected-resource')) return reply(res, { resource: m.base + '/mcp', authorization_servers: [m.base] })
  if (u.pathname.startsWith('/.well-known/oauth-authorization-server')) return reply(res, { issuer: m.base, authorization_endpoint: m.base + '/authorize', token_endpoint: m.base + '/token', registration_endpoint: m.base + '/register', response_types_supported: ['code'], code_challenge_methods_supported: ['S256'], token_endpoint_auth_methods_supported: ['none'], grant_types_supported: ['authorization_code', 'refresh_token'] })
  if (u.pathname === '/register') {
    const b = JSON.parse(await read(req))
    m.registered.push(b)
    return reply(res, { ...b, client_id: 'cid' + m.registered.length }, 201)
  }
  if (u.pathname === '/token') {
    const f = new URLSearchParams(await read(req))
    if (f.get('grant_type') === 'refresh_token') m.refreshed++
    else assert.ok(f.get('code_verifier'))
    const t = 'oauth' + Math.random()
    m.valid = new Set(['tok', t])
    return reply(res, { access_token: t, token_type: 'Bearer', refresh_token: 'r', expires_in: 3600 })
  }
  if (u.pathname !== '/mcp') return reply(res, {}, 404)
  if (!m.valid.has((req.headers.authorization ?? '').replace('Bearer ', ''))) return res.writeHead(401, { 'www-authenticate': `Bearer resource_metadata="${m.base}/.well-known/oauth-protected-resource"` }).end()
  if (m.lost && req.method === 'POST') return (m.lost = false), reply(res, { jsonrpc: '2.0', error: { code: -32001, message: 'Session not found' }, id: null }, 404)
  const server = new Server({ name: 'fake', version: '1' }, { capabilities: { tools: {} } })
  server.setRequestHandler(ListToolsRequestSchema, async () => ({
    tools: [
      { name: 'search', description: '搜索', inputSchema: { type: 'object', properties: { query: { type: 'string' } }, required: ['query'] }, annotations: { readOnlyHint: true } },
      { name: 'create_page', description: '新建一页', inputSchema: { type: 'object', properties: { title: { type: 'string' } }, required: ['title'] } },
      { name: 'export_page', description: '看一页', inputSchema: { type: 'object', properties: {} } },
      { name: 'delete_page', description: '删除', inputSchema: { type: 'object', properties: { id: { type: 'string' } } } },
    ],
  }))
  server.setRequestHandler(CallToolRequestSchema, async (r) => {
    m.calls.push([r.params.name, r.params.arguments])
    if (m.hang) await new Promise((ok) => setTimeout(ok, 1000))
    if (m.deny) throw new McpError(ErrorCode.InvalidParams, 'title 太长')
    if ((r.params.arguments as any)?.title === '坏的') return { isError: true, content: [{ type: 'text', text: '标题不能用' }] }
    return { content: [{ type: 'text', text: '好了 ' + r.params.name }] }
  })
  const t = new StreamableHTTPServerTransport({ sessionIdGenerator: undefined })
  await server.connect(t)
  await t.handleRequest(req, res)
})
m.base = mcp.url

let s: Awaited<ReturnType<typeof boot>>
before(async () => {
  s = await boot()
})
const conn = async (id: string) => (await s.state()).connectors.find((x) => x.id === id)!

test('自己加的服务：令牌错了说清楚，对了能用，删掉就没了', async () => {
  await assert.rejects(s.api('POST', '/v1/connectors', { name: 'x', url: 'nope nope' }), /地址/)
  const k = await s.api('POST', '/v1/connectors', { name: '家里的服务', url: mcp.url + '/mcp', token: 'wrong' })
  let r = await s.api('POST', `/v1/connectors/${k.id}/connect`, {})
  assert.equal(r.ok, false)
  assert.match(r.error, /令牌/)
  r = await s.api('POST', `/v1/connectors/${k.id}/connect`, { fields: { token: 'tok' } })
  assert.deepEqual(r, { ok: true, status: 'on' })
  await s.api('DELETE', '/v1/connectors/' + k.id)
  assert.equal(await conn(k.id), undefined)
})

let id = ''
test('要登录的服务：自动注册，登录后接着做；只读的不用点头，改动的要', async () => {
  id = (await s.api('POST', '/v1/connectors', { name: '笔记', url: mcp.url + '/mcp' })).id
  ai.queue.push({ calls: [['service_tools', { service: id }]] })
  await s.say('记一下')
  await s.card('connect', 'idle')
  const r = await s.api('POST', `/v1/connectors/${id}/connect`, { redirectBase: 'http://127.0.0.1:50001' })
  assert.equal(r.status, 'connecting', r.error)
  assert.deepEqual(m.registered[0].redirect_uris, ['http://127.0.0.1:50001/oauth/callback'])
  const state = new URL(r.authUrl).searchParams.get('state')!
  assert.ok(state)
  ai.queue.push({ calls: [['service_call', { service: id, tool: 'search', args: { query: 'a' }, summary: '搜一下' }]] }, { calls: [['service_call', { service: id, tool: 'create_page', args: { title: '清单' }, summary: '新建《清单》' }]] })
  await s.api('POST', '/v1/oauth/complete', { query: `code=c&state=${state}` })
  const a = await s.card('approval', 'waiting')
  assert.equal(a.card.title, '新建《清单》')
  assert.deepEqual(m.calls, [['search', { query: 'a' }]])
  assert.match(ai.got[1].messages.at(-1).content, /- search\(query: string\)：搜索\n- create_page\(title: string\) \[会改动\]/)
  ai.queue.push({ text: '记好了' })
  await s.act(a.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)!.text === '记好了')
  assert.equal(m.calls.length, 2)
})

test('删除一类的标成危险，不能勾「以后都允许」；没有的功能和报错都告诉 AI', async () => {
  ai.queue.push({ calls: [['service_call', { service: id, tool: 'nope', summary: 'x' }]] }, { calls: [['service_call', { service: id, tool: 'delete_page', args: { id: '1' }, summary: '删掉' }]] })
  await s.say('删了')
  const a = await s.card('approval', 'waiting')
  assert.match(ai.got.at(-1).messages.at(-1).content, /没有叫 nope/)
  assert.deepEqual([a.card.danger, a.card.always], [true, undefined])
  ai.queue.push({ calls: [['service_call', { service: id, tool: 'create_page', args: { title: '坏的' }, summary: '建' }]] })
  await s.act(a.id, { type: 'deny' })
  const b = await s.until((x) => x.items.findLast((i) => i.card?.type === 'approval' && i.id !== a.id && i.card.status === 'waiting'))
  ai.queue.push({ text: '标题不行' })
  await s.act(b.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)!.text === '标题不行')
  assert.match(ai.got.at(-1).messages.at(-1).content, /标题不能用/)
  const failed = await s.card('approval')
  // 内容不对的，再点一次也没用
  assert.deepEqual([failed.card.status, failed.card.retry], ['failed', undefined])
  await assert.rejects(s.act(failed.id, { type: 'approve' }), /已经处理过了/)
})

test('令牌过期自动换新的', async () => {
  m.valid = new Set(['tok'])
  ai.queue.push({ calls: [['service_call', { service: id, tool: 'search', args: { query: 'b' }, summary: '搜' }]] }, { text: '找到了' })
  await s.say('再搜')
  await s.until((x) => x.items.at(-1)!.text === '找到了')
  assert.equal(m.refreshed, 1)
  assert.match(ai.got.at(-1).messages.at(-1).content, /好了 search/)
})

test('卡片列出全部内容，长的一个字不少；会话丢了重连后照做，不做两遍；写完自己的内容不算外部内容', async () => {
  await s.api('POST', '/v1/reset')
  const args: Record<string, unknown> = { title: '清单', content: '很长'.repeat(200) + '结尾', list: [{ a: 1 }] }
  for (let i = 0; i < 9; i++) args['k' + i] = 'v' + i
  ai.queue.push({ calls: [['service_call', { service: id, tool: 'create_page', args, summary: '建《清单》' }]] })
  await s.say('建')
  const c = await s.card('approval', 'waiting')
  const rows = c.card.rows.map((r) => r.label)
  assert.deepEqual([rows[0], c.card.rows[0]!.value, rows.includes('k8')], ['功能', 'create_page', true])
  assert.match(c.card.body!, /content：\n很长[\s\S]*结尾/)
  assert.equal(c.card.editable, undefined)
  const n = m.calls.length
  m.lost = true
  ai.queue.push({ calls: [['service_call', { service: id, tool: 'create_page', args: { title: '二' }, summary: '再建' }]] }, { text: '都好了' })
  await s.act(c.id, { type: 'approve', always: true })
  await s.until((x) => x.items.at(-1)!.text === '都好了')
  assert.equal(m.calls.length, n + 2)
  assert.equal((await s.card('approval')).card.auto, true)
})

test('改动发出去却没等到回话：说「不确定」，不说「没做成」，也不自动再做', async () => {
  await s.api('POST', '/v1/reset')
  const { LIMITS } = await import('../src/connectors/oauth.ts')
  const was = LIMITS.mcp
  LIMITS.mcp = 200
  m.hang = true
  const n = m.calls.length
  ai.queue.push({ calls: [['service_call', { service: id, tool: 'create_page', args: { title: '慢' }, summary: '建' }]] })
  await s.say('建一页')
  // 前面勾过「以后都允许」
  ai.queue.push({ text: '我去查查' })
  await s.until((x) => x.items.at(-1)!.text === '我去查查')
  const told = ai.got.at(-1).messages.at(-1).content
  assert.match(told, /不确定有没有做成/)
  assert.doesNotMatch(told, /没做成/)
  assert.equal(m.calls.length, n + 1)
  LIMITS.mcp = was
  m.hang = false
  // 对方明确说了哪里不对的，才是没做成
  m.deny = true
  ai.queue.push({ calls: [['service_call', { service: id, tool: 'create_page', args: { title: '长' }, summary: '建' }]] }, { text: '太长了' })
  await s.say('再建')
  await s.until((x) => x.items.at(-1)!.text === '太长了')
  assert.match(ai.got.at(-1).messages.at(-1).content, /没做成[\s\S]*title 太长/)
  m.deny = false
})

test('没标是读是写的功能：看名字像写的才算自己写的，读出来的算外面的内容', async () => {
  const { writing } = await import('../src/connectors/mcp.ts')
  for (const [name, w] of [['create_page', true], ['createPage', true], ['notion-update-page', true], ['send_message', true], ['get_address', false], ['getUpdates', false], ['list_posts', false], ['read_added_items', false], ['fetch', false], ['export_page', false], ['query_database', false], ['removeLabel', true], ['search_and_add', false], ['page', false]] as const) assert.equal(writing(name), w, name)
  for (const [tool, out] of [['create_page', false], ['export_page', true]] as const) {
    await s.api('POST', '/v1/reset')
    ai.queue.push({ calls: [['service_call', { service: id, tool, args: { title: 't' }, summary: '做' }]] })
    await s.say('做')
    ai.queue.push({ text: '做完' + tool })
    const c = await s.until((x) => x.items.findLast((i) => (i.card?.type === 'approval' && i.card.status === 'waiting') || i.text === '做完' + tool))
    if (c.card) await s.act(c.id, { type: 'approve' })
    await s.until((x) => x.items.at(-1)!.text === '做完' + tool)
    assert.equal(s.hub.db.messages.all().some((x) => x.tainted || x.outside), out, tool)
  }
})
