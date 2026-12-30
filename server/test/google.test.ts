import assert from 'node:assert/strict'
import { before, beforeEach, test } from 'node:test'
import { boot, env, fakeAI, listen, read, reply, zip } from './helpers.ts'

const ai = await fakeAI()
/** 假的 Google：登录、日历、邮件、硬盘 */
const g = { token: 'at1', n: 1, scope: '', bad: '', sent: [] as any[], patched: [] as any[], created: [] as any[], refreshes: 0, revoked: '', hang: false }
const tz = 'Asia/Bangkok'
const day = new Date(Date.now() + 86400_000 + 7 * 3600_000).toISOString().slice(0, 10)
const events: any[] = [
  { id: 'e1', status: 'confirmed', summary: '过方案', start: { dateTime: `${day}T10:00:00+07:00` }, end: { dateTime: `${day}T11:15:00+07:00` } },
  { id: 'e2', status: 'confirmed', summary: '牙医', location: '微笑牙科', start: { dateTime: `${day}T11:00:00+07:00` }, end: { dateTime: `${day}T11:40:00+07:00` } },
  { id: 'e3', status: 'confirmed', summary: '不去的', start: { dateTime: `${day}T11:00:00+07:00` }, end: { dateTime: `${day}T12:00:00+07:00` }, attendees: [{ self: true, email: 'me', responseStatus: 'declined' }] },
]
const b64 = (s: string) => Buffer.from(s).toString('base64url')
const mails: Record<string, any> = {
  m1: { id: 'm1', threadId: 't1', snippet: '空调师傅周四 &amp; 周五', internalDate: String(Date.now() - 3600_000), labelIds: ['UNREAD', 'INBOX'], payload: { mimeType: 'multipart/alternative', headers: [{ name: 'From', value: '房东 <landlord@example.com>' }, { name: 'Subject', value: '修空调' }, { name: 'Message-ID', value: '<abc@example.com>' }], parts: [{ mimeType: 'text/plain', body: { data: b64('周四 9 点行吗？') } }, { mimeType: 'text/html', body: { data: b64('<p>x</p>') } }] } },
  m2: { id: 'm2', threadId: 't2', snippet: '验证码 123456', internalDate: String(Date.now()), labelIds: ['INBOX'], payload: { mimeType: 'text/plain', headers: [{ name: 'From', value: 'x@example.com' }, { name: 'Subject', value: '你的验证码' }], body: { data: b64('验证码 123456') } } },
}
const google = await listen(async (req, res) => {
  const u = new URL(req.url!, 'http://x')
  if (u.pathname === '/token') {
    const f = new URLSearchParams(await read(req))
    if (g.bad) return reply(res, { error: g.bad }, 400)
    if (f.get('grant_type') === 'refresh_token') {
      g.refreshes++
      await new Promise((r) => setTimeout(r, 30))
      assert.equal(f.get('refresh_token'), 'rt')
      g.token = 'at' + ++g.n
      return reply(res, { access_token: g.token, expires_in: 3600 })
    }
    assert.ok(f.get('code_verifier'))
    return reply(res, { access_token: g.token, refresh_token: 'rt', expires_in: 3600, ...(g.scope ? { scope: g.scope } : {}) })
  }
  if (u.pathname === '/revoke') return (g.revoked = new URLSearchParams(await read(req)).get('token') ?? ''), reply(res, {})
  if (req.headers.authorization !== 'Bearer ' + g.token) return reply(res, { error: { message: 'Invalid Credentials' } }, 401)
  if (u.pathname === '/oauth2/v3/userinfo') return reply(res, { email: 'me@example.com' })
  if (u.pathname.endsWith('/calendarList')) return reply(res, { items: [{ id: 'me@example.com', summary: '我', primary: true }, { id: 'hol#x', summary: '节日', selected: true }, { id: 'off', summary: '没勾的' }] })
  if (u.pathname.includes('/calendars/hol')) return reply(res, { error: { message: 'boom' } }, 500)
  const ev = /\/calendars\/primary\/events(?:\/(\w+))?$/.exec(u.pathname)
  if (ev) {
    if (req.method === 'GET' && !ev[1]) return reply(res, { items: events.filter((e) => Date.parse(e.end.dateTime) > Date.parse(u.searchParams.get('timeMin')!) && Date.parse(e.start.dateTime) < Date.parse(u.searchParams.get('timeMax')!)) })
    const e = events.find((e) => e.id === ev[1])
    if (req.method === 'POST') {
      const b = JSON.parse(await read(req))
      g.created.push(b)
      if (g.hang) return void res.destroy()
      return reply(res, { id: 'new', status: 'confirmed', summary: b.summary, start: { dateTime: b.start.dateTime + '+07:00' }, end: { dateTime: b.end.dateTime + '+07:00' } })
    }
    if (!e) return reply(res, { error: { message: 'Not Found' } }, 404)
    if (req.method === 'PATCH') {
      const b = JSON.parse(await read(req))
      g.patched.push(b)
      if (e.status === 'cancelled') return reply(res, { ...e, ...b, start: e.start, end: e.end })
      return reply(res, { ...e, ...b, start: { dateTime: b.start.dateTime + '+07:00' }, end: { dateTime: b.end.dateTime + '+07:00' } })
    }
    return reply(res, e)
  }
  if (u.pathname.endsWith('/messages/send')) {
    g.sent.push(JSON.parse(await read(req)))
    return reply(res, { id: 's' })
  }
  if (u.pathname.endsWith('/messages')) return reply(res, { messages: Object.keys(mails).map((id) => ({ id })) })
  const m = /\/messages\/(\w+)$/.exec(u.pathname)
  if (m) return mails[m[1]!] ? reply(res, mails[m[1]!]) : reply(res, { error: { message: 'nope' } }, 404)
  if (u.pathname.endsWith('/drive/v3/files')) return reply(res, { files: [{ id: 'f1', name: '预算', mimeType: 'application/vnd.google-apps.spreadsheet', modifiedTime: new Date().toISOString() }] })
  if (u.pathname.endsWith('/files/f1/export')) return res.writeHead(200, { 'content-type': 'application/octet-stream' }).end(zip({ 'xl/workbook.xml': '<sheet name="一月"/><sheet name="二月"/>', 'xl/worksheets/sheet1.xml': '<row><c t="str"><v>房租</v></c><c><v>9000</v></c></row>', 'xl/worksheets/sheet2.xml': '<row><c t="str"><v>水电</v></c></row>' }))
  if (u.pathname.endsWith('/files/f1')) return reply(res, { id: 'f1', name: '预算', mimeType: 'application/vnd.google-apps.spreadsheet', modifiedTime: new Date().toISOString() })
  reply(res, { error: { message: 'unknown ' + u.pathname } }, 404)
})
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k', GOOGLE_API_URL: google.url, GOOGLE_TOKEN_URL: google.url + '/token', GOOGLE_AUTH_URL: google.url + '/auth', GOOGLE_REVOKE_URL: google.url + '/revoke' })

let s: Awaited<ReturnType<typeof boot>>
const APP = { clientId: 'x.apps.googleusercontent.com', clientSecret: 's' }
const login = async (id: string, more: object = {}, answer: Record<string, string> = { code: 'c' }) => {
  const r = await s.api('POST', `/v1/connectors/${id}/connect`, { redirectBase: 'http://127.0.0.1:55123', ...more })
  assert.equal(r.ok, true, r.error)
  assert.equal(r.status, 'connecting')
  const u = new URL(r.authUrl)
  return { u, done: () => s.api('POST', '/v1/oauth/complete', { query: '?' + new URLSearchParams({ state: u.searchParams.get('state')!, ...answer }) }) }
}
before(async () => {
  s = await boot()
  await s.api('PATCH', '/v1/prefs', { timezone: tz })
})
beforeEach(async () => {
  assert.equal(ai.queue.length, 0)
  await s.api('POST', '/v1/reset')
  ai.got.length = g.sent.length = g.patched.length = g.created.length = 0
  g.bad = g.scope = ''
})
const c = async (id: string) => (await s.state()).connectors.find((x) => x.id === id)!

test('第一次要填应用信息；填错了说清楚是哪一栏', async () => {
  assert.ok((await c('googlecalendar')).setup)
  const r = await s.api('POST', '/v1/connectors/googlecalendar/connect', { redirectBase: 'http://127.0.0.1:55123', fields: { clientId: 'abc', clientSecret: 's' } })
  assert.deepEqual([r.ok, r.field], [false, 'clientId'])
  await assert.rejects(s.api('POST', '/v1/connectors/googlecalendar/connect', { redirectBase: 'https://evil.example', fields: APP }), /回调地址/)
})

test('对话里弹卡片 → 登录 → 接着查日程，标出撞上的', async () => {
  ai.queue.push({ calls: [['calendar_list', { from: day, to: day, show: true }]] })
  await s.say('明天有什么安排')
  await s.card('connect', 'idle')
  const { u, done } = await login('googlecalendar', { fields: APP })
  assert.equal(u.searchParams.get('redirect_uri'), 'http://127.0.0.1:55123/oauth/callback')
  assert.match(u.searchParams.get('scope')!, /calendar/)
  assert.equal(u.searchParams.get('code_challenge_method'), 'S256')
  assert.equal((await s.card('connect')).card.status, 'connecting')
  ai.queue.push({ text: '两件事撞上了。' })
  await done()
  const st = await s.until((x) => x.items.at(-1)!.text === '两件事撞上了。' && x)
  const con = st.connectors.find((x) => x.id === 'googlecalendar')!
  assert.deepEqual([con.status, con.account, con.setup, con.granted], ['on', 'me@example.com', undefined, ['read', 'write']])
  const agenda = st.items.find((i) => i.card?.type === 'agenda')!.card as any
  assert.deepEqual(agenda.items.map((e: any) => [e.title, !!e.clash]), [['过方案', true], ['牙医', true]])
  assert.match(ai.got.at(-1).messages.at(-1).content, /\[e2\][^\n]*牙医/)
  assert.doesNotMatch(ai.got.at(-1).messages.at(-1).content, /不去的/)
  // 有的模型会再查一遍：同一张卡片不出现两次
  assert.match(ai.got.at(-1).messages.at(-1).content, /卡片已经显示给用户了/)
  ai.queue.push({ calls: [['calendar_list', { from: day, to: day, show: true }]] }, { calls: [['calendar_list', { from: day, to: day, show: true }]] }, { text: '还是那两件。' })
  await s.say('再看看')
  const again = await s.until((x) => x.items.at(-1)!.text === '还是那两件。' && x)
  assert.equal(again.items.filter((i) => i.card?.type === 'agenda').length, 2)
  await assert.rejects(done(), /过期/)
})

test('改时间：没说结束时间就保持原来的长度，卡片上有原来的时间', async () => {
  ai.queue.push({ calls: [['calendar_update', { id: 'e2', start: `${day}T15:30` }]] })
  await s.say('牙医改到三点半')
  const a = await s.card('approval', 'waiting')
  const time = a.card.rows.find((r) => r.was)!
  assert.match(time.was!, /11:00/)
  assert.match(time.value, /15:30/)
  ai.queue.push({ text: '改好了' })
  await s.act(a.id, { type: 'approve' })
  await s.idle()
  assert.deepEqual([g.patched[0].start.dateTime, g.patched[0].end.dateTime, g.patched[0].start.timeZone], [`${day}T15:30:00`, `${day}T16:10:00`, tz])
})

test('令牌快过期：几件事同时用也只换一次', async () => {
  const { setSecret, getSecret } = await import('../src/db.ts')
  setSecret('token:main:googlecalendar', { ...getSecret<any>('token:main:googlecalendar'), expires: Date.now() - 1 })
  g.refreshes = 0
  ai.queue.push({ calls: [['calendar_list', { from: day }], ['calendar_list', { from: day, to: day }]] }, { text: '好' })
  await s.say('日程')
  await s.idle()
  assert.equal(g.refreshes, 1)
  assert.match(ai.got.at(-1).messages.at(-1).content, /牙医/)
})

test('登录真的失效了：下一次调用弹重新连接，连好接着做', async () => {
  const { setSecret, getSecret } = await import('../src/db.ts')
  setSecret('token:main:googlecalendar', { ...getSecret<any>('token:main:googlecalendar'), expires: 0 })
  g.bad = 'invalid_grant'
  ai.queue.push({ calls: [['calendar_list', { from: day }]] }, { calls: [['calendar_list', { from: day }]] })
  await s.say('日程')
  const k = await s.card('connect')
  assert.equal(k.card.status, 'expired')
  assert.equal((await c('googlecalendar')).status, 'expired')
  g.bad = ''
  ai.queue.push({ text: '好了' })
  await (await login('googlecalendar')).done()
  await s.until((x) => x.items.at(-1)!.text === '好了')
})

test('在 Google 页面上点了拒绝，或没勾权限', async () => {
  ai.queue.push({ calls: [['mail_search', {}]] })
  await s.say('看邮件')
  const k = await s.card('connect', 'idle')
  await assert.rejects((await login('gmail', {}, { error: 'access_denied' })).done(), /拒绝/)
  assert.equal((await s.card('connect')).card.status, 'failed')
  g.scope = 'openid email'
  await assert.rejects((await login('gmail')).done(), /没有勾选/)
  assert.equal((await c('gmail')).status, 'off')
  await s.api('POST', '/v1/connectors/gmail/cancel')
  assert.equal((await s.card('connect')).id, k.id)
  g.scope = ''
  ai.queue.push({ text: '有一封' })
  await (await login('gmail')).done()
  await s.until((x) => x.items.at(-1)!.text === '有一封')
  const got = ai.got.at(-1).messages.at(-1).content
  assert.match(got, /房东[\s\S]*周四 & 周五/)
  assert.doesNotMatch(got, /123456/)
})

test('回信：能改正文，5 秒内能撤回，发出去的带着原来的会话', async () => {
  ai.queue.push({ calls: [['mail_send', { to: 'landlord@example.com', subject: '回复：修空调', body: '原文', reply_to: 'm1' }]] })
  await s.say('回他')
  const a = await s.card('approval', 'waiting')
  assert.equal(a.card.editable, true)
  await s.act(a.id, { type: 'approve', body: '改过的' })
  const sending = await s.card('approval', 'sending')
  assert.ok(sending.card.undoUntil! > Date.now() + 3000)
  await s.act(a.id, { type: 'undo' })
  const back = await s.card('approval', 'waiting')
  assert.equal(back.card.body, '改过的')
  // 改回和最初一样的，卡片上也要跟着变回去：别的设备看到的就是要发的
  await s.act(a.id, { type: 'approve', body: '原文' })
  assert.equal((await s.card('approval', 'sending')).card.body, '原文')
  await s.act(a.id, { type: 'undo' })
  await s.card('approval', 'waiting')
  assert.equal(g.sent.length, 0)
  ai.queue.push({ text: '发了' })
  await s.act(a.id, { type: 'approve', body: '改过的' })
  await s.until((x) => x.items.at(-1)!.text === '发了', 8000)
  const raw = Buffer.from(g.sent[0].raw, 'base64url').toString()
  assert.equal(g.sent[0].threadId, 't1')
  assert.match(raw, /In-Reply-To: <abc@example.com>/)
  assert.match(Buffer.from(raw.split('\r\n\r\n')[1]!, 'base64').toString(), /改过的/)
  await assert.rejects(s.act(a.id, { type: 'undo' }), /来不及/)
})

test('地址写错不会弹卡片，让 AI 先去找', async () => {
  ai.queue.push({ calls: [['mail_send', { to: '房东', subject: 'x', body: 'y' }]] }, { text: '地址是？' })
  await s.say('写信给房东')
  const st = await s.idle()
  assert.equal(st.items.some((i) => i.card?.type === 'approval'), false)
  assert.match(ai.got.at(-1).messages.at(-1).content, /不是邮箱地址/)
})

test('硬盘：找文件、读表格', async () => {
  ai.queue.push({ calls: [['drive_search', { query: "预算 'x" }]] })
  await s.say('找预算')
  await s.card('connect', 'idle')
  ai.queue.push({ calls: [['drive_read', { id: 'f1' }]] }, { text: '房租 9000' })
  await (await login('googledrive')).done()
  await s.until((x) => x.items.at(-1)!.text === '房租 9000')
  assert.match(ai.got.at(-1).messages.at(-1).content, /工作表「一月」\n房租 \| 9000\n\n工作表「二月」\n水电/)
})

const waiting = (not: string[] = []) => s.until((x) => x.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting' && !not.includes(i.id)))
test('Google 没回话：说「不确定」，不说「没做成」；已经删掉的日程，改和删都直说', async () => {
  g.hang = true
  ai.queue.push({ calls: [['calendar_create', { title: '跑步', start: day + 'T07:00' }]] })
  await s.say('加个跑步')
  const a = await waiting()
  ai.queue.push({ text: '我查一下' })
  await s.act(a.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)!.text === '我查一下')
  const told = ai.got.at(-1).messages.at(-1).content
  assert.match(told, /Google 没有回话，不确定有没有做成/)
  assert.doesNotMatch(told, /没做成/)
  assert.equal(g.created.length, 1)
  g.hang = false
  events.push({ ...events[1], id: 'e9', summary: '删掉的', status: 'cancelled' })
  ai.queue.push({ calls: [['calendar_update', { id: 'e9', start: day + 'T16:00' }], ['calendar_delete', { id: 'e9' }]] }, { text: '已经没有了' })
  await s.say('改一下')
  await s.until((x) => x.items.at(-1)!.text === '已经没有了')
  assert.match(ai.got.at(-1).messages.map((m: any) => m.content).join('\n'), /已经被删掉了[\s\S]*已经删掉了/)
  assert.equal(g.patched.length, 0)
  // 卡片还开着时被别人删掉的
  events.at(-1).status = 'confirmed'
  ai.queue.push({ calls: [['calendar_update', { id: 'e9', start: day + 'T16:00' }]] })
  await s.say('再改')
  const b = await waiting([a.id])
  events.at(-1).status = 'cancelled'
  ai.queue.push({ text: '没改成' })
  await s.act(b.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)!.text === '没改成')
  assert.match(ai.got.at(-1).messages.at(-1).content, /已经被删掉了/)
  events.pop()
})

test('在 Google 那边删掉了应用：能重新填；填好一次，另外两个服务马上不用再填', async () => {
  const seen: any[] = []
  const off = s.hub.subscribe(Number.MAX_SAFE_INTEGER, (e: any) => e.type === 'connector' && seen.push(e.connector))
  const { getSecret, setSecret } = await import('../src/db.ts')
  assert.equal((await c('googlecalendar')).setup, undefined)
  const { tokenKey } = await import('../src/connectors/oauth.ts')
  setSecret(tokenKey('googledrive'), { ...getSecret<any>(tokenKey('googledrive')), expires: 0 })
  g.bad = 'deleted_client'
  ai.queue.push({ calls: [['drive_search', { query: 'x' }]] }, { calls: [['drive_search', { query: 'x' }]] })
  await s.say('找文件')
  await s.card('connect', 'expired')
  assert.ok((await c('googledrive')).setup, '要能重新填')
  assert.ok(seen.some((x) => x.id === 'gmail' && x.setup), '另外两个也要告诉界面')
  g.bad = ''
  seen.length = 0
  ai.queue.push({ text: '好了' })
  await (await login('googledrive', { fields: APP })).done()
  await s.until((x) => x.items.at(-1)!.text === '好了')
  assert.ok(seen.some((x) => x.id === 'gmail' && !x.setup))
  assert.ok(seen.some((x) => x.id === 'googlecalendar' && !x.setup))
  off()
})

test('密钥填错：清掉，重新让你填', async () => {
  await s.api('POST', '/v1/connectors/googledrive/disconnect')
  g.bad = 'invalid_client'
  await assert.rejects((await login('googledrive')).done(), /密钥不对/)
  assert.ok((await c('googledrive')).setup)
  g.bad = ''
})

test('断开：还有别的 Google 服务在用时不收回授权，最后一个才收回', async () => {
  g.revoked = ''
  await s.api('POST', '/v1/connectors/gmail/disconnect')
  assert.equal(g.revoked, '')
  await s.api('POST', '/v1/connectors/googlecalendar/disconnect')
  assert.equal(g.revoked, 'rt')
  assert.deepEqual([(await c('googlecalendar')).status, (await c('googlecalendar')).account], ['off', undefined])
  // 全断开了，再连时能看到并改掉原来填的
  assert.ok((await c('googlecalendar')).setup)
})
