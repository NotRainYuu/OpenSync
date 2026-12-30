import assert from 'node:assert/strict'
import { spawn, type ChildProcess } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { after, test } from 'node:test'
import type { State } from '../src/protocol.ts'
import { fakeAI, listen, read, reply, temp } from './helpers.ts'

const ai = await fakeAI()
const calls: string[] = []
let slow = false
const home = await listen(async (req, res) => {
  if (req.url === '/api/states') return reply(res, [{ entity_id: 'light.a', state: 'on', attributes: { friendly_name: '灯' } }])
  if (req.url!.startsWith('/api/states/')) return reply(res, { entity_id: 'light.a', state: 'off', attributes: { friendly_name: '灯' } })
  if (req.method === 'POST') {
    calls.push(req.url!)
    await read(req)
    if (slow) return
  }
  reply(res, req.url === '/api/' ? { message: 'ok' } : [])
})
const data = temp('restart')
const port = 20000 + Math.floor(Math.random() * 20000)
const url = `http://127.0.0.1:${port}`
let p: ChildProcess
async function start() {
  p = spawn(process.execPath, [join(import.meta.dirname, '../src/main.ts')], { env: { ...process.env, AGENT_DATA: data, PORT: String(port), HOST: '127.0.0.1', AGENT_DEMO: '', AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k', PUBLIC_URL: '' }, stdio: 'ignore' })
  for (let i = 0; i < 200; i++) {
    if (await fetch(url + '/v1/health').then((r) => r.ok, () => false)) return
    await new Promise((r) => setTimeout(r, 50))
  }
  throw new Error('没有启动')
}
const kill = () => new Promise<void>((ok) => (p.once('exit', () => ok()), p.kill('SIGKILL')))
after(() => p.kill('SIGKILL'))
const local = () => JSON.parse(readFileSync(join(data, 'local.json'), 'utf8')) as { url: string; token: string }
const api = async (method: string, path: string, body?: unknown) => {
  const r = await fetch(url + path, { method, headers: { authorization: `Bearer ${local().token}` }, ...(body ? { body: JSON.stringify(body) } : {}) })
  assert.ok(r.ok, `${path} ${r.status} ${r.ok ? '' : await r.text()}`)
  return r.json() as any
}
async function until<T>(f: (s: State) => T | undefined | false): Promise<T> {
  for (let i = 0; i < 300; i++) {
    const v = f(await api('GET', '/v1/state'))
    if (v) return v
    await new Promise((r) => setTimeout(r, 20))
  }
  throw new Error('等不到 ' + f + JSON.stringify((await api('GET', '/v1/state')).items.slice(-4)))
}
const OFF = { calls: [['home_control', { id: 'light.a', action: 'off', name: '灯' }]] as [string, object][] }

test('卡片等着的时候服务器被杀掉：重启后卡片还在，点了接着办', async () => {
  await start()
  assert.equal(local().url, url)
  await api('POST', '/v1/connectors/homeassistant/connect', { fields: { url: home.url, token: 't' } })
  ai.queue.push(OFF)
  await api('POST', '/v1/messages', { text: '关灯' })
  const card = await until((s) => s.items.find((i) => i.card?.type === 'approval'))
  await kill()
  await start()
  const s = await until((x) => x.run.state === 'waiting' && x)
  assert.equal(s.run.waitingItemId, card.id)
  assert.equal(s.connectors.find((c) => c.id === 'homeassistant')!.status, 'on')
  ai.queue.push({ text: '关了' })
  await api('POST', `/v1/items/${card.id}/action`, { type: 'approve' })
  await until((x) => x.items.at(-1)!.text === '关了' && x.run.state === 'idle')
  assert.equal(calls.length, 1)
})

test('做到一半被杀掉：不会自己重做，告诉 AI 先查清楚', async () => {
  slow = true
  ai.queue.push(OFF)
  await api('POST', '/v1/messages', { text: '再关一次' })
  const card = await until((s) => s.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting'))
  await api('POST', `/v1/items/${card.id}/action`, { type: 'approve' })
  while (calls.length < 2) await new Promise((r) => setTimeout(r, 20))
  await kill()
  slow = false
  ai.queue.push({ text: '我先看看' })
  await start()
  await until((x) => x.items.at(-1)!.text === '我先看看')
  assert.equal(calls.length, 2)
  assert.match(ai.got.at(-1).messages.at(-1).content, /不知道做没做成/)
  const c = (await api('GET', '/v1/state')).items.find((i: any) => i.id === card.id).card
  assert.equal(c.status, 'failed')
})

test('正在说话时被杀掉：重启后把没说完的补上', async () => {
  ai.queue.push({ text: '一二三四五六七八九十'.repeat(10), slow: 30 })
  await api('POST', '/v1/messages', { text: '讲个长的' })
  await until((x) => x.items.at(-1)!.kind === 'agent' && (x.items.at(-1)!.text?.length ?? 0) > 4)
  await kill()
  ai.queue.push({ text: '重新讲' })
  await start()
  const s = await until((x) => x.items.at(-1)!.text === '重新讲' && x)
  assert.equal(s.items.some((i) => i.streaming), false)
})
