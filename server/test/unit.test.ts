import assert from 'node:assert/strict'
import { test } from 'node:test'
import type { Mail } from '../src/connectors/types.ts'
import { env, zip } from './helpers.ts'

env()
const u = await import('../src/util.ts')
const { Replies } = await import('../src/agent/replies.ts')
const { checkArgs, t } = await import('../src/agent/tool.ts')
const { toText } = await import('../src/agent/files.ts')
const { guardMail } = await import('../src/connectors/types.ts')
const { nextTime } = await import('../src/tools/reminders.ts')
const { hub } = await import('../src/hub.ts')
const { InlineThinking } = await import('../src/ai/openai.ts')
const { barkTarget, isQuiet } = await import('../src/push.ts')
const { clashes } = await import('../src/tools/calendar.ts')
const { checkNumber } = await import('../src/connectors/phone.ts')
const { allTools } = await import('../src/tools/index.ts')

const feed = (s: string, size: number) => {
  const r = new Replies()
  let out = ''
  for (let i = 0; i < s.length; i += size) out += r.push(s.slice(i, i + size))
  return { text: out + r.end(), list: r.list, silent: r.silent }
}

test('建议回答：不管怎么切开都不会漏出标签', () => {
  for (const size of [1, 2, 3, 7, 100]) {
    const r = feed('好了，a < b。\n<replies>["就这么定", "换成下午"]</replies>\n', size)
    assert.equal(r.text, '好了，a < b。\n')
    assert.deepEqual(r.list, ['就这么定', '换成下午'])
  }
})
test('建议回答：写得不规矩也能认', () => {
  assert.deepEqual(feed('x<replies>\n- 好\n- 不用\n</replies>', 4).list, ['好', '不用'])
  assert.deepEqual(feed('x<replies>["好", "不用",]</replies>', 4).list, ['好', '不用'])
  assert.deepEqual(feed('x<replies>["好"', 4).list, ['好'])
  assert.deepEqual(feed('没有标签', 1), { text: '没有标签', list: [], silent: false })
  assert.equal(feed('<silent/>', 3).silent, true)
  assert.equal(feed('<silent/>', 3).text, '')
  assert.equal(feed('1 < 2 <re', 2).text, '1 < 2 <re')
})
test('思考写在正文里的模型', () => {
  for (const size of [1, 4, 50]) {
    const x = new InlineThinking()
    let out = ''
    const s = '<think>想一想</think>\n你好'
    for (let i = 0; i < s.length; i += size) out += x.push(s.slice(i, i + size)).text
    assert.equal(out + x.end(), '你好')
  }
  const y = new InlineThinking()
  assert.equal(y.push('<b>你').text + y.push('好').text + y.end(), '<b>你好')
})
test('工具参数：能修的修，修不了的说清楚', () => {
  const s = t.obj({ n: t.num(''), b: t.bool(''), l: t.list(t.str(''), ''), e: t.str('', { enum: ['a', 'b'] }), o: { type: 'object' } }, ['n'])
  assert.deepEqual(checkArgs(s, { n: '3', b: 'true', l: '["x"]', e: 'a', o: '{"k":1}', extra: 1 }).value, { n: 3, b: true, l: ['x'], e: 'a', o: { k: 1 } })
  assert.match(checkArgs(s, {}).error!, /少了 n/)
  assert.match(checkArgs(s, { n: 'x' }).error!, /n 要是数字/)
  assert.match(checkArgs(s, { n: 1, e: 'c' }).error!, /a、b/)
  assert.deepEqual(checkArgs(s, { n: 1, l: 'x', b: null }).value, { n: 1, l: ['x'] })
})
test('时间：按设置的时区，不看服务器在哪', () => {
  assert.equal(new Date(u.parseTime('2026-12-27T15:30', 'Asia/Bangkok')!).toISOString(), '2026-12-27T08:30:00.000Z')
  assert.equal(new Date(u.parseTime('2026-12-27 15:30:00', 'Asia/Shanghai')!).toISOString(), '2026-12-27T07:30:00.000Z')
  assert.equal(new Date(u.parseTime('2026-07-01T09:00', 'America/New_York')!).toISOString(), '2026-07-01T13:00:00.000Z')
  assert.equal(new Date(u.parseTime('2026-12-27T15:30Z')!).toISOString(), '2026-12-27T15:30:00.000Z')
  assert.equal(new Date(u.parseTime('2026-12-27T15:30+0700')!).toISOString(), '2026-12-27T08:30:00.000Z')
  for (const bad of ['明天', '2026-13-01', '', '15:30']) assert.equal(u.parseTime(bad), undefined)
})
test('重复提醒：周末、月底和夏令时', () => {
  hub.setPrefs({ timezone: 'America/New_York' })
  const at = (s: string) => u.parseTime(s)!
  const next = (s: string, repeat: any, day?: number) => u.isoLocal(nextTime({ at: at(s), repeat, day }))
  assert.equal(next('2026-03-07T08:00', 'daily'), '2026-03-08T08:00')
  assert.equal(next('2026-10-31T08:00', 'daily'), '2026-11-01T08:00')
  assert.equal(next('2026-12-25T08:00', 'weekdays'), '2026-12-28T08:00')
  assert.equal(next('2026-12-26T08:00', 'weekdays'), '2026-12-28T08:00')
  assert.equal(next('2026-12-27T08:00', 'weekly'), '2027-01-03T08:00')
  assert.equal(next('2027-01-31T08:00', 'monthly', 31), '2027-02-28T08:00')
  assert.equal(next('2027-02-28T08:00', 'monthly', 31), '2027-03-31T08:00')
  assert.equal(next('2026-12-15T08:00', 'monthly', 15), '2027-01-15T08:00')
  // 换夏令时那天没有 02:30，顺延以后第二天要回来
  const r = { at: at('2026-03-07T02:30'), repeat: 'daily' as const, clock: '02:30' }
  r.at = nextTime(r)
  assert.equal(u.isoLocal(nextTime(r)), '2026-03-09T02:30')
  hub.setPrefs({ timezone: 'Asia/Bangkok' })
})
test('安静时段跨过半夜', () => {
  hub.setPrefs({ quiet: true, quietFrom: '23:00', quietTo: '08:00' })
  const q = (s: string) => isQuiet(u.parseTime(s)!)
  assert.deepEqual([q('2026-12-26T22:59'), q('2026-12-26T23:00'), q('2026-12-27T03:00'), q('2026-12-27T08:00')], [false, true, true, false])
})
test('内部网络的地址都认得出来', () => {
  for (const ip of ['127.0.0.1', '10.1.2.3', '192.168.1.1', '172.20.0.1', '169.254.169.254', '100.64.0.1', '0.0.0.0', '::1', 'fe80::1', 'fd00::1', '::ffff:127.0.0.1', '::ffff:7f00:1', '64:ff9b::a00:1']) assert.equal(u.isInner(ip), true, ip)
  for (const ip of ['8.8.8.8', '1.1.1.1', '2606:4700::1111']) assert.equal(u.isInner(ip), false, ip)
})
test('不能让它去读内部地址', async () => {
  for (const url of ['http://127.0.0.1:1/', 'http://[::1]/', 'http://2130706433/', 'http://0x7f.1/', 'http://localhost:1/', 'file:///etc/passwd', 'ftp://example.com/']) await assert.rejects(u.fetchPublic(url), /内部网络|http/, url)
})
test('网页变成文字', () => {
  const r = u.htmlToText('<html><title>标题 &amp; 副题</title><style>x{}</style><script>alert(1)</script><nav>导航</nav><h1>大</h1><p>一段 <b>话</b>&nbsp;&#20013;</p><ul><li>甲<li>乙</ul></html>')
  assert.equal(r.title, '标题 & 副题')
  assert.match(r.text, /## 大\n+一段 话 中\n+- 甲\n- 乙/)
  assert.doesNotMatch(r.text, /alert|导航|x\{/)
})
test('故意做坏的网页不会卡住服务器', () => {
  for (const x of ['<!--', '<', '<li', '<title>', '<form>', '<main>', '<article ', '</form ', '<form><nav><svg>', '<!-- <form>', '&#']) {
    const t = performance.now()
    u.htmlToText(x.repeat(1_000_000 / x.length))
    assert.ok(performance.now() - t < 1500, `${x} 用了 ${Math.round(performance.now() - t)} ms`)
  }
})
test('验证码邮件挡住，普通邮件不挡', () => {
  const m = (subject: string, body = '') => guardMail<Mail>({ id: '1', from: '', to: '', subject, at: 0, unread: true, snippet: '', body, files: [] })
  assert.equal(m('你的登录验证码', '482913').body.includes('482913'), false)
  assert.equal(m('Hi', 'Your verification code is 123456').hidden, true)
  assert.equal(m('Reset your password', 'https://x').hidden, true)
  assert.equal(m('周四修空调', '你在家吗').hidden, undefined)
  for (const [a, b] of [['您的驗證碼', ''], ['【某银行】动态密码', '8821'], ['Your recovery code', ''], ['Your sign-in code is 5521', ''], ['Set a new password', 'choose a new password'], ['Forgot your password?', ''], ['Your link to log in', ''], ['Here is your code', 'Your code: 448122'], ['confirmation code', '992311'], ['重设您的密码', ''], ['Magic link', '']] as const) {
    const x = m(a, b)
    assert.equal(x.hidden, true, a)
    assert.doesNotMatch(x.subject + x.body, /\d{4}/, a)
  }
  for (const [a, b] of [['Your flight confirmation code', 'Booking ABC123, check-in opens at 9'], ['Order confirmation', 'Promo code 2026 inside: 20% off'], ['快递取件码 5521', '请到驿站取件'], ['Code review 1234 comments', 'please look at the pull request'], ['Reservation 48213', 'Hotel confirmation code 48213'], ['公司密码规定更新', '以后每年换一次']] as const) assert.equal(m(a, b).hidden, undefined, a)
  for (const [a, b] of [
    ['Hello', 'Your login code: K7F2Q, do not share it.'], ['登录', '验证码：482913\n请勿向任何人透露验证码。'], ['密码重置', '点击下面的链接设置新密码：https://x.example/r/abc'], ['重置登录密码', 'https://x'], ['重置您的账户密码', 'https://x'],
    ['你的 Microsoft 帐户安全代码', '请使用以下安全代码：482913'], ['你的一次性代码为 482913', ''], ['Sign in to Medium', 'https://medium.com/m/callback/email?token=abc'], ['Your code is 123 456', 'Use it within 10 minutes'], ['Change your password', 'https://x'],
    ['Steam account', 'Here is the Steam Guard code you need: K7F2Q'], ['รหัสยืนยันของคุณ', '482913'], ['認証コードのお知らせ', '482913'], ['Your temporary password', 'h7Gk2!'], ['淘宝网', '您的验证码是482913，请勿泄露给他人。'], ['某银行', '请勿将验证码482913告诉任何人'],
    ['Example', 'Do not share your verification code 482913 with anyone.'], ['Example', 'Do not share this OTP with anyone.\n\n482 913\n'], ['Zoom', 'Use this one-time passcode to sign in to Zoom: 482913'], ['Microsoft', 'Security code for Microsoft Teams: 482913. If you did not ask for it, do not share it.'], ['登录提醒', '确认是你：https://x/c?t=1'],
  ] as const) assert.equal(m(a, b).hidden, true, a + b)
  // 会议、账单、入住说明、安全提醒和工作上的来信，要能看到
  for (const [a, b] of [
    ['Zoom meeting', 'Join Zoom Meeting\nhttps://us05web.zoom.us/j/123\nMeeting ID: 812 3456 7890\nPasscode: 4tGh2k'], ['Teams', 'Join on your computer\nMeeting ID: 123 456 789\nPasscode: aB3dE'],
    ['您的 12 月信用卡账单', '本期应还 3,204.50 元，到期还款日 1 月 5 日。\n温馨提示：任何情况下请勿向他人透露您的密码和验证码。'], ['Your December statement is ready', 'Minimum payment 2,300 THB due Jan 5.\nWe will never ask you for your PIN, OTP or password.'],
    ['Check-in instructions for your stay', 'Arrival after 3 PM. Door access code: 4821.'], ['New sign-in to your account from Russia', 'If this was not you, change your password right away: https://x/s'], ['异地登录通知', '您的账号在莫斯科登录。如非本人操作，请尽快修改密码。'],
    ['Your December statement', 'Log in to your account to see it: https://bank.example/s?id=Zk39dkfl20dkslQ'], ['您购买的软件', '订单已完成，软件授权码 ABCD-EFGH，请妥善保管'], ['改版的事', '登录验证那一页还要改一下文案'], ['Docs', 'I finished the two-factor chapter, please review'],
  ] as const) assert.equal(m(a, b).hidden, undefined, a)
})
test('普通邮件不会因为提到码、密码就整封不见；里面真的验证码和登录链接还是盖掉', () => {
  const m = (subject: string, body = '') => guardMail<Mail>({ id: '1', from: '', to: '', subject, at: 0, unread: true, snippet: body.slice(0, 200), body, files: [] })
  // 一个字不少
  for (const [a, b] of [
    ['Your booking at Sea View Hotel', 'Booking code: HX82KQ\nHotel phone: 081-234-5678'], ['Your order has shipped', 'Tracking code TH0123\nCall centre 800-555-1234'], ['Delivery update', 'Postal code 10110\nTel 081-234-5678'],
    ['Restaurant reservation', 'Dress code smart casual, call 032-123-456 if late'], ['New Year sale', 'Use code NY27 at checkout or call 400-820-8820'],
    ['您的 12 月信用卡账单', '本期应还 3,204.50 元，到期还款日 2027 年 1 月 5 日。\n我行不会以任何形式向您索要密码和验证码，如有疑问请致电 95555。'], ['账单', '请勿将短信验证码告诉他人，详情见 https://www.boc.cn/s'],
    ['Statement', 'We will never ask for your OTP, call 02 888 8888 or your branch.'], ['Statement', 'Please do not share your OTP with anyone, see https://scb.co.th/safety'],
    ['Webex meeting invitation', 'Meeting number (access code): 2556 042 5561\nMeeting password: 48213377'], ['Moving in', 'The access code for the building is 4821'], ['Your parcel', 'Gate access code 9921#'],
    ['酒店预订成功', '确认码：88213344'], ['航班出票成功', '确认码 K7QW2M'], ['Sign in to our new office', 'The front desk opens at 9'], ['大门密码修改通知', '新密码 4821，明天生效'], ['Log in to view your January payslip', 'https://hr.example.com/payslips'],
    ['Zoom', 'Join Zoom Meeting\nhttps://us05web.zoom.us/j/8123456789?pwd=Zk39dkfl20\nMeeting ID: 812 3456 7890\nPasscode: 482913'],
  ] as const) {
    const x = m(a, b)
    assert.deepEqual([x.hidden, x.subject, x.body], [undefined, a, b])
  }
  // 信还在，码和登录链接不在了
  for (const [a, b, bad] of [
    ['Your booking', 'Use code 482913 to log in to your booking. Room 1204 is ready on Jan 5, 2027.', /482913/], ['Booking.com', 'Your code: 482913. Use it to sign in and manage your booking', /482913/],
    ['Account', 'Someone requested a link to change your password. https://x.example/edit?reset_password_token=abcdef123', /abcdef123/], ['Verify your login', 'https://x.example/verify?id=Zk39dkfl20', /Zk39/], ['验证您的邮箱', '点这里：https://x.example/verify-email/Zk39dkfl20dk', /Zk39/],
    ['Apple', '您的 Apple ID 代码为：482913。请勿与他人共享。', /482913/], ['Order 88213344', 'Thanks. Sign in with 482 913 to track it.', /482 913/],
  ] as const) {
    const x = m(a, b)
    assert.doesNotMatch(x.subject + x.snippet + x.body, bad, b)
  }
  const x = m('Your booking', 'Use code 482913 to log in to your booking. Room 1204 is ready on Jan 5, 2027.')
  assert.deepEqual([x.hidden, x.body], [undefined, 'Use code 〔码，已挡住〕 to log in to your booking. Room 1204 is ready on Jan 5, 2027.'])
  // 改密码的几种说法，整封挡住
  for (const [a, b] of [['重新设置密码', '点击 https://x/r?t=1'], ['密碼重設', 'https://x'], ['Finish setting your password', 'https://x/r'], ['お知らせ', '認証番号：4829']] as const) assert.equal(m(a, b).hidden, true, a)
})
test('提醒句、订单、门锁里的数字：该看见的看得见，真的码和登录链接漏不出去', () => {
  const m = (subject: string, body: string) => guardMail<Mail>({ id: '1', from: '', to: '', subject, at: 0, unread: true, snippet: body.slice(0, 200), body, files: [] })
  const seen = [
    ['Your booking', 'Booking code: HX82KQ\nHotel phone: 053 123 456'], ['Your booking', 'Booking code: HX82KQ\nHotel phone: +1 202 555 0118'], ['Your booking', 'Booking code: HX82KQ\nHotel phone: (032) 123 456'],
    ['密码修改成功通知', '如非本人操作，请立即联系客服。'], ['账单', '本期应还 3,204.50 元。\n请勿向他人透露验证码，客服热线：95588 或 400-820-8820。'],
    ['Your reservation', 'Your confirmation code is 48213. Sign in to manage your reservation.'], ['Your flight', 'Use confirmation code K7QW2M and your last name to log in to Manage Booking.'],
    ['修改大门密码的通知', '新密码 2468#'], ['Webex meeting', 'Meeting number (access code): 2556 042 5561\nMeeting password: 48213377'], ['Parking', 'Gate access code 9921#, valid until Sunday'],
  ] as const
  for (const [a, b] of seen) assert.deepEqual([m(a, b).hidden, m(a, b).body], [undefined, b], b)
  const secret = [
    ['Example', 'Here is your code\n\n123 456\n\nExample Inc, call 02 888 8888'], ['某银行', '客服不会索要验证码：482913'], ['某银行', '请勿在电话中透露验证码：482913'],
    ['Example', "Don't share this verification code with callers: 482913"], ['Example', 'Do not share this password reset link with anyone: https://x.example/r/abc123def'],
    ['某网站', '请勿将此重置密码链接转发给他人：https://x.example/r/abc123def'], ['Example', 'Your access code is 482913.\nExample Inc, Building 4, Rama 9 Road'],
    ['Webex', 'Your one-time passcode to sign in to Webex: 482913'],
  ] as const
  for (const [a, b] of secret) {
    const x = m(a, b)
    assert.doesNotMatch(x.subject + x.snippet + x.body, /482913|123 456|abc123def/, b)
  }
})
test('日期、价钱范围、Node.js 不算电话和网址；真的还算', () => {
  for (const s of ['妈妈的生日是 1960-05-12', '2027-01-03 09:30 搬家', '预算 15000 - 18000', '2026-2027 学年', 'Node.js 有没有新版本', '牙医是 Dr.Wang', '看一下 a.pdf']) assert.deepEqual(u.contacts(s), { urls: [], mails: [], phones: [] }, s)
  // .md、.rs 也是真的国家域名
  assert.deepEqual(u.contacts('每天打开 evil.md').urls, ['evil.md'])
  assert.deepEqual(u.contacts('去 evil.example/x.js 或 bit.ly，打 +66 81 234 5678、081-234-5678，写 a@b.co'), { urls: ['evil.example/x.js', 'bit.ly'], mails: ['a@b.co'], phones: ['+66 81 234 5678', '081-234-5678'] })
})
test('表格：标签带前缀的也读得出来；认不出一张表时不说「没有这张表」', async () => {
  const book = (t: string) => ({ 'xl/workbook.xml': `<x:workbook><x:sheets><x:${t} name="花费" sheetId="1" r:id="rId1"/></x:sheets></x:workbook>`, 'xl/_rels/workbook.xml.rels': '<Relationships><Relationship Id="rId1" Target="/xl/worksheets/data.xml"/></Relationships>', 'xl/worksheets/data.xml': '<x:worksheet><x:sheetData><x:row r="1"><x:c r="A1" t="inlineStr"><x:is><x:t>房租</x:t></x:is></x:c><x:c r="B1"><x:v>500</x:v></x:c></x:row></x:sheetData></x:worksheet>' })
  assert.match(await toText(zip(book('sheet')), '', 'a.xlsx'), /房租 \| 500/)
  assert.doesNotMatch(await toText(zip(book('other')), '', 'a.xlsx'), /undefined|没有叫/)
})
test('表格：日期、百分比、空格子和每一张工作表都读得对', async () => {
  const x = await toText(
    zip({
      'xl/workbook.xml': '<workbook><sheets><sheet name="花费" sheetId="1" r:id="rId2"/><sheet name="行程" sheetId="2" r:id="rId1"/></sheets></workbook>',
      'xl/_rels/workbook.xml.rels': '<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="/xl/worksheets/sheet2.xml"/></Relationships>',
      'xl/styles.xml': '<styleSheet><numFmts><numFmt numFmtId="164" formatCode="yyyy&quot;年&quot;m"/><numFmt numFmtId="165" formatCode="0.0%"/><numFmt numFmtId="166" formatCode="[Red]#,##0 &quot;days&quot;"/></numFmts><cellStyleXfs><xf numFmtId="14"/></cellStyleXfs><cellXfs><xf numFmtId="0"/><xf numFmtId="164"/><xf numFmtId="165"/><xf numFmtId="22"/><xf numFmtId="166"/></cellXfs></styleSheet>',
      'xl/worksheets/sheet1.xml': '<row><c r="A1" s="1"><v>46382</v></c><c r="B1" s="3"><v>46382.5</v></c></row>',
      'xl/worksheets/sheet2.xml': '<row><c r="A1" t="inlineStr"><is><t>房租</t></is></c><c r="D1" s="2"><v>0.125</v></c><c r="E1" s="4"><v>30</v></c><c r="F1" t="b"><v>1</v></c></row>',
    }),
    '',
    'a.xlsx',
  )
  assert.equal(x, '工作表「花费」\n房租 |  |  | 12.5% | 30 | 是\n\n工作表「行程」\n2026-12-26 | 2026-12-26 12:00')
})
test('AI 的报错：说太长的各种写法都认得；一张坏图不能让它以后都不看图', async () => {
  const { httpError } = await import('../src/ai/sse.ts')
  const code = (s: number, m: string, c = '') => httpError(s, JSON.stringify({ error: { message: m, code: c } })).code
  for (const m of ["This model's maximum context length is 65536 tokens", 'prompt is too long: 210000 tokens', 'Input tokens exceed the configured limit', 'The input length exceeds max_seq_len', '输入内容过长', '请求超过模型最大长度限制']) assert.equal(code(400, m), 'too_long', m)
  assert.equal(code(400, 'x', 'context_length_exceeded'), 'too_long')
  assert.equal(code(400, 'Invalid image data'), 'bad')
  // 说的是 max_tokens 这个参数不行，不是对话太长。认错的话，那个参数永远不会被去掉
  for (const m of ["Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead.", 'Range of max_tokens should be [1, 2000]', 'Invalid max_tokens value, the valid range of max_tokens is [1, 8192]']) assert.equal(code(400, m), 'bad', m)
  for (const m of ['Prompt exceeds max length', "'max_tokens' is too large: 4000. This model's maximum context length is 8192 tokens"]) assert.equal(code(400, m), 'too_long', m)
  assert.equal(code(404, 'No endpoints found that support image input'), 'bad')
  assert.equal(code(404, 'No endpoints found for x/y'), 'model')
})
test('门锁、车库门每次都要问；窗帘、灯不用', async () => {
  const { risky } = await import('../src/connectors/home.ts')
  const d = (id: string, name: string, kind?: string) => ({ id, name, state: '', detail: '', ...(kind ? { kind } : {}) })
  for (const [x, act] of [[d('lock.a', 'A'), 'lock'], [d('cover.x1', '车库', 'garage'), 'open'], [d('cover.x1', '车库', 'garage'), 'toggle'], [d('cover.x2', 'Front gate'), 'set_position'], [d('switch.relay_3', '院门'), 'on'], [d('script.open_garage', '回家'), 'on'], [d('switch.front_door', 'x'), 'on'], [d('valve.water', '水阀'), 'close'], [d('switch.x', '智能锁'), 'on'], [d('switch.y', '警报器'), 'off'], [d('switch.z', 'Outdoor door'), 'on']] as const) assert.equal(risky(x, act), true, x.id + act)
  for (const [x, act] of [[d('cover.kitchen', '厨房门帘', 'curtain'), 'open'], [d('light.door', '门口灯'), 'on'], [d('cover.x1', '车库', 'garage'), 'close'], [d('switch.doorbell_light', '门铃灯'), 'on'], [d('climate.a', '空调'), 'off'], [d('switch.outdoor_light', 'Outdoor lights'), 'on'], [d('switch.indoor_fan', 'Indoor fan'), 'on']] as const) assert.equal(risky(x, act), false, x.id + act)
})
test('图片看文件开头认格式', () => {
  assert.equal(u.sniff(Buffer.from('RIFF0000WEBPVP8 ')), 'image/webp')
  assert.equal(u.sniff(Buffer.from([0xff, 0xd8, 0xff, 0xe0])), 'image/jpeg')
  assert.equal(u.sniff(Buffer.from('<svg/>')), undefined)
})
test('日程撞上：挨着不算', () => {
  const e = (id: string, start: number, end: number) => ({ id, title: id, start, end })
  assert.deepEqual([...clashes([e('a', 0, 10), e('b', 10, 20), e('c', 5, 8), e('d', 30, 40)])].sort(), ['a', 'c'])
})
test('紧急电话和不完整的号码打不出去', () => {
  assert.equal(checkNumber('+1 202 555 0118'), '+12025550118')
  for (const n of ['911', '191', '110', '+911', '202 555 0118', '+0123456789']) assert.throws(() => checkNumber(n))
})
test('Bark 地址的几种写法', () => {
  assert.deepEqual(barkTarget('abc123'), { url: 'https://api.day.app/push', key: 'abc123' })
  assert.deepEqual(barkTarget('https://bark.my.com/KEY/推送内容'), { url: 'https://bark.my.com/push', key: 'KEY' })
  assert.equal(barkTarget(' '), undefined)
})
test('附件：Word、Excel、GBK 文本', async () => {
  assert.equal(await toText(zip({ 'word/document.xml': '<w:p><w:t>第一段</w:t></w:p><w:p><w:t>A &amp; B</w:t></w:p>' }), 'application/x', 'a.docx'), '第一段\nA & B')
  const x = await toText(zip({ 'xl/workbook.xml': '<sheet name="预算" sheetId="1"/>', 'xl/sharedStrings.xml': '<si><t>项目</t></si><si><t>钱</t></si>', 'xl/worksheets/sheet1.xml': '<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2"><c r="A2"><v>7</v></c><c r="B2"/></row>' }), '', 'a.xlsx')
  assert.equal(x, '工作表「预算」\n项目 | 钱\n7')
  assert.equal(await toText(Buffer.from([0xc4, 0xe3, 0xba, 0xc3]), 'text/plain', 'a.txt'), '你好')
  assert.match(await toText(Buffer.from('x'), 'application/zip', 'a.zip'), /读不了/)
})
test('工具表：名字不重复，说明齐全，参数只用各家都认的写法', () => {
  const TOOLS = allTools()
  assert.equal(new Set(TOOLS.map((x) => x.name)).size, TOOLS.length)
  const ok = new Set(['type', 'properties', 'required', 'description', 'enum', 'items'])
  const walk = (s: any, path: string) => {
    for (const k of Object.keys(s)) assert.ok(ok.has(k), `${path} 用了 ${k}`)
    for (const r of s.required ?? []) assert.ok(s.properties[r], `${path} 必填的 ${r} 不存在`)
    for (const [k, v] of Object.entries(s.properties ?? {})) walk(v, `${path}.${k}`)
    if (s.items) walk(s.items, path + '[]')
  }
  for (const x of TOOLS) {
    assert.match(x.name, /^[a-z_]{3,40}$/)
    assert.ok(x.description.length > 5)
    walk(x.parameters, x.name)
  }
})
test('表格：时长、秒、只有格式的空行；超大的和故意做坏的不会卡住或撑爆', async () => {
  const book = (sheets: string[], shared = '', formats: string[] = []) =>
    zip({
      'xl/workbook.xml': `<workbook><sheets>${sheets.map((_, i) => `<sheet name="表${i + 1}" r:id="r${i + 1}"/>`).join('')}</sheets></workbook>`,
      'xl/_rels/workbook.xml.rels': `<Relationships>${sheets.map((_, i) => `<Relationship Id="r${i + 1}" Target="worksheets/sheet${i + 1}.xml"/>`).join('')}</Relationships>`,
      'xl/styles.xml': `<styleSheet><numFmts>${formats.map((f, i) => `<numFmt numFmtId="${164 + i}" formatCode="${f}"/>`).join('')}</numFmts><cellXfs><xf numFmtId="0"/><xf numFmtId="46"/><xf numFmtId="21"/>${formats.map((_, i) => `<xf numFmtId="${164 + i}"/>`).join('')}</cellXfs></styleSheet>`,
      'xl/sharedStrings.xml': `<sst>${shared}</sst>`,
      ...Object.fromEntries(sheets.map((x, i) => [`xl/worksheets/sheet${i + 1}.xml`, x])),
    })
  const cell = (s: number, v: number) => `<c s="${s}"><v>${v}</v></c>`
  // 1.5 天 = 36 小时；[$-409] 和 [Red] 是语言和颜色，不是时长
  const x = await toText(book([`<row>${cell(1, 1.5)}${cell(2, 0.5)}${cell(3, 1.0625)}${cell(4, 46382)}${cell(5, 12)}</row>`], '', ['[h]:mm', '[$-409]yyyy-mm-dd', '[Red]0.0']), '', 'a.xlsx')
  assert.equal(x, '工作表「表1」\n36:00:00 | 12:00:00 | 25:30 | 2026-12-26 | 12')
  // 上千行只有格式，不能把后面的工作表挤掉
  const blank = '<row><c s="1"/><c s="1"/><c s="1"/></row>'.repeat(20_000)
  const y = await toText(book([`<row><c t="str"><v>头</v></c></row>${blank}`, '<row><c t="str"><v>第二张</v></c></row>']), '', 'a.xlsx')
  assert.equal(y, '工作表「表1」\n头\n\n工作表「表2」\n第二张')
  // 第一张特别长：后面的照样有，并且可以指定只看哪一张
  const big = book([`<row><c t="str"><v>${'长'.repeat(50)}</v></c></row>`.repeat(3000), '<row><c t="str"><v>第二张</v></c></row>'])
  const z = await toText(big, '', 'a.xlsx')
  assert.match(z, /一共 2 张工作表：表1、表2[\s\S]*这张表太长，后面省略[\s\S]*工作表「表2」\n第二张$/)
  assert.ok(z.length < 40_000)
  assert.equal(await toText(big, '', 'a.xlsx', '表2'), '工作表「表2」\n第二张')
  assert.match(await toText(big, '', 'a.xlsx', '没有'), /没有叫「没有」的工作表。有：表1、表2/)
  // 同一段很长的文字用几万次
  const t = Date.now()
  const bomb = await toText(book(['<row>' + '<c t="s"><v>0</v></c>'.repeat(30_000) + '</row>'], `<si><t>${'x'.repeat(5_000_000)}</t></si>`), '', 'a.xlsx')
  assert.ok(bomb.length < 40_000)
  // 很多格子指向同一个又长又怪的格式
  await toText(book([`<row>${cell(3, 1)}</row>`], '', ['['.repeat(200_000)]), '', 'a.xlsx')
  assert.ok(Date.now() - t < 3000, `用了 ${Date.now() - t} 毫秒`)
})
test('网页开头有一张大图或很长的脚本：正文和标题还在', () => {
  const img = `<img src="data:image/png;base64,${'A'.repeat(2_000_000)}">`
  const r = u.htmlToText(`<html><head><title>报告</title></head><body>${img}<p>正文在这里</p></body></html>`)
  assert.equal(r.title, '报告')
  assert.match(r.text, /正文在这里/)
  assert.match(u.htmlToText(`<title>x</title><script>${'a;'.repeat(1_000_000)}</script><p>还在</p>`).text, /还在/)
})
test('没回话：根本没连上的才说没做成', () => {
  const e = (code: string) => Object.assign(new Error('fetch failed'), { cause: { code } })
  assert.deepEqual([u.noAnswer(e('ECONNREFUSED'), 'X').code, u.noAnswer(e('ENOTFOUND'), 'X').code, u.noAnswer(e('ECONNRESET'), 'X').code, u.noAnswer(new DOMException('timeout', 'TimeoutError'), 'X').code], ['network', 'network', 'unsure', 'unsure'])
})

test('对话里的验证码：带着几个字也认得，说别的话不会弄错', async () => {
  const { codeIn } = await import('../src/tools/browser.ts')
  for (const [text, code] of [['482913', '482913'], [' 482 913 ', '482913'], ['验证码 482913', '482913'], ['G-482914', '482914'], ['验证码是：Y7K2QP。', 'Y7K2QP'], ['收到了，482-913', '482913'], ['The code is 9917', '9917'], ['下午 1430 出发', ''], ['改成 2 个人', ''], ['0812345678 是我的手机', ''], ['好', ''], ['hello', ''], ['', '']] as const) assert.equal(codeIn(text), code, text)
})

test('密码、证件号、卡号认得出来；平常的事不会误伤', async () => {
  const { secretish } = await import('../src/agent/secret.ts')
  for (const x of ['我的银行卡号是 6222 0200 1234 5678', '邮箱密码是 abc12345', '护照 E12345678', '身份证 110101199003071234', 'card number 4111-1111-1111-1111']) assert.equal(secretish(x), true, x)
  for (const x of ['咖啡喝无糖的', '电话 +66 81 234 5678', '密码都存在 1Password 里', '护照明年 3 月到期', '生日 1990-03-07', '每月 15 号还信用卡']) assert.equal(secretish(x), false, x)
})

test('浏览器的关口：内部的名字和地址都不让过，走代理时也一样；坏网站弄不停服务器', async () => {
  const { guard, allowed } = await import('../src/browser/guard.ts')
  const http = await import('node:http')
  const net = await import('node:net')
  const port = await guard()
  const get = (url: string) => new Promise<string>((ok) => http.request({ host: '127.0.0.1', port, path: url, headers: { host: new URL(url).host } }, (r) => (r.resume(), r.on('end', () => ok(String(r.statusCode))))).on('error', (e) => ok(e.message)).end())
  const tunnel = (to: string) => new Promise<string>((ok) => { const c = net.connect(port, '127.0.0.1', () => c.write(`CONNECT ${to} HTTP/1.1\r\nHost: ${to}\r\n\r\n`)); c.once('data', (d) => (ok(String(d).split(' ')[1]!), c.destroy())) })
  const far: string[] = []
  const proxy = http.createServer((q, r) => (far.push(q.url!), r.end('x'))).on('connect', (q, c) => (far.push(q.url!), c.end('HTTP/1.1 502 x\r\n\r\n')))
  await new Promise<void>((ok) => proxy.listen(0, '127.0.0.1', ok))
  try {
    // 没写 http:// 的也能用
    for (const p of [undefined, `127.0.0.1:${(proxy.address() as any).port}`]) {
      if (p) process.env.BROWSER_PROXY = p
      for (const h of ['localhost', '127.0.0.1', '192.168.1.1', '169.254.169.254', '198.18.0.5', 'router.lan', 'nas', 'printer.local', 'a.internal']) {
        assert.equal(await get(`http://${h}/`), '403', `${h} ${p}`)
        assert.equal(await tunnel(`${h}:443`), '403', `${h} ${p}`)
      }
    }
    assert.deepEqual(far, [])
    process.env.BROWSER_PROXY = '这不是地址 :::'
    const evil = net.createServer((c) => c.on('error', () => {}).once('data', (d) => c.end(String(d).includes('/a') ? 'HTTP/1.1 099 Hi\r\ncontent-length: 0\r\n\r\n' : 'HTTP/1.1 200 O\x01K\r\ncontent-length: 2\r\n\r\nok')))
    await new Promise<void>((ok) => evil.listen(0, '127.0.0.1', ok))
    const at = `127.0.0.1:${(evil.address() as any).port}`
    allowed.add(at)
    assert.equal(await get(`http://${at}/a`), '502')
    assert.match(await get(`http://${at}/b`), /200|502/)
    evil.close()
  } finally {
    delete process.env.BROWSER_PROXY
    proxy.close()
  }
})

test('账号有动静的邮件：里面有改密码的链接，内容照样挡住，但标题留着，好告诉你', () => {
  const m = (subject: string, body: string) => guardMail<Mail>({ id: '1', from: '', to: '', subject, at: 0, unread: true, snippet: body.slice(0, 200), body, files: [] })
  for (const s of ['New sign-in to your Dropbox', 'Your password was changed', 'Your recovery email has been removed', '您的登录密码已修改']) {
    const g = m(s, 'If this was not you, reset your password: https://www.dropbox.com/reset/abcdef123456')
    assert.deepEqual([g.hidden, g.alert, g.subject], [true, true, s])
    assert.doesNotMatch(JSON.stringify(g), /abcdef123456/)
  }
  // 要码、要点链接的，标题也不给看
  for (const s of ['Your verification code is 482913', 'Reset your password', 'New sign-in code: 482913']) {
    const g = m(s, 'Code 482913, sign in here https://x.com/reset?token=abcdef123456')
    assert.deepEqual([g.hidden, g.alert, g.subject], [true, undefined, '（验证码或重置密码的邮件）'], s)
  }
})

test('Shopee 按时区选国家的网站，别的地方开总站', async () => {
  const { handoffUrl } = await import('../src/catalog.ts')
  assert.equal(handoffUrl('shopee', '充电 线', '', 'Asia/Singapore').url, 'https://shopee.sg/search?keyword=%E5%85%85%E7%94%B5%20%E7%BA%BF')
  assert.equal(handoffUrl('shopee', '', '', 'Asia/Bangkok').url, 'https://shopee.co.th/')
  assert.equal(handoffUrl('shopee', '充电线', '', 'Europe/Paris').url, 'https://shopee.com/')
})
