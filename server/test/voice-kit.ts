import assert from 'node:assert/strict'
import { before, beforeEach } from 'node:test'
import { WebSocket, WebSocketServer } from 'ws'
import { boot, env, fakeAI, listen } from './helpers.ts'

/** 语音测试共用的：真的服务器，假的 AI、假的听写、假的念字。声音是合成的：每个字 100 毫秒 */
export const ai = await fakeAI()
/** 听写按顺序给出的字 */
export const words: (string | number)[] = []
export const heard: number[] = []
/** 送去念的字，一条线路一项 */
export const spoken: string[] = []
/** bad：接上就断。mute：收了字不出声 */
export const tts = { bad: 0, mute: 0 }
/** 送给 ElevenLabs 的 */
export const asked: any[] = []
export const eleven = { bad: 0 }
const { url: tools, server } = await listen(async (req, res) => {
  const parts: Buffer[] = []
  for await (const c of req as AsyncIterable<Buffer>) parts.push(c)
  if (req.url === '/tts') return void res.writeHead(200).end(Buffer.alloc(48_000 * 2, 1))
  if (req.url!.startsWith('/v2/voices') || req.url!.startsWith('/v1/text-to-speech/')) {
    if (req.headers['xi-api-key'] !== 'el-key') return void res.writeHead(401).end('{}')
    if (req.url!.startsWith('/v1/')) return void (asked.push(JSON.parse(Buffer.concat(parts).toString())), res.writeHead(200).end(Buffer.alloc(48_000, 1)))
    return void res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ voices: [{ voice_id: 'myownvoice1', name: '我的声音', category: 'cloned' }, { voice_id: 'bad/../id', name: 'x' }], has_more: false }))
  }
  assert.equal(req.url, '/asr')
  assert.equal(req.headers.authorization, 'Bearer ds-key')
  heard.push(Buffer.concat(parts).length)
  const w = words.shift() ?? ''
  if (typeof w === 'number') return void res.writeHead(w).end('{}')
  res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ request_id: 'x', text: w, duration_ms: 1 }))
})
new WebSocketServer({ server }).on('connection', (ws, req) => {
  if (req.url!.startsWith('/v1/text-to-speech/')) {
    asked.push(req.url)
    if (eleven.bad && eleven.bad--) return ws.close()
    const n = spoken.push('') - 1
    return void ws.on('message', (d) => {
      const m = JSON.parse(String(d))
      asked.push(m)
      if (m.text === '') return ws.send('{"audio":null,"isFinal":true}')
      if (m.voice_settings) return
      spoken[n] += m.text
      ws.send(JSON.stringify({ audio: Buffer.alloc(m.text.length * 100 * 48, 1).toString('base64') }))
    })
  }
  assert.match(req.url!, /^\/tts\?voice_id=(stella|tide)&format=pcm/)
  if (tts.bad && tts.bad--) return ws.close()
  if (tts.mute && tts.mute--) return
  const i = { at: -1 }
  ws.on('message', (d) => {
    const m = JSON.parse(String(d))
    if (m.event === 'text') {
      if (i.at < 0) i.at = spoken.push('') - 1
      spoken[i.at] += m.text
      ws.send(Buffer.alloc([...m.text].length * 100 * 48, 1), { binary: true })
    } else if (m.event === 'finish_text') ws.send(JSON.stringify({ event: 'finish', code: 'success' }))
  })
})
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k', DEEPSEEK_API_KEY: 'ds-key', DEEPSEEK_TOOLS_URL: tools, ELEVENLABS_URL: tools })
export let s: Awaited<ReturnType<typeof boot>>
before(async () => {
  s = await boot()
})
beforeEach(async () => {
  await s.api('POST', '/v1/reset')
  assert.equal(ai.queue.length, 0, '上一个测试还有没用掉的回答')
  words.length = heard.length = spoken.length = asked.length = ai.got.length = 0
})
export const nap = (ms: number) => new Promise((r) => setTimeout(r, ms))
export async function until<T>(f: () => T | undefined | false, what = f.toString(), ms = 6000): Promise<T> {
  for (const end = Date.now() + ms; ; await nap(10)) {
    const v = f()
    if (v) return v
    if (Date.now() > end) throw new Error('等不到：' + what)
  }
}
/** 20 毫秒的声音。响的是正弦波 */
const pcm = (ms: number, loud: boolean) => {
  const b = Buffer.alloc(ms * 32)
  for (let i = 0; i < b.length / 2; i++) b.writeInt16LE(Math.round((loud ? 6000 : 12) * Math.sin(i / 6)), i * 2)
  return b
}
/** 客户端：像真的一样，每 20 毫秒的声音发一段。按钟点算，电脑忙的时候定时器会慢，声音不会 */
export async function phone(path = 'kind=talk', token = 'test-token') {
  const ws = new WebSocket(`${s.url.replace('http', 'ws')}/v1/voice?${path}`, { headers: { authorization: 'Bearer ' + token } })
  const got: any[] = []
  let audio = 0
  let loud = 0
  let on = true
  ws.on('message', (d, bin) => (bin ? ((d as Buffer)[0] === 0 ? (audio += (d as Buffer).length - 1) : 0) : got.push(JSON.parse(String(d)))))
  await new Promise<void>((ok, no) => (ws.once('open', ok), ws.once('error', no)))
  const quiet = Buffer.concat([Buffer.from([0]), pcm(20, false)])
  const voice = Buffer.concat([Buffer.from([0]), pcm(20, true)])
  let next = Date.now()
  const beat = setInterval(() => {
    for (; next <= Date.now(); next += 20) {
      if (ws.readyState !== 1 || !on) continue
      ws.send(loud > 0 ? voice : quiet)
      if (loud > 0) loud -= 20
    }
  }, 10)
  ws.on('close', () => clearInterval(beat))
  return {
    ws,
    got,
    get audio() {
      return audio / 48
    },
    /** 说一句：响 ms 毫秒 */
    talk(ms: number, ...w: (string | number)[]) {
      words.push(...w)
      loud = ms
    },
    send: (m: object) => ws.send(JSON.stringify(m)),
    last: (t: string) => got.findLast((m) => m.t === t),
    seen: (t: string, f: (m: any) => boolean = () => true) => until(() => got.find((m) => m.t === t && f(m)), `${t} ${f}\n${JSON.stringify(got.slice(-8))}`),
    async bye() {
      ws.send('{"t":"bye"}')
      await until(() => ws.readyState === 3)
      clearInterval(beat)
    },
  }
}
export const idle = (p: { last(t: string): any }) => until(() => p.last('state')?.state === 'listening', '安静下来')
export const system = () => ai.got.at(-1).messages.filter((m: any) => m.role === 'user').map((m: any) => (typeof m.content === 'string' ? m.content : m.content.find((c: any) => c.type === 'text').text)) as string[]
