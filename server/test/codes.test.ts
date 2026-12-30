import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ai, act, at, browser, OK, open, page, ref, result, s, skip } from './browser-kit.ts'

const { baseOf, fits, grave, pickCode, shared } = await import('../src/agent/codes.ts')
const { seekTimes } = await import('../src/tools/browser.ts')
seekTimes.every = 100
seekTimes.calm = 400

test('从各种邮件和短信里认出验证码，不把年份、电话、订单号当成码', () => {
  for (const [subject, body, want] of [
    ['Your X confirmation code is 482913', 'Enter this code to sign in: 482913\nThis code expires in 10 minutes.\n© 2026 X Corp. 1355 Market Street, Suite 900', '482913'],
    ['', '【淘宝网】验证码 739201，您正在登录，5分钟内有效，切勿泄露给他人。如非本人操作请致电 95188', '739201'],
    ['Google 验证码', 'G-558120 是您的 Google 验证码。', '558120'],
    ['Sign in to Notion', 'Copy and paste this temporary login code:\n\n  K7PM2Q\n\nIf you didn’t try to login, you can safely ignore this email.', 'K7PM2Q'],
    ['Your code', 'Here is your security code\n\n123 456\n\nExpires in 15 minutes', '123456'],
    ['', 'รหัส OTP ของคุณคือ 6041 (Ref: ABCD) หมดอายุใน 5 นาที', '6041'],
    ['', 'あなたの認証コードは 902817 です。', '902817'],
    ['房东来信', '师傅周四 9 点到，电话 0812345678，门牌 1024', ''],
    ['2026 年度账单', '你 2026 年一共花了 48,291 元', ''],
    ['Your order 5512345 has shipped', 'Track it with number 991234567', ''],
    ['', '验证码已发送到您的手机，请注意查收', ''],
    ['', '인증번호 [482913] 를 입력하세요', '482913'],
    ['', 'Tu código es 482913', '482913'],
    ['', 'Код подтверждения: 482915', '482915'],
    ['', 'Your phone verification code is 482916', '482916'],
    ['Your bill is ready', 'Questions about the code of conduct? Call 48291 or phone: 7392', ''],
  ] as const)
    assert.equal(pickCode(subject, body), want, subject + body)
})

test('冒号后面没有空格的也认得；时间和端口不算', () => {
  for (const x of ['【淘宝】验证码:482913，请勿泄露', 'OTP:482913 for login', 'Your code:482913', '登录校验码：482913']) assert.equal(pickCode('', x), '482913', x)
  assert.equal(pickCode('登录提醒', '验证码稍后发送，时间 12:3045'), '')
})

test('付款、转账、改密码的码不碰；登录邮件末尾的「不是你就改密码」不算', () => {
  for (const x of ['您正在进行付款 100 元，验证码 123456，请勿泄露', 'OTP 482913 for your transaction of THB 1,049 at X', '您正在修改登录密码，验证码 1234', 'Use 123456 to authorize the payment to Agoda', 'รหัส OTP 123456 เพื่อโอนเงิน 500 บาท', '您正在更换绑定手机，验证码 5566', 'Use OTP 123456 to confirm payment of 500 THB - do not disclose to anyone', 'OTP=123456 (Ref:ABCD) for payment 500.00 THB at LAZADA Do not share OTP', '验证码123456用于支付500元请勿泄露', '更改手機號碼驗證碼：123456', '變更密碼驗證碼：123456', '綁定新裝置驗證碼 123456', 'お振込の確認コードは 123456 です', '123456 is your code to update your password']) assert.equal(grave(x), true, x)
  for (const x of ['Your X code is 482913. If this wasn’t you, change your password.', '【淘宝】验证码 739201，您正在登录，切勿泄露给他人，以免造成支付损失', 'Enter this code to sign in. Never share this code. If you didn’t request it, reset your password immediately']) assert.equal(grave(x), false, x)
})

test('只认这个网站发来的：别家的、名字像的都不算', () => {
  const f = (from: string, text: string) => ({ key: 'k', via: 'Gmail', from, code: '1', shown: '', text, grave: false, at: 0 })
  assert.equal(baseOf('dticket.railway.co.th'), 'railway.co.th')
  assert.equal(baseOf('accounts.google.com'), 'google.com')
  assert.equal(fits(f('info@x.com', 'your code'), 'x.com'), true)
  assert.equal(fits(f('no-reply@accounts.google.com', 'code'), 'mail.google.com'), true)
  assert.equal(fits(f('security@facebookmail.com', '123456 is your code'), 'www.facebook.com'), true)
  assert.equal(fits(f('短信', 'Your Grab code is 1234'), 'food.grab.com'), true)
  // 骗子的网站让你登录银行，再等银行的码
  assert.equal(fits(f('alert@kasikornbank.com', 'Your KBank code is 1234'), 'kbank-verify.com'), false)
  assert.equal(fits(f('info@x.com', 'x.com code 1234'), 'x.co'), false)
  assert.equal(fits(f('短信', 'Your Grab code is 1234'), 'grab.xyz'), false, '名字一样、后缀便宜的多半是仿的')
  assert.equal(fits(f('短信', 'Your Shopee code is 1234'), 'shopee.co.th'), true)
  assert.equal(fits(f('短信', 'Your verification code is 1234'), 'code.com'), false, '太普通的字不算')
  assert.equal(fits(f('noreply@github.com', 'GitHub: 1234, github.com'), 'github.io'), false, '写明了是另一个网站的')
  // 邮件底下的链接不算是它们发的
  const foot = f('automated@airbnb.com', 'Your code 1234 https://airbnb.com https://facebook.com/airbnb https://apps.apple.com/x https://play.google.com/y instagram.com linkedin.com')
  for (const site of ['www.facebook.com', 'appleid.apple.com', 'accounts.google.com', 'instagram.com', 'linkedin.com']) assert.equal(fits(foot, site), false, site)
  assert.equal(fits(foot, 'www.airbnb.com'), true)
  assert.equal(fits({ ...f('短信', 'code 1234'), anon: true }, 'x.com'), false)
  for (const site of ['sites.google.com', 'evil.github.io', 'evil.vercel.app', 'evil.wordpress.com', 'evil.pages.dev']) assert.equal(shared(site), true, site)
  for (const site of ['accounts.google.com', 'github.com', 'vercel.com', 'wordpress.com', 'x.com', '127.0.0.1:8080']) assert.equal(shared(site), false, site)
})

const block = async () => ((await s.state()).items.findLast((i) => i.card?.type === 'browser')!.card as any).block
const LOGIN = () => [{ do: 'type', ref: ref('手机号'), text: '0812345678' }, { do: 'click', ref: ref('获取验证码') }]
/** 走到要验证码那一步 */
async function toCode() {
  ai.queue.push(open('/sms', '登录'), act(LOGIN), OK)
  await s.say(`用 0812345678 登录 ${at('/sms')}`)
  return s.until((x) => x.items.findLast((i) => i.card?.type === 'browser' && (i.card as any).block?.kind === 'code'))
}
const sms = async (text: string, k = key) => fetch(`${s.url}/sms/${k}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ text }) })
let key = ''

test('连 iPhone 短信：打开的网页教你怎么设，第一条短信到了就算连上', { skip }, async () => {
  const r = await s.api('POST', '/v1/connectors/sms/connect', {})
  assert.equal(r.status, 'connecting')
  const pc = await (await fetch(r.authUrl)).text()
  assert.match(pc, /用 iPhone 扫这个码/)
  assert.doesNotMatch(pc, /\/sms\/[\w-]{32}"/, '电脑上那页不写出地址')
  const phone = await (await fetch(r.authUrl, { headers: { 'user-agent': 'Mozilla/5.0 (iPhone; CPU iPhone OS 26_2 like Mac OS X)' } })).text()
  key = /\/sms\/([\w-]{32})"/.exec(phone)![1]!
  assert.equal((await sms('x', 'a'.repeat(32))).status, 404)
  assert.equal((await fetch(r.authUrl.replace(/.$/, (x: string) => (x === '_' ? 'a' : '_')))).status, 404)
  assert.equal((await sms('这条只是试一下')).status, 200)
  await s.until((x) => x.connectors.find((c) => c.id === 'sms')!.status === 'on')
})

test('要验证码时先问一次；你点了允许，它自己等短信、填好、接着做。码不给 AI，也不存', { skip }, async () => {
  const item = await toCode()
  assert.deepEqual((item!.card as any).block.auto, { state: 'ask', from: '短信' })
  // 没点允许以前，来了也不用
  await sms('【别家】您的验证码是 111111')
  await new Promise((r) => setTimeout(r, 400))
  assert.equal((await block()).auto.state, 'ask')
  const n = ai.got.length
  await s.act(item!.id, { type: 'autocode', always: true })
  await s.until((x) => x.run.label === '在等验证码')
  // 别家的不会自己填，盖住码给你认
  const odd = await s.until((x) => { const b = (x.items.findLast((i) => i.card?.type === 'browser')!.card as any).block; return b?.auto?.state === 'found' && b })
  assert.match(odd.auto.text, /【别家】.*••••••/)
  assert.doesNotMatch(JSON.stringify(odd), /111111/)
  await sms('127.0.0.1 的验证码是 998877')
  await s.idle()
  assert.equal(ai.got.length, n + 1, '等的时候没有问 AI')
  assert.match(result(), /用户填好了验证码/)
  const all = JSON.stringify([ai.got, (await s.state()).items, (await s.state()).activities])
  assert.doesNotMatch(all, /998877|111111/)
  assert.ok((await s.state()).grants.some((g) => g.key === 'code:127.0.0.1'))
})

test('允许过的网站不再问；收到的看不出是谁的，你认一次，以后就记得', { skip }, async () => {
  await toCode()
  assert.equal((await block()).auto.state, 'looking')
  await sms('【小铺】验证码 998877，5 分钟内有效')
  const item = await s.until((x) => x.items.findLast((i) => i.card?.type === 'browser' && /小铺/.test((i.card as any).block?.auto?.text ?? '')))
  await s.act(item!.id, { type: 'autocode' })
  await s.idle()
  assert.match(result(), /登录成功/)
  // 第二次：同一家发来的直接用
  await toCode()
  await sms('【小铺】验证码 998877，5 分钟内有效。')
  await s.idle()
  assert.match(result(), /登录成功/)
})

test('付款用的码来了也不碰，让你自己填；你打「不用了」不会当成允许', { skip }, async () => {
  const item = await toCode()
  await sms('127.0.0.1：您正在支付 1,049 元，验证码 998877')
  const b = await s.until((x) => { const b = (x.items.findLast((i) => i.card?.type === 'browser')!.card as any).block; return b && !b.auto && b })
  assert.match(b.hint, /要你自己填/)
  await assert.rejects(() => s.act(item!.id, { type: 'autocode' }), /处理过/)
  await s.act(item!.id, { type: 'code', code: '998877' })
  await s.idle()
})

test('没收到：说一声没收到，能再等一次，也能自己填', { skip }, async () => {
  seekTimes.wait = 600
  const item = await toCode()
  await s.until((x) => (x.items.findLast((i) => i.card?.type === 'browser')!.card as any).block?.auto?.state === 'none')
  seekTimes.wait = 60_000
  // 在对话里说也行
  await s.say('你自己去短信里拿')
  await s.until((x) => x.run.label === '在等验证码')
  await s.act(item!.id, { type: 'code', code: '998877' })
  await s.idle()
  assert.match(result(), /登录成功/)
})

const port = new URL(at('/')).port
const field = `<input id=t type=tel placeholder="手机号"><input id=c placeholder="验证码" maxlength=6><button id=b onclick="this.textContent='59s 后重发';this.disabled=true;go()">获取验证码</button><button onclick="document.title='submitted '+c.value">登录</button>`
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms))
async function codeAt(path: string) {
  await s.api('POST', '/v1/reset')
  ai.queue.push(open(path, '登录'), act(LOGIN), OK)
  await s.say(`用 0812345678 登录 ${at(path)}`)
  return s.until((x) => x.items.findLast((i) => i.card?.type === 'browser' && (i.card as any).block?.kind === 'code'))
}
/** 某个标签页里那个格子填了什么 */
const typed = async (part: string) => {
  const b = browser as any
  const t = [...b.tabs.values()].find((t: any) => t.url.includes(part))
  return t && (await b.chrome.send('Runtime.evaluate', { expression: `document.getElementById('c')?.value + '|' + document.title`, returnByValue: true }, t.session)).result.value
}

test('弹出别家的小窗口、自己跳去别家：码只给卡片上写的那个网站', { skip }, async () => {
  // 在等的这一页弹一个别家的窗口：卡片认的还是原来那一页，别家的码不会填进来
  page('/evil', field + `<script>function go(){setTimeout(()=>window.open('http://localhost:${port}/pop'),2500)}</script>`, 'evil')
  const a = await codeAt('/evil')
  await s.until(() => ([...(browser as any).tabs.values()].some((t: any) => t.url.includes('/pop')) ? true : undefined))
  await wait(1000)
  assert.equal(((await s.state()).items.findLast((i) => i.card?.type === 'browser')!.card as any).site, '127.0.0.1')
  if ((await block()).auto.state !== 'looking') await s.act(a!.id, { type: 'autocode' })
  await sms('localhost 的验证码是 554433')
  await wait(900)
  assert.equal(await typed('/evil'), '|evil')
  await s.act(a!.id, { type: 'skip' }).catch(() => {})
  ai.queue.length = 0

  // 找的时候整页跳去了别家：原来那家的码不填进去
  page('/one', field + `<script>function go(){setTimeout(()=>location='http://localhost:${port}/two',2500)}</script>`, 'one')
  page('/two', `<p>输入验证码</p><input id=c placeholder="验证码" maxlength=6><button onclick="document.title='submitted '+c.value">登录</button>`, 'two')
  const b = await codeAt('/one')
  if ((await block())?.auto?.state !== 'looking') await s.act(b!.id, { type: 'autocode' })
  for (let i = 0; i < 80 && !(await typed('/two')); i++) await wait(100)
  await sms('127.0.0.1 的验证码是 665544')
  await wait(1200)
  assert.equal(await typed('/two'), '|two')
  ai.queue.length = 0
})

test('按了停止：不再找，后来的码也不填，顶上不再写着在等', { skip }, async () => {
  const item = await codeAt('/sms')
  if ((await block()).auto.state !== 'looking') await s.act(item!.id, { type: 'autocode' })
  await s.until((x) => x.run.label === '在等验证码')
  await s.api('POST', '/v1/run/stop')
  await wait(300)
  assert.equal((await block()).auto.state, 'ask')
  const n = ai.got.length
  await sms('127.0.0.1 的验证码是 998877')
  await wait(900)
  assert.equal(ai.got.length, n)
  assert.equal((await block()).auto.state, 'ask')
  assert.equal((await s.state()).run.state, 'idle')
})
