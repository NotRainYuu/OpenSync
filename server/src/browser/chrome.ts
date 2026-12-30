import { spawn } from 'node:child_process'
import { existsSync, mkdirSync } from 'node:fs'
import { delimiter, join } from 'node:path'
import type { Readable, Writable } from 'node:stream'
import { DATA } from '../config.ts'
import { Friendly } from '../hub.ts'
import { within } from '../util.ts'
import { far, type Place } from './far.ts'
import { guard } from './guard.ts'
import { L } from '../lang.ts'

/** 它自己的浏览器资料，和你平时用的 Chrome 完全分开。登录过的网站存在这里 */
export const PROFILE = join(DATA, 'browser')

export function findChrome(): string | undefined {
  const own = process.env.BROWSER_PATH
  if (own) return existsSync(own) ? own : undefined
  const env = process.env
  const list =
    process.platform === 'win32'
      ? ['Google/Chrome/Application/chrome.exe', 'Microsoft/Edge/Application/msedge.exe', 'Chromium/Application/chrome.exe'].flatMap((p) => [env.ProgramFiles, env['ProgramFiles(x86)'], env.LOCALAPPDATA].flatMap((d) => (d ? [join(d, p)] : [])))
      : process.platform === 'darwin'
        ? ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge', '/Applications/Chromium.app/Contents/MacOS/Chromium']
        : ['google-chrome-stable', 'google-chrome', 'chromium', 'chromium-browser', 'microsoft-edge-stable'].flatMap((n) => (env.PATH ?? '').split(delimiter).map((d) => join(d, n)))
  return list.find((p) => existsSync(p))
}

export class Stuck extends Friendly {
  constructor() {
    super(L('这个网页卡住了，没有反应。用 browser_open 重新打开一次。', 'This page is stuck and does not respond. Open it again with browser_open.'), 'stuck')
  }
}
/** 要网页自己回话的，等多久 */
const LIMIT: [RegExp, number][] = [
  [/^(Runtime|DOM)\./, 6000],
  [/^Page\.(createIsolatedWorld|getFrameTree|getNavigationHistory)/, 6000],
  [/^(Emulation|Target|Storage)\./, 8000],
]
type Message = { id?: number; method?: string; params?: any; result?: any; error?: { message: string }; sessionId?: string }

/** 和 Chrome 说话的那条线。Chrome 可以在这台服务器上，也可以在你的电脑上 */
export interface Wire {
  send(json: string): void
  onMessage: (json: string) => void
  onGone: () => void
  kill(): void
}
/** 在这台服务器上打开。走管道，不开端口：这台机器上别的程序连不进来，服务器一停，Chrome 也跟着退出 */
export function here(exe: string, profile: string, proxy: number): Wire {
  const p = spawn(
    exe,
    [
      '--headless=new',
      '--remote-debugging-pipe',
      `--user-data-dir=${profile}`,
      // 所有连接都经过自己的关口，网页碰不到家里和服务器内部的地址
      `--proxy-server=http://127.0.0.1:${proxy}`,
      '--proxy-bypass-list=<-loopback>',
      '--disable-quic',
      '--force-webrtc-ip-handling-policy=disable_non_proxied_udp',
      '--no-first-run',
      '--no-default-browser-check',
      '--disable-extensions',
      '--disable-sync',
      '--disable-background-networking',
      '--disable-component-update',
      '--mute-audio',
      '--hide-crash-restore-bubble',
      '--password-store=basic',
      '--use-mock-keychain',
      ...(process.env.BROWSER_NO_SANDBOX === '1' ? ['--no-sandbox'] : []),
      'about:blank',
    ],
    { stdio: ['ignore', 'ignore', 'ignore', 'pipe', 'pipe'], windowsHide: true },
  )
  const pipe = p.stdio[3] as unknown as Writable
  let parts: Buffer[] = []
  const wire: Wire = { send: (s) => pipe.write(s + '\0'), kill: () => p.kill(), onMessage() {}, onGone() {} }
  pipe.on('error', () => {})
  ;(p.stdio[4] as unknown as Readable)
    .on('data', (d: Buffer) => {
      let from = 0
      for (let i; (i = d.indexOf(0, from)) >= 0; from = i + 1) {
        parts.push(d.subarray(from, i))
        const raw = parts.length === 1 ? parts[0]! : Buffer.concat(parts)
        parts = []
        wire.onMessage(raw.toString('utf8'))
      }
      if (from < d.length) parts.push(d.subarray(from))
    })
    .on('error', () => {})
  p.on('exit', () => wire.onGone()).on('error', () => wire.onGone())
  return wire
}

/** 直接用 Chrome 的调试协议，不装别的东西 */
export class Chrome {
  private wire: Wire
  private id = 0
  private waits = new Map<number, { ok: (v: any) => void; no: (e: Error) => void; session?: string; timer?: NodeJS.Timeout }>()
  onEvent: (method: string, params: any, session?: string) => void = () => {}
  onExit: () => void = () => {}
  private exited: (() => void)[] = []
  dead = false
  closing = false
  agent = ''
  /** 开在哪里 */
  readonly place: Place

  private constructor(wire: Wire, place: Place) {
    this.wire = wire
    this.place = place
    wire.onMessage = (s) => this.take(s)
    wire.onGone = () => {
      if (this.dead) return
      this.dead = true
      this.fail(() => true, L('浏览器关了', 'Its browser was closed'))
      this.onExit()
      for (const f of this.exited) f()
    }
  }

  static async launch(place: Place): Promise<Chrome> {
    let wire: Wire
    if (place === 'pc') wire = await far()
    else {
      const exe = findChrome()
      if (!exe) throw new Friendly(L('服务器上没有 Chrome 或 Edge。装一个 Chrome，就能用浏览器了。', 'The server has no Chrome or Edge. Install Chrome to use the browser.'), 'no_browser')
      mkdirSync(PROFILE, { recursive: true })
      wire = here(exe, PROFILE, await guard())
    }
    const c = new Chrome(wire, place)
    const v = await within(20_000, c.send('Browser.getVersion').catch(() => undefined), undefined)
    if (!v) {
      c.kill()
      throw new Friendly(place === 'cloud' && process.getuid?.() === 0 ? L('浏览器没有启动成功。服务器用 root 运行时 Chrome 不肯开，换个普通用户，或在 .env 里写 BROWSER_NO_SANDBOX=1。', 'The browser did not start. Chrome refuses to run as root. Run the server as a normal user, or set BROWSER_NO_SANDBOX=1 in .env.') : L('浏览器没有启动成功，再试一次。', 'The browser did not start. Try again.'), 'network')
    }
    // 按平常的桌面版网页来，不然有的网站只给一个「浏览器不支持」
    c.agent = String(v.userAgent).replace('HeadlessChrome', 'Chrome')
    return c
  }

  private take(raw: string) {
    let m: Message
    try {
      m = JSON.parse(raw) as Message
    } catch {
      return
    }
    if (m.id) {
      const w = this.waits.get(m.id)
      this.waits.delete(m.id)
      clearTimeout(w?.timer)
      if (m.error) w?.no(new Error(m.error.message))
      else w?.ok(m.result)
    } else if (m.method) this.onEvent(m.method, m.params, m.sessionId)
  }

  send<T = any>(method: string, params: object = {}, sessionId?: string): Promise<T> {
    if (this.dead) return Promise.reject(new Error(L('浏览器关了', 'Its browser was closed')))
    return new Promise((ok, no) => {
      const id = ++this.id
      const w = { ok, no, session: sessionId, timer: undefined as NodeJS.Timeout | undefined }
      this.waits.set(id, w)
      // 网页里的脚本停不下来时，它一个字都不会回，不能一直等
      const limit = LIMIT.find(([re]) => re.test(method))?.[1]
      if (limit) w.timer = setTimeout(() => (this.waits.delete(id), no(new Stuck())), limit).unref()
      this.wire.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }))
    })
  }

  private fail(which: (session?: string) => boolean, why: string) {
    for (const [id, w] of this.waits) if (which(w.session)) this.waits.delete(id), clearTimeout(w.timer), w.no(why ? new Error(why) : new Stuck())
  }
  /** 这个网页崩溃了，问它的都不会有回话 */
  drop(session: string) {
    this.fail((s) => s === session, '')
  }

  /** 正常退出，登录状态才会写进磁盘 */
  async close() {
    if (this.dead) return
    this.closing = true
    const done = new Promise<void>((ok) => this.exited.push(ok))
    this.send('Browser.close').catch(() => {})
    await within(5000, done, undefined)
    this.kill()
    // 真的退出了才能再开，不然资料还被占着
    await within(3000, done, undefined)
  }
  kill() {
    if (!this.dead) this.wire.kill()
  }
}
