/**
 * 给 tests/voice.rs 用：真的服务器，假的 AI、听写和念字。声音是合成的，每个字 100 毫秒。
 *   node ../windows/tests/voice-play.mts 8793      在 server 目录里跑，令牌是 uitest
 */
import { createRequire } from 'node:module'
import { boot, env, fakeAI, listen } from '../../server/test/helpers.ts'

const { WebSocketServer } = createRequire(new URL('../../server/package.json', import.meta.url))('ws')
const ai = await fakeAI()
const { url: tools, server } = await listen((_, res) => res.writeHead(200, { 'content-type': 'application/json' }).end('{"request_id":"x","text":"","duration_ms":1}'))
new WebSocketServer({ server }).on('connection', (ws: any) =>
  ws.on('message', (d: Buffer) => {
    const m = JSON.parse(String(d))
    if (m.event === 'text') ws.send(Buffer.alloc([...m.text].length * 100 * 48, 1), { binary: true })
    else if (m.event === 'finish_text') ws.send(JSON.stringify({ event: 'finish', code: 'success' }))
  }),
)
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k', DEEPSEEK_API_KEY: 'ds-key', DEEPSEEK_TOOLS_URL: tools, AGENT_TOKEN: 'uitest' })
ai.queue.shift = () => (body: any) => {
  const s = JSON.stringify(body.messages.at(-1).content)
  if (s.includes('打给小王')) return { calls: [['phone_call', { name: '小王', app: 'wechat', purpose: '问他七点来不来', language: 'zh-CN' }]] }
  if (s.includes('雨')) return { text: '三点以后有小雨。带把伞就行，路上慢一点，地铁站出来往左走，过一条街就到了。' }
  return { text: '好。' }
}
const s = await boot()
s.server.close()
s.server.listen(Number(process.argv[2]), '127.0.0.1')
s.server.ref()
