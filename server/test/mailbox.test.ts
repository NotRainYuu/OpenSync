import assert from 'node:assert/strict'
import { createServer, type Socket } from 'node:net'
import type { AddressInfo } from 'node:net'
import { before, test } from 'node:test'
import { boot, env, fakeAI } from './helpers.ts'

const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k' })
const tcp = async (f: (s: Socket) => (line: string) => void) => {
  const server = createServer((s) => {
    s.on('error', () => {})
    const on = f(s)
    let buf = ''
    s.on('data', (d) => {
      buf += d.toString('utf8')
      for (let i; (i = buf.indexOf('\r\n')) >= 0; buf = buf.slice(i + 2)) on(buf.slice(0, i))
    })
  })
  await new Promise<void>((ok) => server.listen(0, '127.0.0.1', ok))
  server.unref()
  return '127.0.0.1:' + (server.address() as AddressInfo).port
}
const b = (s: string) => `=?utf-8?B?${Buffer.from(s).toString('base64')}?=`
const raw = [`From: ${b('房东')} <landlord@example.com>`, 'To: me@example.com', `Subject: ${b('修空调')}`, 'Message-ID: <abc@example.com>', 'Date: Sat, 26 Dec 2026 10:00:00 +0700', 'Content-Type: text/plain; charset=gbk', 'Content-Transfer-Encoding: base64', '', Buffer.from([0xc4, 0xe3, 0xba, 0xc3]).toString('base64'), ''].join('\r\n')
const seen: string[] = []
let refuse = false
let smtpAnswer = ''
/** 邮箱那边把授权码作废了 */
let revoked = false
/** 很小的假 IMAP 服务器，只有要用到的几条命令 */
const imap = await tcp((s) => {
  const w = (x: string) => s.write(x + '\r\n')
  w('* OK [CAPABILITY IMAP4rev1 ID NAMESPACE] ready')
  return (line) => {
    const [, tag, cmd = '', rest = ''] = /^(\S+) (UID \w+|\w+) ?(.*)$/i.exec(line) ?? []
    if (!tag) return
    const c = cmd.toUpperCase()
    if (c !== 'LOGIN') seen.push(line)
    if (c === 'CAPABILITY') w('* CAPABILITY IMAP4rev1 ID NAMESPACE')
    if (c === 'ID') w('* ID NIL')
    if (c === 'NAMESPACE') w('* NAMESPACE (("" "/")) NIL NIL')
    if (c === 'LIST') w('* LIST (\\HasNoChildren) "/" INBOX')
    if (c === 'LOGIN' && (revoked || !/code/.test(rest))) return w(`${tag} NO [AUTHENTICATIONFAILED] LOGIN failed`)
    if (c === 'EXAMINE' || c === 'SELECT') w('* 1 EXISTS\r\n* FLAGS (\\Seen)\r\n* OK [UIDVALIDITY 1] ok\r\n* OK [UIDNEXT 9] ok')
    if (c === 'UID SEARCH' && refuse && !/SINCE/.test(rest)) return w(`${tag} NO [BADCHARSET] not supported`)
    if (c === 'UID SEARCH') w('* SEARCH 7')
    if (c === 'UID FETCH') {
      const bytes = Buffer.byteLength(raw)
      const env = `ENVELOPE ("Sat, 26 Dec 2026 10:00:00 +0700" "${b('修空调')}" (("${b('房东')}" NIL "landlord" "example.com")) NIL NIL ((NIL NIL "me" "example.com")) NIL NIL NIL "<abc@example.com>")`
      if (/BODY\.PEEK\[\]/.test(rest)) w(`* 1 FETCH (UID 7 FLAGS () INTERNALDATE "26-Dec-2026 10:00:00 +0700" BODY[] {${bytes}}\r\n${raw})`)
      else w(`* 1 FETCH (UID 7 FLAGS () INTERNALDATE "26-Dec-2026 10:00:00 +0700" ${env})`)
    }
    if (c === 'LOGOUT') w('* BYE')
    w(`${tag} OK done`)
    if (c === 'LOGOUT') s.end()
  }
})
const letters: string[] = []
const smtp = await tcp((s) => {
  const w = (x: string) => s.write(x + '\r\n')
  let data: string[] | undefined
  w('220 hi')
  return (line) => {
    if (data) {
      if (line !== '.') return void data.push(line)
      letters.push(data.join('\n'))
      data = undefined
      // 收下了信，但回话之前断线
      if (smtpAnswer === 'cut') return s.destroy()
      return w('250 ok')
    }
    if (/^EHLO/i.test(line)) w('250-hi\r\n250 AUTH PLAIN')
    else if (/^AUTH/i.test(line)) w(smtpAnswer === 'auth' ? '535 authentication failed' : '235 ok')
    else if (/^DATA/i.test(line)) (data = []), w('354 go')
    else if (/^QUIT/i.test(line)) w('221 bye'), s.end()
    else w('250 ok')
  }
})
let s: Awaited<ReturnType<typeof boot>>
before(async () => {
  s = await boot()
})

test('连邮箱：授权码错了、Outlook、地址写错，都说清楚是哪一栏', async () => {
  const go = (f: object) => s.api('POST', '/v1/connectors/mailbox/connect', { fields: { email: 'me@example.com', password: 'c o d e', imap, smtp, ...f } })
  assert.equal((await go({ password: 'bad' })).field, 'password')
  assert.equal((await go({ email: 'x@outlook.com' })).field, 'email')
  assert.equal((await go({ email: 'x' })).field, 'email')
  assert.equal((await go({ imap: '127.0.0.1:1' })).field, 'imap')
  assert.equal((await go({ smtp: '127.0.0.1:1' })).field, 'smtp')
  assert.deepEqual(await go({}), { ok: true, status: 'on' })
  const c = (await s.state()).connectors.find((x) => x.id === 'mailbox')!
  assert.equal(c.account, 'me@example.com')
  assert.doesNotMatch(JSON.stringify(c), /code"/)
  assert.ok(seen.some((l) => / ID /.test(l)), '163 要求报名字')
  assert.ok(seen.every((l) => !/ SELECT /.test(l)), '只读打开，不会把邮件标成已读')
})

test('找、读、回信', async () => {
  ai.queue.push({ calls: [['mail_search', { query: '空调' }]] }, { calls: [['mail_read', { id: 'mailbox:7' }]] }, { calls: [['mail_send', { to: 'landlord@example.com', subject: '回复：修空调', body: '在家', reply_to: 'mailbox:7' }]] })
  await s.say('回房东')
  const a = await s.card('approval', 'waiting')
  assert.match(ai.got[1].messages.at(-1).content, /\[mailbox:7\][\s\S]*房东[\s\S]*修空调/)
  assert.match(ai.got[2].messages.at(-1).content, /你好/)
  ai.queue.push({ text: '发了' })
  await s.act(a.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)!.text === '发了', 9000)
  assert.match(letters[0]!, /In-Reply-To: <abc@example.com>/)
  assert.match(letters[0]!, /From: me@example.com/)
})

test('服务器不认中文搜索：自己在最近的邮件里比；没找到时说清楚找了哪里', async () => {
  refuse = true
  ai.queue.push({ calls: [['mail_search', { query: '空调' }], ['mail_search', { query: '没有的词' }]] }, { text: '找到了' })
  await s.say('找')
  await s.until((x) => x.items.at(-1)!.text === '找到了')
  const [a, b] = ai.got.at(-1).messages.slice(-2).map((m: any) => m.content)
  assert.match(a, /mailbox:7/)
  assert.match(b, /me@example\.com 里没有找到包含「没有的词」的邮件[\s\S]*只看收件箱/)
  assert.match(b, /只比对了最近 90 天里最新 300 封的发件人和主题/)
  refuse = false
})

const waiting = (not: string[]) => s.until((x) => x.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting' && !not.includes(i.id)), 9000)
const send = ['mail_send', { to: 'landlord@example.com', subject: 's', body: 'b' }] as [string, object]
test('发信：收下以后断线说「不确定」；不让登录时分清是授权码失效，还是暂时的', async () => {
  await s.api('POST', '/v1/reset')
  smtpAnswer = 'cut'
  ai.queue.push({ calls: [send] })
  await s.say('发一封')
  const a = await waiting([])
  ai.queue.push({ calls: [send] })
  await s.act(a.id, { type: 'approve' })
  const b = await waiting([a.id])
  assert.match(ai.got.at(-1).messages.at(-1).content, /不确定有没有做成/)
  assert.doesNotMatch(ai.got.at(-1).messages.at(-1).content, /没做成/)
  smtpAnswer = 'auth'
  ai.queue.push({ calls: [send] })
  await s.act(b.id, { type: 'approve' })
  const c = await waiting([a.id, b.id])
  assert.match(ai.got.at(-1).messages.at(-1).content, /没有让登录/)
  assert.equal((await s.state()).connectors.find((x) => x.id === 'mailbox')!.status, 'on')
  revoked = true
  ai.queue.push({ calls: [send] })
  await s.act(c.id, { type: 'approve' })
  await s.until((x) => x.items.some((i) => i.card?.type === 'connect' && i.card.status === 'expired'), 9000)
  assert.equal((await s.state()).connectors.find((x) => x.id === 'mailbox')!.status, 'expired')
  smtpAnswer = ''
  revoked = false
  await s.api('POST', '/v1/run/stop')
})

test('Gmail 不用去 Google Cloud 登记：填地址和应用专用密码就连上，走同一条线路；断开、写错都说得清楚', async () => {
  process.env.GMAIL_IMAP = imap
  process.env.GMAIL_SMTP = smtp
  revoked = false
  smtpAnswer = ''
  const c = () => s.state().then((x) => x.connectors.find((c) => c.id === 'gmail')!)
  assert.deepEqual((await c()).setup!.fields.map((f) => f.id), ['email', 'password'])
  const go = (fields: object) => s.api('POST', '/v1/connectors/gmail/connect', { fields })
  assert.equal((await go({ email: 'me@gmail.com' })).field, 'password')
  assert.equal((await go({ email: 'me', password: 'code' })).field, 'email')
  assert.equal((await go({ email: 'me@gmail.com', password: 'bad bad' })).field, 'password')
  assert.deepEqual(await go({ email: 'me@gmail.com', password: 'c o d e' }), { ok: true, status: 'on' })
  assert.equal((await c()).account, 'me@gmail.com')
  await s.api('POST', '/v1/connectors/mailbox/disconnect')
  ai.queue.push({ calls: [['mail_read', { id: 'gmail:7' }]] }, { text: '读到了' })
  await s.say('读一下')
  await s.until((x) => x.items.at(-1)!.text === '读到了')
  assert.match(ai.got.at(-1).messages.at(-1).content, /你好/)
  // 找验证码时能拿到原文
  const { mail } = await import('../src/connectors/index.ts')
  const box = await mail('gmail').raw!(Date.parse('2026-12-26T02:00:00Z'))
  assert.deepEqual((await box.next()).map((m) => [m.from, m.subject, m.text]), [['"房东" <landlord@example.com>', '修空调', '你好']])
  assert.deepEqual(await box.next(), [], '看过的不再给')
  await box.close()
  await s.api('POST', '/v1/connectors/gmail/disconnect')
  assert.equal((await c()).status, 'off')
})
