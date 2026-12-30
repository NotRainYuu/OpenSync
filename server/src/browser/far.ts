import type { IncomingMessage } from 'node:http'
import type { Duplex } from 'node:stream'
import { WebSocketServer, type WebSocket } from 'ws'
import { Friendly, hub, uid } from '../hub.ts'
import { away, pc } from '../pc.ts'
import { within } from '../util.ts'
import type { Wire } from './chrome.ts'
import { L } from '../lang.ts'

/**
 * 服务器在云上时，浏览器可以开在两个地方：云上，或者你的电脑上。
 * 开在电脑上时，电脑那边自己开一个看不见的 Chrome，把话原样传过来。能传哪些话、能去哪些网站，电脑那边自己把关。
 */
export type Place = 'cloud' | 'pc'
/** 这一次开在哪里。ask 是它自己觉得哪里合适，你选定了就听你的 */
export function where(ask?: Place, now?: Place): Place {
  // 服务器就在这台电脑上：云端和电脑是同一个地方
  if (!away()) return 'cloud'
  const want = hub.prefs.place
  return want === 'auto' ? (ask ?? now ?? 'cloud') : want
}

const wss = new WebSocketServer({ noServer: true, maxPayload: 64 * 1024 * 1024 })
const waits = new Map<string, (ws: WebSocket) => void>()
export function farUpgrade(req: IncomingMessage, socket: Duplex, head: Buffer, allowed: (r: IncomingMessage) => boolean): boolean {
  const url = new URL(req.url ?? '/', 'http://x')
  if (url.pathname !== '/v1/pc/browser') return false
  const take = waits.get(url.searchParams.get('id') ?? '')
  if (!allowed(req) || !take) {
    socket.end(`HTTP/1.1 ${allowed(req) ? '404 Not Found' : '401 Unauthorized'}\r\nConnection: close\r\n\r\n`)
    return true
  }
  wss.handleUpgrade(req, socket, head, take)
  return true
}

export async function far(): Promise<Wire> {
  const id = uid('b')
  const wire: Wire = { send() {}, kill() {}, onMessage() {}, onGone() {} }
  const got = new Promise<true>((ok) =>
    waits.set(id, (ws) => {
      waits.delete(id)
      wire.send = (s) => ws.readyState === 1 && ws.send(s)
      wire.kill = () => ws.terminate()
      ws.on('message', (d) => wire.onMessage(String(d)))
      ws.on('error', () => {})
      ws.on('close', () => wire.onGone())
      ok(true)
    }),
  )
  try {
    await pc('browser', { id }, { ms: 30_000 }).catch((e) => {
      throw e.code === 'offline' ? new Friendly(L('用户选了在电脑上做，可是电脑上的 OpenSync 没开着，或者电脑睡着了。问用户是打开电脑，还是把输入框旁边的开关换成「云端」。', 'The browser is set to run on the PC, but OpenSync is not running there, or the PC is asleep. Turn on the PC, or switch to “Cloud” next to the message box.'), 'offline') : e
    })
    if (!(await within(8000, got, false))) throw new Friendly(L('电脑上的浏览器没有连过来，再试一次。', 'The browser on the PC did not connect. Try again.'), 'network')
  } finally {
    waits.delete(id)
  }
  return wire
}
