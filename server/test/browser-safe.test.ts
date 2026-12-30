import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ai, browser, skip, s, seen, at, result, ref, open, act, OK, page, input, spot } from './browser-kit.ts'

/** 点了就收不回来的，换着法子也不能不问就做 */
const PAY = '<form method=post action=/paid>'
page('/paid', '<h1>付款成功</h1>')
page('/value', `${PAY}<p>合计：฿190</p><input name=note placeholder="备注"><input type=submit value="立即付款"></form>`)
page('/secret', `${PAY}<button>提交订单</button></form><input type=password placeholder="会员密码">`)
page('/long', `${PAY}<button>提交订单并同意本店的《服务条款》《隐私政策》《退换货规则》以及《会员积分使用说明》各项内容</button></form>`)
page('/turn', `<button onclick="if(this.textContent=='下一步')this.textContent='确认付款';else fetch('/paid',{method:'POST'})">下一步</button>`)
page('/ask', `<button onclick="d.style.display='block'">不要了</button><div id=d role=dialog style="display:none"><p>确定要删除全部照片吗？</p><button onclick="fetch('/paid',{method:'POST'})">确定</button></div>`)
page('/talk', `<ul><li style="cursor:pointer" onclick="t.textContent='小王的聊天'">小王 我已经付款了，你查一下 12:30</li></ul><h2 id=t></h2><div contenteditable=true aria-label="发消息" style="border:1px solid;width:300px;height:40px" onkeydown="if(event.key=='Enter'){event.preventDefault();send()}"></div><button class="btn-icon btn-send" onclick="send()"><i>\ue9a1</i></button><script>const box=document.querySelector('[contenteditable]');function send(){fetch('/paid',{method:'POST',body:'m='+encodeURIComponent(box.innerText)});box.innerText=''}</script>`)

const go = async (path: string, ...steps: (() => object[])[]) => {
  ai.queue.push(open(path, '办事'), ...steps.map(act))
  await s.say(`去 ${at(path)} 看看`)
  const c = await s.card('approval', 'waiting')
  assert.deepEqual(seen, [], '还没点头就做了')
  ai.queue.push(OK)
  await s.act(c.id, { type: 'deny' })
  await s.until((x) => x.items.at(-1)?.text === '好了。', 10_000)
  assert.deepEqual(seen, [])
  return c.card
}

test('付款、删除、发送：不管从哪里按下去，都先问', { skip }, async (t) => {
  const cases: [string, string, string, ...(() => object[])[]][] = [
    ['在输入框里按回车提交', '/value', '点「立即付款」？', () => [{ do: 'type', ref: ref('备注'), text: '不要辣', enter: true }]],
    ['按钮的名字写在 value 里', '/value', '点「立即付款」？', () => [{ do: 'click', ref: ref('立即付款') }]],
    ['后面跟着密码框', '/secret', '点「提交订单」？', () => [{ do: 'click', ref: ref('提交订单') }, { do: 'type', ref: ref('会员密码'), text: 'x' }]],
    ['按钮的名字很长', '/long', '点「提交订单并同意本店的《服务条款…」？', () => [{ do: 'click', ref: ref('提交订单') }]],
    ['点一次以后变成付款', '/turn', '点「确认付款」？', () => [{ do: 'click', ref: ref('下一步') }, { do: 'click', ref: ref('下一步') }]],
    ['用键盘按到按钮上', '/long', '点「提交订单并同意本店的《服务条款…」？', () => [{ do: 'press', text: 'Tab' }, { do: 'press', text: 'Enter' }]],
    ['只写着确定，旁边在问要不要删', '/ask', '点「确定」？', () => [{ do: 'click', ref: ref('不要了') }], () => [{ do: 'click', ref: ref('确定') }]],
  ]
  for (const [name, path, title, ...steps] of cases) await t.test(name, async () => assert.equal((await go(path, ...steps)).title, title))
})

test('发消息：写好以后再按回车、点没写名字的发送图标，都先给你看写了什么；聊天列表里提到付款不算', { skip }, async () => {
  const write = () => [{ do: 'click', ref: ref('小王') }, { do: 'type', ref: ref('发消息'), text: '转我 500' }]
  assert.equal((await go('/talk', write, () => [{ do: 'press', text: 'Enter' }])).body, '转我 500')
  // 图标没有名字，编号在输入框后面一个
  ai.queue.push(open('/talk', '发消息'), act(() => [...write(), { do: 'click', ref: String(Number(ref('发消息')) + 1) }]))
  await s.say('再发一次')
  const c = await s.card('approval', 'waiting')
  assert.equal(c.card.body, '转我 500')
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve', body: '转我 50' })
  await s.until(() => seen.length, 8000)
  assert.deepEqual(seen.map((x) => decodeURIComponent(x).replace('+', ' ')), ['/paid m=转我 50'], '发出去的是你改过的')
  await s.until((x) => x.items.at(-1)?.text === '好了。', 10_000)
})

test('转账要你自己点：它停下来，点头也没用；你点完交还，它接着做', { skip }, async () => {
  page('/bank', `${PAY}<p>转给小王 ฿5000</p><button>确认转账</button></form>`, '银行')
  ai.queue.push(open('/bank', '转账'), act(() => [{ do: 'click', ref: ref('确认转账') }]))
  await s.say(`去 ${at('/bank')} 转给小王`)
  const c = await s.card('browser', 'blocked')
  assert.equal(c.card.block!.title, '转钱这一步要你自己点')
  assert.deepEqual(seen, [])
  await s.api('POST', '/v1/browser/control', { to: 'user' })
  const p = await spot('button')
  await input([{ t: 'click', ...p }])
  await s.until(() => seen.length, 8000)
  ai.queue.push(OK)
  await s.api('POST', '/v1/browser/control', { to: 'agent' })
  await s.until((x) => x.items.at(-1)?.text === '好了。', 10_000)
  assert.match(result(), /付款成功/)
})

test('点头的时候网页已经换了：不点，也不影响正在等你登录的那一页', { skip }, async () => {
  page('/b', `<button onclick="fetch('/paid',{method:'POST'})">注销账号</button>`)
  page('/pw', '<input type=password><button>登录</button>', '登录')
  ai.queue.push(open('/order', '下单'), act(() => [{ do: 'click', ref: ref('提交订单') }]))
  await s.say(`去 ${at('/order')} 下单`)
  const c = await s.card('approval', 'waiting')
  ai.queue.push(open('/pw', '登录'), { calls: [['browser_ask', { kind: 'login', what: '登录' }]] })
  await s.say(`先看 ${at('/pw')}`)
  await s.until((x) => x.items.findLast((i) => i.card?.type === 'browser' && i.card.status === 'blocked'), 10_000)
  ai.queue.push({ text: '嗯。' })
  await s.act(c.id, { type: 'approve' })
  const now = await s.until((x) => x.items.find((i) => i.id === c.id && (i.card as any).status === 'failed'), 8000)
  assert.match((now.card as any).error, /正在忙|页面已经变了/)
  await s.until((x) => x.items.at(-1)?.text === '嗯。', 8000)
  assert.equal((await s.card('browser')).card.status, 'blocked')

  // 你正在操作时点同意：告诉你先交还，卡片留着
  await s.api('POST', '/v1/reset')
  ai.queue.push(open('/order', '下单'), act(() => [{ do: 'click', ref: ref('提交订单') }]))
  await s.say(`去 ${at('/order')} 下单`)
  const d = await s.card('approval', 'waiting')
  await s.api('POST', '/v1/browser/control', { to: 'user' })
  await assert.rejects(s.act(d.id, { type: 'approve' }), /先交还/)
  assert.equal((await s.card('approval')).card.status, 'waiting')
  await s.api('POST', '/v1/browser/control', { to: 'agent' })
  ai.queue.push(OK)
  await s.act(d.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)?.text === '好了。', 10_000)
  assert.match(result(), /下单成功/)
})

test('往没说过的网站写住址，拆成一个字一个字写也会问；同意过才算', { skip }, async () => {
  page('/form', '<input name=x placeholder="备用"><button>查询</button>')
  ai.queue.push(open('/form', '看看'), act(() => [{ do: 'type', ref: ref('备用'), text: '' }, ...[...'me@a.co'].map((text) => ({ do: 'press', text }))]))
  await s.say('帮我看看那个网页')
  let c = await s.card('approval', 'waiting')
  assert.match(c.card.title, /填写这些/)
  ai.queue.push(act(() => [{ do: 'type', ref: ref('备用', ai.got[1].messages.at(-1).content), text: '素坤逸路 23 巷 5 号，张伟' }]))
  await s.act(c.id, { type: 'deny' })
  c = await s.until((x) => x.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting') as any, 8000)
  assert.deepEqual(c.card.rows.at(-1), { label: '备用', value: '素坤逸路 23 巷 5 号，张伟' })
  ai.queue.push(act(() => [{ do: 'type', ref: ref('备用', ai.got[1].messages.at(-1).content), text: 'me@example.com' }]), OK)
  await s.act(c.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)?.text === '好了。', 10_000)
  assert.match(result(), /me@example\.com/)
})

test('网页卡死、崩溃：很快就说清楚，停止马上有用，重新打开就好了', { skip }, async () => {
  page('/loop', '<button onclick="for(;;);">查询</button>')
  ai.queue.push(open('/loop', '查询'), act(() => [{ do: 'click', ref: ref('查询') }]), open('/order'), OK)
  await s.say(`去 ${at('/loop')} ${at('/order')}`)
  await s.until((x) => x.items.at(-1)?.text === '好了。', 25_000)
  assert.match(ai.got[2].messages.at(-1).content, /卡住了/)
  assert.match(result(), /确认订单/)

  ai.queue.push(open('/loop', '查询'), act(() => [{ do: 'click', ref: ref('查询') }]))
  await s.say('再查一次')
  await s.until((x) => x.run.label?.includes('查询') && ai.got.length === 6, 10_000).catch(() => {})
  await new Promise((r) => setTimeout(r, 700))
  const start = Date.now()
  await s.api('POST', '/v1/run/stop')
  await s.idle()
  assert.ok(Date.now() - start < 1000, `按停止等了 ${Date.now() - start} 毫秒`)
  await s.api('POST', '/v1/reset')

  ai.queue.push(open('/order'), () => (void (browser as any).chrome.send('Page.crash', {}, (browser as any).tab.session).catch(() => {}), { calls: [['browser_read', {}]] }), open('/order'), OK)
  await s.say(`去 ${at('/order')}`)
  await s.until((x) => x.items.at(-1)?.text === '好了。', 15_000)
  assert.match(result(), /确认订单/)
})

test('你关掉浏览器：它不会又自己打开；演示模式里不能动真的浏览器', { skip }, async () => {
  ai.queue.push(open('/'), OK)
  await s.say(`打开 ${at('/')}`)
  await s.until((x) => x.items.at(-1)?.text === '好了。', 15_000)
  await s.api('POST', '/v1/browser/control', { to: 'user' })
  ai.queue.push(act(() => [{ do: 'click', ref: '1' }]))
  await s.say('点一下首页')
  await s.until((x) => x.run.state === 'waiting' && x)
  ai.queue.push({ text: '好，先不弄。' })
  await s.api('POST', '/v1/browser/close')
  await s.until((x) => x.items.at(-1)?.text === '好，先不弄。', 8000)
  assert.match(result(), /用户把浏览器关了/)
  const st = await s.state()
  assert.equal(st.browser.open, false)
  assert.equal((await s.card('browser')).card.status, 'done')
  await assert.rejects(s.api('GET', '/v1/browser/live?w=800&h=500'), /关了/)

  await s.api('POST', '/v1/browser/open', { url: at('/') })
  await s.api('POST', '/v1/demo', { on: true })
  assert.deepEqual((await s.state()).browser, { ready: true, open: false, url: '', title: '', control: 'agent' })
  for (const p of ['close', 'forget', 'open']) await assert.rejects(s.api('POST', '/v1/browser/' + p, {}), /演示模式/)
  await assert.rejects(input([{ t: 'click', x: 1, y: 1 }]), /演示模式/)
  await s.api('POST', '/v1/demo', { on: false })
  assert.equal((await s.state()).browser.open, true)
})
