import { lookup as dnsLookup } from 'node:dns'
import { createServer, request, type IncomingMessage, type Server } from 'node:http'
import { connect, isIP, type AddressInfo, type LookupFunction, type Socket } from 'node:net'
import { isInner, isReserved } from '../util.ts'
import { L } from '../lang.ts'

/**
 * 浏览器出门的唯一一道门。网页可能会骗它，也可能自己偷偷去连家里的路由器、别的电脑或这台服务器，
 * 所以在真正连接的时候看地址：查到的就是要连的，换 DNS 也绕不过去。
 */
let server: Server | undefined
/** 测试里要开本机的网页 */
export const allowed = new Set<string>()

const lookup: LookupFunction = (name, opts, cb) => {
  dnsLookup(name, { ...opts, all: true }, (e, list) => {
    if (e) return cb(e, '', 0)
    if (!list.length || list.some((a) => isReserved(a.address))) return cb(Object.assign(new Error('inner'), { code: 'EINNER' }), '', 0)
    if (opts.all) (cb as unknown as (e: null, l: typeof list) => void)(null, list)
    else cb(null, list[0]!.address, list[0]!.family)
  })
}
const strip = (h: string) => h.replace(/^\[|\]$/g, '')
/** 家里和公司内部才有的名字。交给代理去查的话，它会照样连进去 */
const HOME = /^[^.]+\.?$|\.(localhost|local|lan|internal|intranet|home|corp|home\.arpa)\.?$/i
const bad = (host: string, port: number) => !allowed.has(`${host}:${port}`) && (isIP(host) ? isInner(host) : HOME.test(host))
/** 走自己的代理时，名字是代理去查的，所以先在这里查一遍。查不到的由代理决定 */
const inner = (host: string) => new Promise<boolean>((ok) => (isIP(host) ? ok(isInner(host)) : dnsLookup(host, { all: true }, (e, list) => ok(!e && list.some((a) => isReserved(a.address))))))

/** 自己的代理，例如 http://127.0.0.1:7890。网站要翻过去才打得开时填 */
let told = false
function up(): URL | undefined {
  const s = process.env.BROWSER_PROXY?.trim()
  if (!s) return undefined
  try {
    const u = new URL(/^[a-z]+:\/\//i.test(s) ? s : 'http://' + s)
    if (u.protocol === 'http:' && u.hostname) return u
  } catch {}
  if (!told) console.error(`[浏览器] BROWSER_PROXY 写得不对：${s}。要写成 http://127.0.0.1:7890 这样，只支持 http 代理。现在没有用代理。`)
  told = true
  return undefined
}

export async function guard(): Promise<number> {
  if (server) return (server.address() as AddressInfo).port
  const s = createServer(async (req, res) => {
    const no = (code: number, text: string) => res.headersSent ? res.destroy() : res.writeHead(code, { 'content-type': 'text/plain; charset=utf-8' }).end(text)
    let url: URL
    try {
      url = new URL(req.url ?? '')
    } catch {
      return no(400, L('地址不对', 'The address is not valid'))
    }
    const host = strip(url.hostname)
    const port = Number(url.port || 80)
    if (url.protocol !== 'http:' || bad(host, port)) return no(403, L('不能打开内部网络的地址', 'Addresses inside the local network cannot be opened'))
    const p = up()
    if (p && !allowed.has(`${host}:${port}`) && (await inner(host))) return no(403, L('不能打开内部网络的地址', 'Addresses inside the local network cannot be opened'))
    const { 'proxy-connection': _, ...headers } = req.headers
    const r = request(
      p ? { host: strip(p.hostname), port: p.port || 80, path: url.href, method: req.method, headers } : { host, port, path: url.pathname + url.search, method: req.method, headers, ...(allowed.has(`${host}:${port}`) ? {} : { lookup }) },
      (a: IncomingMessage) => {
        a.on('error', () => res.destroy())
        // 坏网页会回不合规矩的状态和头，不能让它把服务器弄停
        try {
          const code = a.statusCode ?? 0
          if (code < 200 || code > 599) throw new Error()
          res.writeHead(code, a.headers)
          a.pipe(res)
        } catch {
          a.destroy()
          no(502, L('这个网站的回答不对', 'This site sent a broken answer'))
        }
      },
    )
    r.on('error', (e: NodeJS.ErrnoException) => no(e.code === 'EINNER' ? 403 : 502, e.code === 'EINNER' ? L('不能打开内部网络的地址', 'Addresses inside the local network cannot be opened') : L('连不上这个网站', 'This site cannot be reached')))
    res.on('close', () => r.destroy())
    req.pipe(r)
  })
  s.on('connect', async (req: IncomingMessage, client: Socket, head: Buffer) => {
    client.on('error', () => {})
    const m = /^(.+):(\d+)$/.exec(req.url ?? '')
    const host = strip(m?.[1] ?? '')
    const port = Number(m?.[2])
    if (!m || bad(host, port)) return client.end('HTTP/1.1 403 Forbidden\r\n\r\n')
    const p = up()
    if (p && !allowed.has(`${host}:${port}`) && (await inner(host))) return client.end('HTTP/1.1 403 Forbidden\r\n\r\n')
    const far = p ? connect(Number(p.port || 80), strip(p.hostname)) : connect({ host, port, ...(allowed.has(`${host}:${port}`) ? {} : { lookup }) })
    let open = false
    far.on('connect', () => {
      open = true
      if (p) far.write(`CONNECT ${req.url} HTTP/1.1\r\nHost: ${req.url}\r\n${p.username ? `Proxy-Authorization: Basic ${Buffer.from(`${decodeURIComponent(p.username)}:${decodeURIComponent(p.password)}`).toString('base64')}\r\n` : ''}\r\n`)
      else client.write('HTTP/1.1 200 OK\r\n\r\n')
      if (head.length) far.write(head)
      far.pipe(client)
      client.pipe(far)
    })
    far.on('error', () => (open ? client.destroy() : client.end('HTTP/1.1 502 Bad Gateway\r\n\r\n')))
    client.on('close', () => far.destroy())
    far.on('close', () => client.destroy())
  })
  await new Promise<void>((ok) => s.listen(0, '127.0.0.1', ok))
  s.unref()
  server = s
  return (s.address() as AddressInfo).port
}
