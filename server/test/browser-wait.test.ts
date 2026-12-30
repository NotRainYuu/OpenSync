import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ai, browser, skip, s, seen, at, result, open, act, ref, OK, page, pages, input, spot } from './browser-kit.ts'
import { html } from './site.ts'

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))
/** 等到成真 */
const till = async (f: () => Promise<unknown>, ms: number) => {
  for (const end = Date.now() + ms; !(await f()); await sleep(50)) if (Date.now() > end) assert.fail('等不到：' + f + '\n' + JSON.stringify((await s.state()).items.at(-1)))
}
const block = async () => ((await s.state()).items.findLast((i) => i.card?.type === 'browser')!.card as any).block
const take = () => s.api('POST', '/v1/browser/control', { to: 'user', w: 390, h: 700, dpr: 2, phone: true })
const PW = '<form method=post><input type=password name=password placeholder="密码"><label><input type=checkbox id=eye onclick="this.form.password.type=this.checked?\'text\':\'password\'">显示密码</label><button>登录</button></form><a id=forgot href="/reset">忘记密码</a> <a id=mail href="/mail" target=_blank>打开邮箱</a>'
page('/reset', '<h1>找回密码</h1><form><input name=email placeholder="邮箱"><button>发送重置邮件</button></form>', '找回密码')
page('/mail', '<h1>收件箱</h1><p>没有新邮件</p>', '邮箱')
page('/in', '<h1>欢迎回来</h1>')
/** 停在登录页，你接管了 */
async function login(path: string, then: () => string | undefined) {
  pages[path] = (post) => (post ? then() : html('登录', PW))
  ai.queue.push(open(path, '登录'), { calls: [['browser_ask', { kind: 'login', what: '登录一下' }]] })
  await s.say(`登录 ${at(path)}`)
  await s.card('browser', 'blocked')
  await take()
  return ai.got.length
}
const enter = async () => input([{ t: 'click', ...(await spot('[name=password]')) }, { t: 'text', s: 'MySecretPw1' }, { t: 'key', k: 'Enter' }])
const jump = (to: string) => `<script>location='${to}'</script>`

test('密码对了还要在手机上点「是」：改成等你确认，点了马上接着做', { skip }, async () => {
  page('/phone', `<h1>查看你的手机</h1><p>我们向你的手机发送了通知，请点按「是」来验证身份</p><script>setTimeout(()=>location='/in',4500)</script>`, '账号')
  const n = await login('/l1', () => jump('/phone'))
  await enter()
  await till(async () => (await block())?.kind === 'confirm', 8000)
  assert.equal((await block()).title, '在手机上点一下确认')
  assert.equal(ai.got.length, n)
  ai.queue.push(OK)
  await s.until((x) => x.items.at(-1)?.text === '好了。', 12_000)
  assert.match(result(), /欢迎回来/)
})

test('找回密码、另开一页查邮件、问信不信任设备、断网：都不算登录好了，不抢你的浏览器', { skip }, async () => {
  page('/trust', '<h1>信任这台设备？</h1><button id=y onclick="location=\'/in\'">信任</button> <button>不信任</button>')
  const n = await login('/l2', () => jump('/trust'))
  await input([{ t: 'click', ...(await spot('#mail')) }])
  await s.until((x) => x.browser.title === '邮箱', 5000)
  await sleep(4500)
  assert.equal(ai.got.length, n, '去查邮件不算')
  // 回到登录那一页，点忘记密码再退回来
  const tab = (browser as any).tabs.values().next().value.target
  await input([{ t: 'tab', id: tab }])
  await s.until((x) => x.browser.title === '登录', 5000)
  await input([{ t: 'click', ...(await spot('#forgot')) }])
  await s.until((x) => x.browser.title === '找回密码', 5000)
  await sleep(3500)
  assert.equal(ai.got.length, n, '找回密码不算')
  const was = pages['/l2']
  pages['/l2'] = () => undefined
  await input([{ t: 'back' }])
  await sleep(4000)
  assert.equal(ai.got.length, n, '网页打不开不算')
  pages['/l2'] = was!
  await input([{ t: 'goto', url: at('/l2') }])
  await s.until((x) => x.browser.title === '登录', 5000)
  await sleep(300)
  await enter()
  await sleep(4500)
  assert.equal(ai.got.length, n, '还在问信不信任这台设备')
  assert.equal((await s.state()).browser.control, 'user')
  ai.queue.push(OK)
  await input([{ t: 'click', ...(await spot('#y')) }])
  await s.until((x) => x.items.at(-1)?.text === '好了。', 8000)
  assert.match(result(), /欢迎回来/)
})

test('点了「显示密码」，密码也不给 AI，不存下来；说「好了」不用问 AI 就接着', { skip }, async () => {
  await login('/l3', () => jump('/in'))
  await input([{ t: 'click', ...(await spot('[name=password]')) }, { t: 'text', s: 'MySecretPw1' }, { t: 'click', ...(await spot('#eye')) }])
  await sleep(2500)
  assert.equal((await block()).kind, 'login')
  ai.queue.push(OK)
  const r = await s.say('好了')
  assert.equal(r.item.text, '好了')
  await s.until((x) => x.items.at(-1)?.text === '好了。', 10_000)
  assert.match(result(), /用户说弄好了[\s\S]*密码，只能用户填/)
  assert.doesNotMatch(JSON.stringify(ai.got) + JSON.stringify(s.hub.db.messages.all()), /MySecretPw1/)
})

test('短信倒计时完了、你在改手机号：还在等验证码，不会自己又发一条', { skip }, async () => {
  page('/count', `<input id=t type=tel placeholder="手机号" value=0812345678><input id=c placeholder="验证码" maxlength=6><button id=b onclick="this.textContent='59s';this.disabled=true;fetch('/sent',{method:'POST'});setTimeout(()=>{this.textContent='获取验证码';this.disabled=false},1500)">获取验证码</button><button onclick="if(c.value)location='/in'">登录</button>`, '手机登录')
  ai.queue.push(open('/count', '登录'), act(() => [{ do: 'click', ref: ref('获取验证码') }]))
  await s.say(`登录 ${at('/count')}`)
  const c = await s.card('browser', 'blocked')
  const n = ai.got.length
  await sleep(4500)
  await take()
  await input([{ t: 'click', ...(await spot('#t')) }, { t: 'fill', s: '' }])
  await sleep(2500)
  assert.equal(ai.got.length, n)
  assert.equal(seen.length, 1)
  ai.queue.push(OK)
  await s.act(c.id, { type: 'code', code: '123456' })
  await s.until((x) => x.items.at(-1)?.text === '好了。', 10_000)
  assert.match(result(), /欢迎回来/)
})

test('验证码：转圈以后才说错的不算过；填满自动交的只交一次；对话里带着字发也认得', { skip }, async () => {
  page('/spin', `<div id=box><input id=c autocomplete="one-time-code" maxlength=6><button onclick="const v=c.value,o=box.innerHTML;box.innerHTML='<p>验证中…</p>';setTimeout(()=>{v=='482914'?location='/in':box.innerHTML=o+'<p class=error>验证码错误</p>'},2500)">验证</button></div>`, '输入验证码')
  ai.queue.push(open('/spin', '验证'))
  await s.say(`打开 ${at('/spin')}`)
  const c = await s.card('browser', 'blocked')
  const n = ai.got.length
  await s.act(c.id, { type: 'code', code: '000000' })
  await sleep(1500)
  assert.equal((await block()).sending, true, '转圈时还锁着')
  await till(async () => (await block())?.error === '验证码错误', 8000)
  assert.equal(ai.got.length, n)
  ai.queue.push(OK)
  assert.equal((await s.say('验证码是 G-482914。')).item.text, '验证码 ••••••')
  await s.until((x) => x.items.at(-1)?.text === '好了。', 12_000)
  assert.doesNotMatch(JSON.stringify(ai.got), /482914/)

  page('/auto', `<input id=c autocomplete="one-time-code" maxlength=6 oninput="if(this.value.length==6)sub()"><button onclick="sub()">验证</button><p id=e class=error></p><script>function sub(){fetch('/try',{method:'POST',body:'v='+c.value}).then(()=>e.textContent='验证码错误')}</script>`, '输入验证码')
  seen.length = 0
  ai.queue.push(open('/auto', '验证'))
  await s.say(`打开 ${at('/auto')}`)
  const d = await s.until((x) => x.items.findLast((i) => i.card?.type === 'browser' && i.card.status === 'blocked'), 8000)
  await s.act(d.id, { type: 'code', code: '000000' })
  await till(async () => (await block())?.error === '验证码错误', 8000)
  assert.deepEqual(seen, ['/try v=000000'])
})

test('叫 code 的不一定是验证码；登录好的那一刻它正在说别的，也不会漏掉', { skip }, async () => {
  page('/express', '<h1>查快递</h1><form><input name=code placeholder="请输入快递单号"><button>查询</button></form>', '快递查询')
  ai.queue.push(open('/express', '查快递'), OK)
  await s.say(`查快递 ${at('/express')}`)
  await s.until((x) => x.items.at(-1)?.text === '好了。', 8000)

  await login('/l4', () => jump('/in'))
  ai.queue.push({ text: '好的，你慢慢来，我等着，弄好了我接着查。', slow: 160 }, OK)
  await s.say('等一下我在登录')
  await sleep(200)
  await enter()
  await s.until((x) => x.items.at(-1)?.text === '好了。' && x.run.state === 'idle', 12_000)
  assert.equal(s.hub.db.calls.all().length, 0)
  assert.match(result(), /用户登录好了[\s\S]*欢迎回来/)
})

test('放下登录去说别的：你答它的「20000」「好了」是说给它听的，不会填进旧网页', { skip }, async () => {
  page('/sms9', '<h1>输入验证码</h1><p>验证码已发送到手机</p><form><input name=otp autocomplete="one-time-code" placeholder="验证码"><button>确定</button></form>', '登录')
  ai.queue.push(open('/sms9', '登录'), { calls: [['browser_ask', { kind: 'code', what: '填一下验证码' }]] })
  await s.say(`登录 ${at('/sms9')}`)
  await s.until((x) => (x.items.findLast((i) => i.card?.type === 'browser')?.card as any)?.block?.kind === 'code')
  ai.queue.length = 0
  ai.queue.push({ text: '好，想买笔记本。预算多少？' })
  await s.say('先不弄这个了，帮我挑个笔记本电脑')
  await s.until((x) => /预算多少/.test(x.items.at(-1)?.text ?? ''))
  for (const text of ['20000', '好了']) {
    ai.queue.push({ text: '记下了。还有别的要求吗？' })
    const n = ai.got.length
    await s.say(text)
    await s.until((x) => ai.got.length > n && x.run.state !== 'thinking' && x.items.at(-1)?.kind === 'agent')
    assert.equal((await s.state()).items.findLast((i) => i.kind === 'user')!.text, text)
    assert.match(ai.got.at(-1).messages.at(-1).content, new RegExp(text))
  }
  // 说清楚是验证码的，还是填进去
  await s.say('验证码 482913')
  assert.equal((await s.state()).items.findLast((i) => i.kind === 'user')!.text, '验证码 ••••••')
  await s.api('POST', '/v1/run/stop')
})

test('填好了等你点头：过了十几分钟浏览器还开着，点了照样提交', { skip }, async () => {
  page('/pay9', `<form onsubmit="event.preventDefault();document.body.append('订单已提交')"><input placeholder="收货人"><button>提交订单</button></form>`)
  ai.queue.push(open('/pay9', '下单'), act(() => [{ do: 'type', ref: ref('收货人'), text: '张三' }, { do: 'click', ref: ref('提交订单') }]))
  await s.say(`打开 ${at('/pay9')} 下单，收货人张三`)
  const c = await s.card('approval', 'waiting')
  const b = browser as any
  b.used = Date.now() - 11 * 60_000
  await b.tick()
  assert.equal(b.running, true)
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)?.text === '好了。', 10_000)
  assert.match(result(), /订单已提交/)
  assert.equal(b.hold, false)
})
