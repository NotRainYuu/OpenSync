import type { IncomingMessage } from 'node:http'
import type { Duplex } from 'node:stream'
import { WebSocketServer, type WebSocket } from 'ws'
import { joinCall } from '../connectors/phone.ts'
import { ai } from '../ai/index.ts'
import { hub } from '../hub.ts'
import { talk } from './talk.ts'
import { L } from '../lang.ts'

const wss = new WebSocketServer({ noServer: true, maxPayload: 2 * 1024 * 1024 })

/** 接进来一条说话的线路 */
export function voiceUpgrade(req: IncomingMessage, socket: Duplex, head: Buffer, allowed: (r: IncomingMessage) => boolean): boolean {
  const url = new URL(req.url ?? '/', 'http://x')
  if (url.pathname !== '/v1/voice') return false
  if (!allowed(req)) {
    socket.end('HTTP/1.1 401 Unauthorized\r\nConnection: close\r\n\r\n')
    return true
  }
  wss.handleUpgrade(req, socket, head, (ws) => {
    ws.on('error', () => {})
    const no = (message: string) => {
      ws.send(JSON.stringify({ t: 'error', message }))
      ws.send(JSON.stringify({ t: 'end', reason: message }))
      ws.close()
    }
    if (hub.demo) return no(L('演示模式里不能通话。接上 DeepSeek 就能用。', 'Calls do not work in demo mode. Connect DeepSeek to use them.'))
    if (!ai.deepseekKey()) return no(L('听和说要用 DeepSeek 的语音。先在设置的 AI 里填好 DeepSeek 密钥。', 'Listening and speaking use DeepSeek’s voice service. Add a DeepSeek API key in Settings, under AI, first.'))
    if (url.searchParams.get('kind') === 'call') {
      if (!joinCall(url.searchParams.get('item') ?? '', ws as WebSocket)) no(L('这通电话已经结束了。', 'This call has already ended.'))
    } else talk(ws)
  })
  return true
}
