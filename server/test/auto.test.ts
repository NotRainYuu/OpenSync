import assert from 'node:assert/strict'
import { createServer } from 'node:net'
import type { AddressInfo } from 'node:net'
import { before, beforeEach, test } from 'node:test'
import { boot, env, fakeAI } from './helpers.ts'

/** 你点一下同意，它自己去把服务连上。真的服务器、假的 AI、假的电脑、假的邮箱 */
const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k' })
const SECRET = 'abcdefghijklcode'
const logins: string[] = []
/** 邮箱那边慢慢才回话 */
let slow = false
const imap = createServer((s) => {
  s.on('error', () => {})
  const w = (x: string) => s.write(x + '\r\n')
  w('* OK [CAPABILITY IMAP4rev1] ready')
  let buf = ''
  s.on('data', (d) => {
    buf += d
    for (let i; (i = buf.indexOf('\r\n')) >= 0; buf = buf.slice(i + 2)) {
      const [, tag, cmd = '', rest = ''] = /^(\S+) (UID \w+|\w+) ?(.*)$/i.exec(buf.slice(0, i)) ?? []
      const c = cmd.toUpperCase()
      if (c === 'LOGIN') {
        logins.push(rest)
        if (slow) return void setTimeout(() => w(`${tag} OK done`), 250)
        if (!rest.includes(SECRET)) return w(`${tag} NO [AUTHENTICATIONFAILED] LOGIN failed`)
      }
      if (c === 'CAPABILITY') w('* CAPABILITY IMAP4rev1')
      if (c === 'LIST') w('* LIST (\\HasNoChildren) "/" INBOX')
      if (c === 'EXAMINE' || c === 'SELECT') w('* 0 EXISTS\r\n* OK [UIDVALIDITY 1] ok\r\n* OK [UIDNEXT 9] ok')
      if (c === 'UID SEARCH') w('* SEARCH')
      w(`${tag} OK done`)
      if (c === 'LOGOUT') s.end()
    }
  })
})
await new Promise<void>((ok) => imap.listen(0, '127.0.0.1', ok))
imap.unref()
const smtp = createServer((s) => {
  s.on('error', () => {})
  s.write('220 hi\r\n')
  s.on('data', (d) => s.write(/^EHLO/i.test(String(d)) ? '250-hi\r\n250 AUTH PLAIN\r\n' : /^AUTH/i.test(String(d)) ? '235 ok\r\n' : '221 bye\r\n'))
})
await new Promise<void>((ok) => smtp.listen(0, '127.0.0.1', ok))
smtp.unref()
process.env.GMAIL_IMAP = `127.0.0.1:${(imap.address() as AddressInfo).port}`
process.env.GMAIL_SMTP = `127.0.0.1:${(smtp.address() as AddressInfo).port}`

let s: Awaited<ReturnType<typeof boot>>
const APP = 'https://myaccount.google.com/apppasswords'
const chrome = { id: 'w1', title: 'Google Chrome', app: 'Google Chrome', exe: 'chrome.exe', active: true }
let title = ''
let nodes: any[] = []
const did: string[] = []
const page = (t: string, url: string, ...more: any[]) => {
  title = `${t} - Google Chrome`
  nodes = [{ ref: 'e1', role: '网页', name: t, value: url, depth: 0 }, ...more]
}
const win = () => ({ ...chrome, title })
const form = () => page('应用专用密码', APP, { ref: 'e2', role: '按钮', name: 'Google 账号：小雨 (yu@gmail.com)', depth: 1 }, { ref: 'e3', role: '输入框', name: '应用名称', value: '', depth: 1 }, { ref: 'e4', role: '按钮', name: '创建', depth: 1 }, { ref: 'e5', role: '按钮', name: '删除 旧手机', depth: 1 })
const ops: Record<string, (a: any) => unknown> = {
  allow: () => ({ allowed: true }),
  windows: () => ({ windows: [win()], idle: 0, locked: false }),
  begin: () => ({}),
  end: () => ({}),
  shot: () => (did.push('拍图'), { jpeg: Buffer.from('ffd8ffe000104a46494600', 'hex').toString('base64'), w: 9, h: 6 }),
  look: () => ({ window: win(), kind: 'uia', nodes }),
  aim: (a) => ({ node: nodes.find((n) => n.ref === a.ref), window: win(), around: '应用专用密码', real: true, place: title }),
  open: (a) => {
    did.push('打开 ' + a.url)
    if (a.url === APP) page('登录', 'https://accounts.google.com/v3/signin/challenge/pwd', { ref: 'e9', role: '输入框', name: '输入您的密码', secret: true, depth: 1 })
    else page('别的', a.url, { ref: 'e4', role: '按钮', name: '发布', depth: 1 })
    return { window: 'w1' }
  },
  step: (a) => {
    did.push(`${a.do} ${a.ref} ${a.text ?? ''}`.trim())
    if (a.do === 'type') nodes.find((n) => n.ref === a.ref).value = a.text
    if (a.do === 'click' && a.ref === 'e4' && title.startsWith('应用')) nodes = [...nodes, ...['abcd', ' ', 'efgh', ' ', 'ijkl', ' ', 'code'].map((name, i) => ({ ref: `e${20 + i}`, role: '文字', name, depth: 2 }))]
    return {}
  },
}
before(async () => {
  s = await boot()
  const { WAIT } = await import('../src/tools/pc.ts')
  WAIT.every = 40
  const r = await fetch(`${s.url}/v1/pc/jobs?name=${encodeURIComponent('书房的电脑')}&allow=1`, { headers: { authorization: 'Bearer test-token' } })
  void (async () => {
    let left = ''
    for await (const c of r.body!.pipeThrough(new TextDecoderStream())) {
      const lines = (left + c).split('\n')
      left = lines.pop()!
      for (const l of lines.filter(Boolean)) {
        const j = JSON.parse(l)
        if (!j.cancel) await s.api('POST', '/v1/pc/result', { id: j.id, ok: true, value: ops[j.op]!(j.args) })
      }
    }
  })().catch(() => {})
  // Google 只能在电脑上弄：电脑没让它操控之前，没有「同意」这个按钮，点了也说清楚
  assert.equal((await gmail()).setup!.auto, undefined)
  assert.match((await agree()).error, /平常用的浏览器/)
  const told: any[] = []
  const off = s.hub.subscribe(s.hub.seq, (e: any) => told.push(e))
  await s.api('POST', '/v1/connectors/pc/connect', { granted: ['read', 'write', 'run'] })
  assert.ok((await gmail()).setup!.auto)
  off()
  assert.ok(told.some((e) => e.type === 'connector' && e.connector.id === 'gmail' && e.connector.setup.auto), '马上告诉客户端')
})
beforeEach(async () => {
  assert.equal(ai.queue.length, 0, '上一个测试还有没用掉的回答')
  await s.api('POST', '/v1/reset')
  did.length = ai.got.length = logins.length = 0
})
const gmail = async () => (await s.state()).connectors.find((c) => c.id === 'gmail')!
const agree = (id = 'gmail') => s.api('POST', `/v1/connectors/${id}/connect`, { auto: true, granted: ['read', 'write'] })
const act = (...steps: object[]): [string, object] => ['pc_act', { goal: '建密码', steps }]
const open: [string, object] = ['pc_open', { url: APP }]

test('点一下同意：它自己打开、等你输密码、建好、连上，原来的事接着做；密码 AI 一次也没见过，也没弹别的卡片', async () => {
  assert.ok((await gmail()).setup!.auto!.length >= 2)
  ai.queue.push({ calls: [['mail_search', { limit: 5 }]] })
  await s.say('看看我的邮件')
  await s.card('connect', 'idle')
  ai.queue.push(
    { text: '我去把 Gmail 连上。', calls: [open] },
    { text: '在打开的页面输一下 Google 密码。', calls: [['pc_wait', { what: '输 Google 密码' }]] },
    { calls: [act({ do: 'type', ref: 'e3', text: 'Agent' }, { do: 'click', ref: 'e4' })] },
    (b) => {
      const seen = b.messages.at(-1).content as string
      assert.match(seen, /〔密钥1〕/)
      return { calls: [['connect_finish', { service: 'gmail', fields: [{ id: 'email', value: 'yu@gmail.com' }, { id: 'password', value: '〔密钥1〕' }] }]] }
    },
    { text: '连好了。' },
    { text: '最近没有新邮件。' },
  )
  assert.deepEqual(await agree(), { ok: true, status: 'connecting' })
  await s.card('connect', 'connecting')
  await s.until(() => did.length && title.startsWith('登录'))
  await new Promise((r) => setTimeout(r, 150))
  assert.deepEqual(did.filter((x) => x !== '拍图'), ['打开 ' + APP], '你没输完，它不往下做')
  form()
  await s.until((x) => x.run.state === 'idle' && x.connectors.find((c) => c.id === 'gmail')!.status === 'on' && x.items.at(-1)!.text === '最近没有新邮件。')
  const st = await s.state()
  assert.equal((await gmail()).account, 'yu@gmail.com')
  assert.ok(logins.every((l) => l.includes(SECRET)))
  assert.ok(!st.items.some((i) => i.card?.type === 'approval'), '同意过了，不再一步一步问')
  assert.equal((st.items.find((i) => i.card?.type === 'connect')!.card as any).status, 'on')
  const all = JSON.stringify(ai.got)
  // 等着连接的那件事拿到了结果
  assert.match(ai.got.at(-1).messages.findLast((m: any) => m.role === 'user').content, /找邮件|邮件/)
  assert.ok(!all.includes(SECRET) && !all.includes('abcd efgh') && !/"efgh"|\] efgh/.test(all), 'AI 没见过密码')
  const at = did.indexOf('click e4')
  assert.ok(!did.slice(at).includes('拍图'), '密码在画面上时不拍')

  // 连完就作废：同一页上再点，照平常的规矩来；页面还开着，密码照样看不到
  ai.queue.push({ calls: [['pc_look', {}]] }, { text: '看了' })
  await s.say('看看屏幕')
  await s.idle()
  assert.ok(!JSON.stringify(ai.got.at(-1)).includes('abcd efgh'))
  ai.queue.push({ calls: [['connect_finish', { service: 'gmail', fields: [] }]] }, { text: '不行' })
  await s.say('再连一次')
  await s.idle()
  assert.match(ai.got.at(-1).messages.at(-1).content, /没有同意/)
  await s.api('POST', '/v1/connectors/gmail/disconnect')
})

test('同意只管那几个网页：删东西照样问，别的网站照样问', async () => {
  form()
  ai.queue.push({ calls: [['pc_look', {}]] }, { calls: [act({ do: 'click', ref: 'e5' })] })
  await agree()
  const c = await s.card('approval', 'waiting')
  assert.match(c.card.title, /删除/)
  ai.queue.push({ calls: [['pc_open', { url: 'https://other.example/' }], act({ do: 'click', ref: 'e4' })] })
  await s.act(c.id, { type: 'deny' })
  const d = await s.until((x) => x.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting' && i.id !== c.id))
  assert.match((d.card as any).title, /发布/)
  assert.ok(!did.some((x) => x.startsWith('click')))
  ai.queue.push({ calls: [['connect_finish', { service: 'gmail', failed: '你的账号没开两步验证' }]] }, { text: '先开两步验证。' })
  await s.act(d.id, { type: 'deny' })
  await s.until((x) => x.run.state === 'idle' && !ai.queue.length)
  const g = await gmail()
  assert.deepEqual([g.status, g.error], ['off', '你的账号没开两步验证'])
})

test('按停止、点取消：都收得干净，还能自己填', async () => {
  form()
  ai.queue.push({ calls: [['pc_wait', { what: '确认' }]] })
  await agree()
  await s.until((x) => x.run.state === 'tool')
  await s.api('POST', '/v1/run/stop')
  await s.until((x) => x.connectors.find((c) => c.id === 'gmail')!.status === 'off')
  assert.match((await gmail()).error!, /按了停止/)
  assert.deepEqual(await s.api('POST', '/v1/connectors/gmail/connect', { fields: { email: 'yu@gmail.com', password: 'abcd efgh ijkl code' } }), { ok: true, status: 'on' })
  await s.api('POST', '/v1/connectors/gmail/disconnect')

  ai.queue.push({ text: '先问你一句：哪个账号？' })
  await agree()
  await s.until((x) => x.run.state === 'idle' && !ai.queue.length)
  assert.equal((await gmail()).status, 'connecting')
  await s.api('POST', '/v1/connectors/gmail/cancel')
  assert.equal((await gmail()).status, 'off')
})

test('网址和标题没变、里面换了（扫完码）：也算往下走了；刚好已经输完的，马上接着', async () => {
  page('Telegram Web', 'https://web.telegram.org/k/', ...['用手机扫码登录', '打开设置', '设备', '连接桌面设备'].map((name, i) => ({ ref: `e${i + 2}`, role: '文字', name, depth: 1 })))
  let seen = ''
  ai.queue.push({ calls: [['pc_wait', { what: '扫码' }]] }, (b) => ((seen = b.messages.at(-1).content), { text: '好' }))
  await s.say('等我扫码')
  await s.until((x) => x.run.state === 'tool')
  await new Promise((r) => setTimeout(r, 120))
  page('Telegram Web', 'https://web.telegram.org/k/', ...['聊天', '小王', '晚上见'].map((name, i) => ({ ref: `e${i + 9}`, role: '文字', name, depth: 1 })))
  await s.until((x) => x.run.state === 'idle' && !ai.queue.length)
  assert.match(seen, /往下走了[\s\S]*小王/)

  page('登录', 'https://a.example/login', { ref: 'e2', role: '输入框', name: '密码', secret: true, depth: 1 })
  ai.queue.push({ calls: [['pc_look', {}]] }, () => (page('登录', 'https://a.example/login', { ref: 'e3', role: '文字', name: '欢迎回来', depth: 1 }), { calls: [['pc_wait', { what: '输密码' }]] }), (b) => ((seen = b.messages.at(-1).content), { text: '好' }))
  await s.say('登录')
  await s.until((x) => x.run.state === 'idle' && !ai.queue.length)
  assert.match(seen, /往下走了[\s\S]*欢迎回来/)
})

test('正在试登录的时候按了停止：连上了也不算数，不会又变回「正在连」', async () => {
  form()
  nodes.push({ ref: 'e20', role: '文字', name: 'abcd efgh ijkl code', depth: 2 })
  const { hub } = s
  slow = true
  ai.queue.push({ calls: [['pc_look', {}]] }, { calls: [['connect_finish', { service: 'gmail', fields: [{ id: 'email', value: 'yu@gmail.com' }, { id: 'password', value: '〔密钥1〕' }] }]] })
  await agree()
  assert.equal(hub.linking, 'gmail')
  await s.until(() => logins.length)
  await s.api('POST', '/v1/run/stop')
  slow = false
  await new Promise((r) => setTimeout(r, 500))
  const g = await gmail()
  assert.deepEqual([g.status, g.linking], ['off', undefined])
  assert.match(g.error!, /按了停止/)
})

test('Google 的登录页：不在它自己的浏览器里登录', async () => {
  const { noGoogle } = await import('../src/tools/browser.ts')
  for (const u of ['https://accounts.google.com/v3/signin/identifier?continue=x', 'https://accounts.google.com/v3/signin/rejected', 'https://accounts.google.com/ServiceLogin', 'https://accounts.google.com/o/oauth2/v2/auth?client_id=x']) assert.ok(noGoogle(u), u)
  for (const u of ['https://www.google.com/search?q=x', 'https://accounts.google.com.evil.test/v3/signin', 'https://github.com/login', '']) assert.ok(!noGoogle(u), u)
})

test('不会自己连的服务，照旧填表', async () => {
  const all = (await s.state()).connectors
  assert.equal(all.find((c) => c.id === 'phone')!.setup!.auto, undefined)
  assert.match((await s.api('POST', '/v1/connectors/phone/connect', { auto: true })).error, /照着填/)
})

test('哪些算同意过：网址要对得上，花钱的、围栏拦的不算；BotFather 以外的人不发', async () => {
  const { covered, dropPass, grantPass, real, stash } = await import('../src/agent/pass.ts')
  const p = { granted: [], until: Date.now() + 1000, got: new Map() }
  grantPass({ ...p, id: 'github', pages: [/^https:\/\/github\.com\/(login|settings\/personal-access-tokens)(\/|$)/], keys: [/\bgithub_pat_\w{20,}/g] })
  assert.ok(covered('https://github.com/settings/personal-access-tokens/new?x=1'))
  for (const u of ['https://github.com/loginfoo/x', 'http://github.com/login', 'https://github.com.evil.test/login', 'https://a@github.com/login', 'https://evil.test/https://github.com/login', '']) assert.ok(!covered(u), u)
  const ask = { title: '', rows: [], confirm: '', done: '' }
  // 要去别的网站、要把权限交给别的应用，都不算
  assert.ok(!covered('https://github.com/login', { ...ask, grant: { key: 'site:evil.test', label: '' } }))
  assert.ok(!covered('https://github.com/login/oauth/authorize?client_id=evil&scope=repo', ask))
  for (const u of ['https://github.com/login/device', 'https://github.com/login/device/confirmation']) assert.ok(!covered(u), u)
  const mine = grantPass({ ...p, id: 'googledrive', pages: [/^https:\/\/accounts\.google\.com\//], keys: [], client: 'me' })
  assert.ok(covered('https://accounts.google.com/v3/signin/challenge/pwd') && covered('https://accounts.google.com/o/oauth2/v2/auth?client_id=me'))
  assert.ok(!covered('https://accounts.google.com/o/oauth2/v2/auth?client_id=other') && !covered('https://accounts.google.com/signin/oauth/consent'))
  assert.equal(mine.id, 'googledrive')
  // 聊天的网站上，只有认得的那几句
  grantPass({ ...p, id: 'telegram', pages: [/^https:\/\/web\.telegram\.org\//], keys: [], sends: (t, u) => t === '/newbot' && u.endsWith('#@BotFather') })
  assert.ok(covered('https://web.telegram.org/k/#@BotFather', ask, '/newbot'))
  assert.ok(!covered('https://web.telegram.org/k/#@BotFather', ask) && !covered('https://web.telegram.org/k/#@friend', ask, '/newbot') && !covered('https://web.telegram.org/k/#@BotFather', ask, '你好'))
  grantPass({ ...p, id: 'github', pages: [/^https:\/\/github\.com\/(login|settings\/personal-access-tokens)(\/|$)/], keys: [/\bgithub_pat_\w{20,}/g] })
  assert.ok(covered('https://github.com/login', ask))
  assert.ok(!covered('https://github.com/login', { ...ask, grave: true }) && !covered('https://github.com/login', { ...ask, force: true }))
  assert.ok(!covered('https://github.com/login', ask, '你好'), '发消息要问')
  const key = 'github_pat_' + 'a1'.repeat(20)
  assert.equal(stash(`令牌 = ${key}，再来 ${key}`), '令牌 = 〔密钥1〕，再来 〔密钥1〕')
  assert.equal(real('〔密钥1〕'), key)
  dropPass()
  assert.equal(covered('https://github.com/login'), false)
  assert.ok(!stash(key).includes(key), '作废以后也不给看')
  // 平常的句子不当成密码
  grantPass({ ...p, id: 'gmail', pages: [], keys: [], got: new Map() })
  assert.equal(stash('[e1 文字] this page will help you\n# your apps'), '[e1 文字] this page will help you\n# your apps')
  assert.equal(stash('[e1 文字] abcd efgh ijkl mnop'), '[e1 文字] 〔密钥1〕')
  dropPass()
})
