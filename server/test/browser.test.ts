import assert from 'node:assert/strict'
import { test } from 'node:test'
import { WebSocket } from 'ws'
import { ai, browser, page, skip, s, seen, at, result, ref, open, act, OK, input, spot } from './browser-kit.ts'

test('打开、填表、搜索：页面变成很短的文字，只说变化', { skip }, async () => {
  ai.queue.push(open('/'), act(() => [{ do: 'click', ref: ref('加载更多') }]), act(() => [{ do: 'type', ref: ref('搜商品', ai.got[1].messages.at(-1).content), text: '炒饭' }, { do: 'select', ref: ref('曼谷', ai.got[1].messages.at(-1).content), text: '清迈' }, { do: 'click', ref: ref('搜索', ai.got[1].messages.at(-1).content) }]), OK)
  await s.say(`打开 ${at('/')} 看看`)
  const st = await s.until((x) => x.run.state === 'idle' && x.items.at(-1)?.text === '好了。' && x, 30_000)
  const first = ai.got[1].messages.at(-1).content as string
  assert.match(first, /标题：小店/)
  assert.match(first, /# 今日商品/)
  assert.match(first, /\[\d+ 输入 搜商品 = 空\]/)
  assert.match(first, /\[\d+ 下拉 .*= 曼谷；可选 曼谷｜清迈\]/)
  assert.match(first, /\[\d+ ☐ 只看现货\]/)
  assert.doesNotMatch(first, /秘密/)
  const second = ai.got[2].messages.at(-1).content as string
  assert.match(second, /新出现的：[\s\S]*商品 5 ฿50/)
  assert.ok(second.length < first.length / 2, '第二次只说变化')
  assert.match(result(), /找「炒饭」在清迈/)
  const card = st.items.find((i) => i.card?.type === 'browser')!.card as any
  assert.equal(card.status, 'done')
  assert.equal(card.title, '看看小店')
  assert.match(card.shot, /^\/v1\/files\/f/)
  assert.equal((await fetch(s.url + card.shot, { headers: { authorization: 'Bearer test-token' } })).headers.get('content-type'), 'image/jpeg')
})

test('登录 → 两步验证：停下来等你，等的时候一次都不问 AI，填完马上自己接着做', { skip }, async () => {
  ai.queue.push(open('/signin', '查订单'), { calls: [['browser_ask', { kind: 'login', what: '登录小店' }]] })
  await s.say(`登录 ${at('/signin')} 查一下订单`)
  const c = await s.card('browser', 'blocked')
  assert.deepEqual(c.card.block, { kind: 'login', title: '登录小店' })
  assert.equal((await s.until((x) => x.run.state === 'waiting' && x)).run.label, '等你登录')
  const asked = ai.got.length

  // 你接管，自己打密码
  assert.equal((await s.api('POST', '/v1/browser/control', { to: 'user', w: 390, h: 700, dpr: 3, phone: true })).control, 'user')
  assert.equal((await s.card('browser')).card.status, 'user')
  const { x, y } = await spot('input[name=email]')
  await input([{ t: 'click', x, y }, { t: 'text', s: 'me@example.com' }, { t: 'key', k: 'Tab' }, { t: 'text', s: 'wrong' }, { t: 'key', k: 'Enter' }])
  await s.until((x) => (x.items.findLast((i) => i.card?.type === 'browser')!.card as any).block?.error === '密码不正确', 8000)
  await input([{ t: 'click', ...(await spot('input[name=email]')) }, { t: 'fill', s: 'me@example.com', go: true }, { t: 'fill', s: 'right', go: true }])

  // 自动变成要验证码，不用问 AI
  const code = await s.until((x) => x.items.findLast((i) => i.card?.type === 'browser' && i.card.block?.kind === 'code'), 10_000)
  assert.match((code.card as any).block.hint, /138\*\*\*\*0000/)
  await s.act(code.id, { type: 'code', code: '000000' })
  await s.until((x) => (x.items.findLast((i) => i.card?.type === 'browser')!.card as any).block?.error === '验证码错误', 15_000)
  assert.equal(ai.got.length, asked, '等的时候不能问 AI')

  ai.queue.push({ text: '订单 **A-1024** 明天送到。' })
  const start = Date.now()
  await s.act(code.id, { type: 'code', code: '123 456' })
  await s.until((x) => x.run.state === 'idle' && x.items.at(-1)?.text?.includes('A-1024') && x, 15_000)
  assert.ok(Date.now() - start < 9000, `填完到答完用了 ${Date.now() - start} 毫秒`)
  assert.equal(ai.got.length, asked + 1, '接着做只问一次')
  assert.match(result(), /用户填好了验证码[\s\S]*欢迎回来[\s\S]*A-1024/)
  // 只查对话。工具说明里本来就有 right（右键）这个词
  const all = JSON.stringify(ai.got.map((g) => g.messages)) + JSON.stringify((await s.state()).items)
  assert.doesNotMatch(all, /123456|123 456|"right"/, '密码和验证码不能给 AI，也不能存下来')
  assert.equal((await s.state()).browser.control, 'agent')
  assert.equal((await s.card('browser')).card.status, 'done')
})
test('先填手机号再发验证码：发出去以后才来问你；在对话里直接打数字也行', { skip }, async () => {
  ai.queue.push(open('/sms', '登录'), act(() => [{ do: 'type', ref: ref('手机号'), text: '0812345678' }, { do: 'click', ref: ref('获取验证码') }]))
  await s.say(`用 0812345678 登录 ${at('/sms')}`)
  const c = await s.card('browser', 'blocked')
  assert.equal(c.card.block!.kind, 'code')
  assert.equal(ai.got.length, 2)
  ai.queue.push({ text: '登录好了。' })
  const r = await s.say('998877')
  assert.equal(r.item.text, '验证码 ••••••')
  await s.until((x) => x.items.at(-1)?.text === '登录好了。', 15_000)
  assert.match(result(), /登录成功，手机 0812345678/)
  assert.doesNotMatch(JSON.stringify(ai.got), /998877/)
})

test('六个格子的验证码也能填', { skip }, async () => {
  ai.queue.push(open('/six', '验证'))
  await s.say(`打开 ${at('/six')}`)
  const c = await s.card('browser', 'blocked')
  ai.queue.push(OK)
  await s.act(c.id, { type: 'code', code: '246810' })
  await s.until((x) => x.items.at(-1)?.text === '好了。', 15_000)
  assert.deepEqual(seen, ['/six-done v=246810'])
  assert.match(result(), /通过了/)
})

test('浏览器关过也不要紧：你填的时候再打开，停在原来那一页', { skip }, async () => {
  ai.queue.push(open('/six', '验证'))
  await s.say(`打开 ${at('/six')}`)
  const c = await s.card('browser', 'blocked')
  await browser.close()
  assert.equal((await s.state()).browser.open, false)
  assert.equal((await s.card('browser')).card.status, 'blocked')
  ai.queue.push(OK)
  await s.act(c.id, { type: 'code', code: '135790' })
  await s.until((x) => x.items.at(-1)?.text === '好了。', 20_000)
})

test('实时画面：先来状态和画面，动了才再传', { skip }, async () => {
  ai.queue.push(open('/'), OK)
  await s.say(`打开 ${at('/')}`)
  await s.until((x) => x.items.at(-1)?.text === '好了。', 15_000)
  await assert.rejects(s.api('GET', '/v1/browser/live', undefined, 'bad'), /配对/)
  const stop = new AbortController()
  const r = await fetch(`${s.url}/v1/browser/live?w=800&h=500&dpr=1`, { headers: { authorization: 'Bearer test-token' }, signal: stop.signal })
  let buf = Buffer.alloc(0)
  const got: [number, Buffer][] = []
  void (async () => {
    try {
      for await (const c of r.body!) {
        buf = Buffer.concat([buf, c])
        while (buf.length >= 5 && buf.length >= 5 + buf.readUInt32BE(0)) {
          const n = buf.readUInt32BE(0)
          got.push([buf[4]!, Buffer.from(buf.subarray(5, 5 + n))])
          buf = buf.subarray(5 + n)
        }
      }
    } catch {}
  })()
  const wait = async (f: () => unknown) => {
    for (const end = Date.now() + 5000; !f(); await new Promise((r) => setTimeout(r, 20))) if (Date.now() > end) assert.fail('等不到画面')
  }
  await wait(() => got.some(([t]) => t === 1) && got.some(([t]) => t === 2))
  const [, pic] = got.find(([t]) => t === 1)!
  assert.deepEqual([pic.readUInt16BE(0), pic.readUInt16BE(2)], [1280, 800])
  assert.deepEqual([...pic.subarray(4, 6)], [0xff, 0xd8])
  const info = () => JSON.parse(got.findLast(([t]) => t === 2)![1].toString())
  assert.equal(info().title, '小店')
  await new Promise((r) => setTimeout(r, 600))
  const still = got.filter(([t]) => t === 1).length
  await new Promise((r) => setTimeout(r, 1000))
  assert.ok(got.filter(([t]) => t === 1).length <= still + 1, '网页没动就不传')
  // 接管以后点输入框，就告诉你该出键盘了
  await s.api('POST', '/v1/browser/control', { to: 'user', w: 390, h: 640, dpr: 2, phone: true })
  await wait(() => info().w === 390)
  await input([{ t: 'click', ...(await spot('input[name=q]')) }, { t: 'text', s: '面' }])
  await wait(() => info().focus?.value === '面')
  assert.equal(info().focus.label, '搜商品')
  await s.api('POST', '/v1/browser/control', { to: 'agent' })
  await wait(() => info().w === 1280 && info().control === 'agent')
  stop.abort()
})

test('看和操作走一条线：没说看到就只来两张，说了接着来最新的，慢多久都不会冻住', { skip }, async () => {
  page('/count', `<div id=n style="font-size:90px">0</div><input id=q><script>let n = 0; setInterval(() => (document.querySelector('#n').textContent = ++n), 30)</script>`)
  ai.queue.push(open('/count'), OK)
  await s.say(`打开 ${at('/count')}`)
  await s.until((x) => x.items.at(-1)?.text === '好了。', 15_000)
  const url = s.url.replace('http', 'ws') + '/v1/browser/live?w=800&h=500&dpr=1'
  const no = await new Promise<number>((ok) => new WebSocket(url).on('unexpected-response', (_q, r) => ok(r.statusCode!)).on('error', () => {}))
  assert.equal(no, 401)
  const ws = new WebSocket(url, { headers: { authorization: 'Bearer test-token' } })
  const got: [number, Buffer][] = []
  ws.on('message', (d: Buffer) => got.push([d[0]!, d.subarray(1)]))
  const frames = () => got.filter(([t]) => t === 1).length
  const told = () => got.filter(([t]) => t === 3).map(([, b]) => JSON.parse(String(b)))
  const wait = async (f: () => unknown, what: string) => {
    for (const end = Date.now() + 5000; !f(); await new Promise((r) => setTimeout(r, 10))) if (Date.now() > end) assert.fail('等不到' + what)
  }
  const rest = (ms: number) => new Promise((r) => setTimeout(r, ms))
  await wait(() => frames() === 2, '头两张')
  // 没接管就动手：说一声不行，线不断
  ws.send(JSON.stringify({ events: [{ t: 'reload' }] }))
  ws.send('乱写的')
  await wait(() => told().length, '回话')
  assert.equal(told()[0].error.code, 'control')
  for (let i = 0; i < 8; i++) {
    const n = frames()
    await rest(150)
    assert.equal(frames(), n, '没说看到，就不再来')
    ws.send('{"seen":1}')
    await wait(() => frames() === n + 1, `第 ${n + 1} 张`)
  }
  await s.api('POST', '/v1/browser/control', { to: 'user' })
  const box = await spot('#q')
  const send = (...events: object[]) => ws.send(JSON.stringify({ events }))
  // 一口气发，不等回话：先后不能乱
  send({ t: 'click', ...box })
  for (const c of '一二三四五') send({ t: 'text', s: c })
  send({ t: 'key', k: 'Backspace' })
  send({ t: 'key', k: 'a', mods: 2 }, { t: 'key', k: 'c', mods: 2 })
  await wait(() => told().some((x) => x.copied), '复制的字')
  assert.equal(told().find((x) => x.copied).copied, '一二三四')
  ws.close()
  await wait(() => !(browser as any).viewers.size, '走了')
})

test('扫码登录：扫完自己接着做；名字从标签、图标提示、网址里找', { skip }, async () => {
  ai.queue.push(open('/qr', '看消息'), { calls: [['browser_ask', { kind: 'confirm', what: '用手机扫码' }]] }, { text: '**小王**问周五聚餐。' })
  await s.say(`看看 ${at('/qr')} 上的消息`)
  const c = await s.card('browser', 'blocked')
  assert.deepEqual(c.card.block, { kind: 'confirm', title: '用手机扫码' })
  await s.until((x) => x.items.at(-1)?.text?.includes('小王'), 15_000)
  assert.match(result(), /用户弄好了[\s\S]*周五聚餐吗/)

  ai.queue.push(open('/links'), OK)
  await s.say(`打开 ${at('/links')}`)
  await s.until((x) => x.items.at(-1)?.text === '好了。', 10_000)
  assert.match(result(), /\[\d+ →next-page\].*\[\d+ 点赞\]/)
  assert.match(result(), /\[\d+ 输入 姓名 = 空\]/)
  assert.doesNotMatch(result(), /同意条款.*同意条款|^姓名|\s姓名 \[/m)
  assert.match(result(), /\[\d+ 输入 Code（验证码，只能用户填） = 空\]/)
})
