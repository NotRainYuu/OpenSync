import assert from 'node:assert/strict'
import { after, test } from 'node:test'
import { WebSocket } from 'ws'
import { ai, browser, OK, open, page, result, s, skip } from './browser-kit.ts'
import { temp } from './helpers.ts'

const { findChrome, here } = await import('../src/browser/chrome.ts')
const { guard } = await import('../src/browser/guard.ts')

/** 假的电脑：收到「开浏览器」，就在自己这边开一个，把话接过去 */
const profile = temp('far')
const ops: string[] = []
let sent = 0
let stop = new AbortController()
const post = (b: object) => s.api('POST', '/v1/pc/result', b)
async function pcOn() {
  stop = new AbortController()
  const r = await fetch(`${s.url}/v1/pc/jobs?name=FAR-PC&allow=0`, { headers: { authorization: 'Bearer test-token' }, signal: stop.signal })
  const read = r.body!.pipeThrough(new TextDecoderStream()).getReader()
  void (async () => {
    let buf = ''
    for (;;) {
      const { value, done } = await read.read().catch(() => ({ value: undefined, done: true }))
      if (done) return
      buf += value
      const lines = buf.split('\n')
      buf = lines.pop()!
      for (const l of lines.filter(Boolean)) {
        const o = JSON.parse(l)
        ops.push(o.op)
        if (o.op === 'browser') {
          const wire = here(findChrome()!, profile, await guard())
          const ws = new WebSocket(`${s.url.replace('http', 'ws')}/v1/pc/browser?id=${o.args.id}`, { headers: { authorization: 'Bearer test-token' } })
          wire.onMessage = (m) => ws.readyState === 1 && ws.send(m)
          wire.onGone = () => ws.close()
          ws.on('message', (m) => (sent++, wire.send(String(m))))
          ws.on('close', () => wire.kill())
        }
        void post({ id: o.id, ok: true, value: {} })
      }
    }
  })()
}
after(() => stop.abort())
const place = (p: string) => s.api('PATCH', '/v1/prefs', { place: p })
const go = async (p: string, more: object = {}) => {
  await s.api('POST', '/v1/reset')
  const o = open(p)
  Object.assign(o.calls[0]![1], more)
  ai.queue.push(o, OK)
  await s.say('看看小店')
  return s.idle()
}

test('选了电脑：浏览器开在电脑上，看得到、能操作；换回云端就换地方', { skip }, async () => {
  page('/far', '<p>远处的店</p>')
  await pcOn()
  await s.until((x) => x.pc.away && x.pc.name === 'FAR-PC')
  // 平常：它自己定，在云端
  let st = await go('/far')
  assert.match(result(), /远处的店/)
  assert.deepEqual([st.browser.onPc, ops.length], [undefined, 0])
  await place('pc')
  // 不清空对话：开过的网页再开一次，不用再问
  ai.queue.push(open('/far'), OK)
  await s.say('再看看小店')
  st = await s.idle()
  assert.match(result(), /远处的店/)
  assert.equal(st.browser.onPc, true)
  assert.deepEqual(ops, ['browser'])
  assert.ok(sent > 10)
  assert.match(ai.got.at(-1).messages[0].content, /在用户的电脑上做/)
  // 卡片上有小图，说明画面也传得过来
  assert.ok(st.items.some((i) => i.card?.type === 'browser' && i.card.shot))
  await place('cloud')
  // 你选定了，它说要开在电脑上也不算
  st = await go('/far', { where: 'pc' })
  assert.match(result(), /远处的店/)
  assert.equal(st.browser.onPc, undefined)
  assert.equal(ops.length, 1)
  await place('auto')
  st = await go('/far', { where: 'pc' })
  assert.equal(st.browser.onPc, true)
})

test('电脑关了：说清楚，能换成云端；没有约好的连接不收', { skip }, async () => {
  await place('pc')
  await browser.close()
  stop.abort()
  await s.until((x) => !x.pc.name && x.pc.away)
  await go('/far')
  assert.match(result(), /电脑上的 OpenSync 没开着[\s\S]*云端/)
  await place('auto')
  await go('/far')
  assert.match(result(), /远处的店/)
  const ws = new WebSocket(`${s.url.replace('http', 'ws')}/v1/pc/browser?id=x`, { headers: { authorization: 'Bearer test-token' } })
  const e = await new Promise<Error>((ok) => ws.on('error', ok))
  assert.match(e.message, /404/)
})
