import assert from 'node:assert/strict'
import { request } from 'node:http'
import { before, test } from 'node:test'
import { boot, env, fakeAI } from './helpers.ts'

const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'secret-key-123' })
let s: Awaited<ReturnType<typeof boot>>
before(async () => {
  s = await boot()
})
/** 能自己改 Host 头的请求 */
const get = (path: string, headers: Record<string, string>) =>
  new Promise<{ status: number; text: string; headers: any }>((ok, no) => {
    const u = new URL(s.url + path)
    request({ host: u.hostname, port: u.port, path, headers }, (r) => {
      let t = ''
      r.on('data', (d) => (t += d)).on('end', () => ok({ status: r.statusCode!, text: t, headers: r.headers }))
    }).on('error', no).end()
  })

test('没有令牌什么都看不到', async () => {
  for (const [m, p] of [['GET', '/v1/state'], ['GET', '/v1/events'], ['POST', '/v1/messages'], ['POST', '/v1/pair/code'], ['GET', '/v1/files/x'], ['PUT', '/v1/ai']]) {
    const r = await fetch(s.url + p, { method: m, ...(m === 'GET' ? {} : { body: '{}' }) })
    assert.equal(r.status, 401, p)
  }
  await assert.rejects(s.api('GET', '/v1/state', undefined, 'wrong'), (e: any) => e.status === 401)
})

test('配对：码只能用一次，错 5 次作废，换到的令牌能用', async () => {
  const { code, qr } = await s.api('POST', '/v1/pair/code')
  assert.ok(qr.length >= 21 && qr.every((l: string) => l.length === qr.length && /^[01]+$/.test(l)) && qr[0].startsWith('1111111'))
  assert.match(code, /^\d{6}$/)
  const bad = code === '000000' ? '111111' : '000000'
  const pair = (c: string) => fetch(s.url + '/v1/pair', { method: 'POST', body: JSON.stringify({ code: c, device: '我的 iPhone' }) })
  assert.equal((await pair(bad)).status, 403)
  const ok = await pair(code)
  const { token } = (await ok.json()) as any
  assert.equal((await s.api('GET', '/v1/prefs', undefined, token)).proactive, 'important')
  assert.equal((await pair(code)).status, 403)
  const again = (await s.api('POST', '/v1/pair/code')).code
  for (let i = 0; i < 5; i++) await pair(again === '000000' ? '111111' : '000000')
  assert.equal((await pair(again)).status, 403)
})

test('配对页只给坐在电脑前的人看', async () => {
  const port = new URL(s.url).port
  const page = await get('/pair', { host: '127.0.0.1:' + port })
  assert.equal(page.status, 200)
  assert.match(page.text, /data:image\/png/)
  assert.equal((await get('/pair', { host: 'evil.example' })).status, 403, '别的网页把域名指到本机')
  assert.equal((await get('/pair', { host: 'localhost', 'x-forwarded-for': '1.2.3.4' })).status, 403, '经过反向代理')
})

test('断线重连：补上错过的，太久了就让客户端重新读', async () => {
  const listen = async (since: number, n: number) => {
    const c = new AbortController()
    const r = await fetch(`${s.url}/v1/events?since=${since}`, { headers: { authorization: 'Bearer test-token' }, signal: c.signal })
    const out: any[] = []
    let buf = ''
    for await (const d of r.body as any) {
      buf += Buffer.from(d).toString('utf8')
      for (let i; (i = buf.indexOf('\n\n')) >= 0; buf = buf.slice(i + 2)) if (buf.startsWith('data: ')) out.push(JSON.parse(buf.slice(6, i)))
      if (out.length >= n) break
    }
    c.abort()
    return out
  }
  const { seq } = await s.state()
  ai.queue.push({ text: '你好呀' })
  await s.say('你好')
  await s.idle()
  const list = await listen(seq, 6)
  assert.equal(list[0].item?.text, '你好')
  for (let i = 1; i < list.length; i++) assert.ok(list[i].seq > list[i - 1].seq)
  assert.deepEqual((await listen(1, 1))[0].type, 'reset')
})

test('同一条消息重发只算一次；空的和格式坏的不收', async () => {
  ai.queue.push({ text: '一次' })
  const m = { id: 'u_same_1', text: '重发' }
  await Promise.all([s.api('POST', '/v1/messages', m), s.api('POST', '/v1/messages', m)])
  const st = await s.until((x) => x.items.at(-1)!.text === '一次' && x)
  assert.equal(st.items.filter((i) => i.text === '重发').length, 1)
  await assert.rejects(s.api('POST', '/v1/messages', { text: '  ' }), /写点什么/)
  const r = await fetch(s.url + '/v1/messages', { method: 'POST', headers: { authorization: 'Bearer test-token' }, body: '{bad' })
  assert.equal(r.status, 400)
  await assert.rejects(s.api('GET', '/v1/nope'), (e: any) => e.status === 404)
})

test('图片和文件：传上去、发给 AI、再取回来；网页文件只能下载不能打开', async () => {
  const auth = { authorization: 'Bearer test-token' }
  const up = async (name: string, mime: string, body: any) => (await (await fetch(`${s.url}/v1/files?name=${encodeURIComponent(name)}&mime=${encodeURIComponent(mime)}`, { method: 'POST', headers: auth, body })).json()) as any
  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==', 'base64')
  const a = await up('图.png', 'image/png', png)
  const b = await up('说明.txt', 'text/plain', '门牌 12 号')
  const h = await up('x.html', 'text/html', '<script>1</script>')
  ai.queue.push({ text: '看到了' })
  await s.say('看看', { files: [a.id, b.id] })
  await s.until((x) => x.items.at(-1)!.text === '看到了')
  const m = ai.got.at(-1).messages.at(-1).content
  assert.match(JSON.stringify(m), /data:image\/png;base64,iVBOR/)
  assert.match(JSON.stringify(m), /门牌 12 号/)
  const back = await fetch(s.url + a.url, { headers: auth })
  assert.deepEqual(Buffer.from(await back.arrayBuffer()), png)
  const html = await fetch(s.url + h.url, { headers: auth })
  assert.match(html.headers.get('content-disposition')!, /^attachment/)
  assert.equal(html.headers.get('x-content-type-options'), 'nosniff')
  await assert.rejects(s.say('x', { files: ['../../etc/passwd'] }), /附件/)
  assert.equal((await fetch(s.url + '/v1/files/..%2F..%2Ftoken', { headers: auth })).status, 404)
  const big = await fetch(s.url + '/v1/files?name=a&mime=a/b', { method: 'POST', headers: auth, body: Buffer.alloc(21_000_000) })
  assert.equal(big.status, 413)
  assert.match(((await big.json()) as any).error.message, /最多 20 MB/)
})

test('名字、头像、偏好、记忆', async () => {
  assert.equal((await s.api('PATCH', '/v1/persona', { name: ' 小叶 ', tone: '轻松' })).name, '小叶')
  const av = await fetch(s.url + '/v1/persona/avatar', { method: 'POST', headers: { authorization: 'Bearer test-token' }, body: '<svg/>' })
  assert.equal(av.status, 400)
  await assert.rejects(s.api('PATCH', '/v1/prefs', { timezone: '火星' }), /时区/)
  const p = await s.api('PATCH', '/v1/prefs', { proactive: 'xx', quietFrom: '25:00', quiet: true })
  assert.deepEqual([p.proactive, p.quietFrom, p.quiet], ['important', '23:00', true])
  const m = await s.api('POST', '/v1/memories', { text: '住三楼' })
  assert.match((await s.api('PATCH', '/v1/memories/' + m.id, { text: '住四楼' })).from, /改的/)
  ai.queue.push({ text: '好' })
  await s.say('嗨')
  await s.until((x) => x.items.at(-1)!.text === '好')
  const sys = ai.got.at(-1).messages[0].content
  assert.match(sys, /小叶/)
  assert.match(sys, /住四楼/)
})

test('密钥不会出现在接口里', async () => {
  const all = JSON.stringify(await s.state())
  assert.doesNotMatch(all, /secret-key/)
  assert.match(all, /••••-123/)
})

test('清空对话：只清对话，提醒和记忆还在；往前翻页', async () => {
  for (let i = 0; i < 3; i++) {
    ai.queue.push({ text: 'r' + i })
    await s.say('q' + i)
    await s.until((x) => x.items.at(-1)!.text === 'r' + i)
  }
  const items = (await s.state()).items
  const older = await s.api('GET', '/v1/items?before=' + items.at(-1)!.id)
  assert.equal(older.items.at(-1).id, items.at(-2)!.id)
  await s.api('POST', '/v1/reset')
  const st = await s.state()
  assert.equal(st.items.length, 0)
  assert.equal(st.memories.length, 1)
  ai.queue.push({ text: '新的' })
  await s.say('新')
  await s.until((x) => x.items.at(-1)!.text === '新的')
  assert.equal(ai.got.at(-1).messages.length, 2)
})
