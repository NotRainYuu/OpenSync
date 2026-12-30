import type { WebSocket } from 'ws'
import type { ServerResponse } from 'node:http'
import { rm } from 'node:fs/promises'
import { Friendly, hub } from '../hub.ts'
import type { BrowserState } from '../protocol.ts'
import { clip, sleep, within } from '../util.ts'
import { away, host, pc } from '../pc.ts'
import { Chrome, findChrome, PROFILE, Stuck } from './chrome.ts'
import { where, type Place } from './far.ts'
import { inPage, type Aim, type Gate, type InPage, type Line, type Mid } from './page.ts'
import { L, lang } from '../lang.ts'

/** 放进网页里的脚本自己出错了，再问一遍也一样 */
class Broken extends Error {
  constructor(e: { text: string; exception?: { description?: string } }) {
    super(L('页面脚本出错：', 'The page script failed: ') + (e.exception?.description ?? e.text))
  }
}

const SIZE = { w: 1280, h: 800, dpr: 1 }
/** 一次最多给 AI 看这么多字 */
const VIEW = 8000
const MAX_TABS = 6

interface Tab {
  target: string
  session: string
  url: string
  title: string
  loading: boolean
  /** 换过一次页面就变，用来判断能不能只说变化 */
  doc: string
  /** 正在下载的请求，和最后一次有动静的时间 */
  busy: Map<string, number>
  net: number
  /** 跨站的框架各有自己的会话；值是它外面那一层 */
  kids: Map<string, { parent: string; frame: string }>
  worlds: Map<string, number>
  letters: Map<string, string>
  /** 上次给 AI 看的内容 */
  sent?: { doc: string; lines: string[] }
  notes: string[]
  dialog?: { type: string; message: string }
  /** 停不下来或崩溃了：到这个时间以前不用再问它 */
  stuck: number
  /** 是打不开的错误页 */
  broken: boolean
  /** 最近一次把内容交出去的时间 */
  posted: number
}
/** 点下去、按回车会按到什么，和写好了还没发的那一段在哪里 */
export type Target = Omit<Aim, 'draft'> & { draft?: { ref: string; value: string; label: string } }
interface Frame {
  id: string
  session: string
  /** 装着它的那个元素在哪个会话里、是哪个框架的 */
  outer?: { session: string; frame?: string }
}
/** ref 指的是哪个框架里的第几个 */
type Found = { frame: Frame; id: number }

export interface Step {
  do: 'click' | 'type' | 'select' | 'press' | 'scroll' | 'back' | 'wait' | 'tab' | 'close_tab'
  ref?: string
  text?: string
  enter?: boolean
  /** 点了以后网页弹出「确定吗」时点确定 */
  ok?: boolean
}
export type LiveEvent =
  /** n 是连着点的第几下：双击先来一次不带 n 的，再来一次 n: 2 */
  | { t: 'click'; x: number; y: number; n?: number; b?: 'left' | 'right' }
  | { t: 'down' | 'move' | 'up'; x: number; y: number }
  | { t: 'wheel'; x: number; y: number; dx?: number; dy?: number }
  | { t: 'text'; s: string }
  | { t: 'key'; k: string; mods?: number }
  | { t: 'fill'; s: string; go?: boolean }
  | { t: 'back' | 'forward' | 'reload' }
  | { t: 'goto'; url: string }
  | { t: 'tab' | 'close'; id: string }
  | { t: 'dialog'; ok: boolean }
/** 按了复制或剪切 */
const copies = (e: LiveEvent) => e.t === 'key' && !!((e.mods ?? 0) & 2) && /^[cx]$/i.test(String(e.k))
/** 挨着的滚动加在一起，移动只要最后的位置 */
function merge(list: LiveEvent[], e: LiveEvent) {
  const last = list.at(-1)
  if (last?.t === 'move' && e.t === 'move') list[list.length - 1] = e
  else if (last?.t === 'wheel' && e.t === 'wheel') list[list.length - 1] = { ...e, dx: (last.dx ?? 0) + (e.dx ?? 0), dy: (last.dy ?? 0) + (e.dy ?? 0) }
  else list.push(e)
}
interface Viewer {
  put(type: number, body: Buffer): void
  /** 前面的还没收完，先不要再给 */
  full(): boolean
  end(): void
  /** 有新的一张还没给 */
  behind?: boolean
  w: number
  h: number
  dpr: number
}

const KEYS: Record<string, [code: string, vk: number, text?: string]> = {
  Enter: ['Enter', 13, '\r'],
  Tab: ['Tab', 9],
  Backspace: ['Backspace', 8],
  Delete: ['Delete', 46],
  Escape: ['Escape', 27],
  ArrowUp: ['ArrowUp', 38],
  ArrowDown: ['ArrowDown', 40],
  ArrowLeft: ['ArrowLeft', 37],
  ArrowRight: ['ArrowRight', 39],
  Home: ['Home', 36],
  End: ['End', 35],
  PageUp: ['PageUp', 33],
  PageDown: ['PageDown', 34],
  ' ': ['Space', 32, ' '],
}
/** 地址栏里打的不是网址，就当成要搜的词 */
const address = (s: string) => (/^[a-z][\w+.-]*:/i.test(s.trim()) || /^[^\s/]+\.[^\s]+$|^localhost\b/i.test(s.trim()) ? s.trim() : 'https://www.bing.com/search?q=' + encodeURIComponent(s.trim()))
export const siteOf = (url: string) => {
  try {
    return new URL(url).hostname.replace(/^www\./, '')
  } catch {
    return ''
  }
}
const shortUrl = (u: string) => (u.length > 160 ? u.slice(0, 160) + '…' : u)

class Browser {
  private chrome?: Chrome
  private starting?: Promise<Chrome>
  private tabs = new Map<string, Tab>()
  private tab?: Tab
  private viewers = new Set<Viewer>()
  private casting?: { session: string; w: number; h: number }
  /** 正在做的那一步，你按了停止就不等了 */
  private signal?: AbortSignal
  private size = { ...SIZE }
  private ok = false
  private ticker?: NodeJS.Timeout
  private used = Date.now()
  private touched = 0
  private infoText = ''
  /** 还没给 Chrome 回执的画面 */
  private unread: { session: string; id: number }[] = []
  private newest: Buffer = Buffer.alloc(0)
  /** 谁在操作 */
  control: 'agent' | 'user' = 'agent'
  /** 正在办的那张卡片 */
  itemId?: string
  /** 有事在等你，先别因为没人用就关掉 */
  hold = false
  /** 你把浏览器交还给它了 */
  onGive: () => void = () => {}
  /** 你接管了 */
  onTake: () => void = () => {}
  /** 浏览器自己没了（崩溃、被关掉） */
  onGone: (mine: boolean) => void = () => {}
  /** 是你关的，什么时候 */
  private shut = 0
  /** 正在从一个地方换到另一个地方 */
  private moving = false

  // ---------- 开和关 ----------
  get running() {
    return !!this.chrome && !this.chrome.dead && !this.chrome.closing
  }
  get url() {
    return this.tab?.url ?? ''
  }
  get loading() {
    return !!this.tab?.loading
  }
  /** 你多久没动过了 */
  get still() {
    return Date.now() - this.touched
  }
  get title() {
    return this.tab?.title ?? ''
  }
  state(): BrowserState {
    return { ready: !!findChrome() || (away() && !!host()), ...(this.running && this.chrome!.place === 'pc' ? { onPc: true } : {}), open: this.running && !!this.tab, url: this.url, title: this.title, control: this.control, ...(this.itemId ? { itemId: this.itemId } : {}) }
  }
  private lastState = ''
  changed() {
    const s = this.state()
    const j = JSON.stringify(s)
    if (j !== this.lastState) {
      this.lastState = j
      if (!hub.demo) hub.emit({ type: 'browser', browser: s })
    }
    void this.info()
  }

  /** ask：它觉得开在哪里合适 */
  async start(ask?: Place): Promise<Chrome> {
    this.used = Date.now()
    if (this.running && !this.starting) {
      if (this.chrome!.place === where(ask, this.chrome!.place)) return this.chrome!
      // 你换了地方：原来那个关掉，在新的地方打开。不算是你关的，也不算它自己没了
      this.moving = true
      await this.close().finally(() => (this.moving = false))
    }
    while (this.ending) await this.ending.catch(() => {})
    return (this.starting ??= (async () => {
      const at = where(ask)
      const c = await Chrome.launch(at === 'cloud' && !findChrome() && away() && hub.prefs.place === 'auto' ? 'pc' : at)
      c.onEvent = (m, p, s) => this.event(m, p, s)
      c.onExit = () => {
        if (this.chrome !== c) return
        this.chrome = undefined
        this.tabs.clear()
        this.tab = undefined
        this.casting = undefined
        this.control = 'agent'
        clearInterval(this.ticker)
        this.changed()
        if (!this.moving) this.onGone(Date.now() - this.shut < 8000)
      }
      this.chrome = c
      await c.send('Browser.setDownloadBehavior', { behavior: 'deny', eventsEnabled: true }).catch(() => {})
      await c.send('Target.setDiscoverTargets', { discover: true })
      const { targetInfos } = await c.send('Target.getTargets')
      const first = targetInfos.find((t: any) => t.type === 'page')
      await this.attach(first?.targetId ?? (await c.send('Target.createTarget', { url: 'about:blank' })).targetId)
      this.ticker = setInterval(() => void this.tick(), 700)
      this.ticker.unref()
      return c
    })().finally(() => (this.starting = undefined)))
  }
  async close(mine = false) {
    if (mine) this.shut = Date.now()
    for (const v of this.viewers) v.end()
    this.viewers.clear()
    await (this.ending ??= this.chrome?.close().finally(() => (this.ending = undefined)))
  }
  /** 正在关、正在删登录资料：这时不能又打开 */
  private ending?: Promise<void>
  /** 服务器要停了：没做完的留到下次启动时再说 */
  async quit() {
    this.onGone = () => {}
    await this.close()
  }
  /** 退出所有网站的登录 */
  async forget() {
    await this.close(true)
    if (away() && host()) await pc('browser_forget', {}, { ms: 10_000 }).catch(() => {})
    await (this.ending = rm(PROFILE, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }).finally(() => (this.ending = undefined)))
  }

  private async attach(target: string): Promise<Tab> {
    const c = this.chrome!
    const { sessionId: session } = await c.send('Target.attachToTarget', { targetId: target, flatten: true })
    const tab: Tab = { target, session, url: '', title: '', loading: false, doc: '', busy: new Map(), net: 0, kids: new Map(), worlds: new Map(), letters: new Map(), notes: [], stuck: 0, broken: false, posted: 0 }
    this.tabs.set(session, tab)
    this.tab = tab
    await Promise.all([
      c.send('Page.enable', {}, session),
      c.send('Inspector.enable', {}, session),
      c.send('Page.setLifecycleEventsEnabled', { enabled: true }, session),
      c.send('Network.enable', { maxTotalBufferSize: 0, maxResourceBufferSize: 0 }, session),
      c.send('Emulation.setUserAgentOverride', { userAgent: c.agent, acceptLanguage: 'zh-CN,zh,en' }, session),
      c.send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: false, flatten: true }, session),
      this.resize(tab),
    ])
    await this.cast()
    return tab
  }
  private resize(tab = this.tab) {
    const { w, h, dpr } = this.size
    return tab && this.chrome?.send('Emulation.setDeviceMetricsOverride', { width: w, height: h, deviceScaleFactor: dpr, mobile: false }, tab.session).catch(() => {})
  }

  private event(method: string, p: any, session?: string) {
    const tab = session ? (this.tabs.get(session) ?? [...this.tabs.values()].find((t) => t.kids.has(session))) : undefined
    const main = tab?.session === session
    switch (method) {
      case 'Target.targetCreated':
        // 网页自己开的新标签页，跟过去
        if (p.targetInfo.type === 'page' && p.targetInfo.openerId && this.running) void this.follow(p.targetInfo.targetId)
        break
      case 'Target.targetInfoChanged':
        for (const t of this.tabs.values())
          if (t.target === p.targetInfo.targetId) {
            if (/^https?:/.test(p.targetInfo.url)) t.url = p.targetInfo.url
            if (t === this.tab) this.changed()
          }
        break
      case 'Target.targetDestroyed':
        for (const t of this.tabs.values()) if (t.target === p.targetId) this.dropTab(t)
        break
      case 'Target.attachedToTarget': {
        if (!tab || p.targetInfo.type !== 'iframe') break
        tab.kids.set(p.sessionId, { parent: session!, frame: p.targetInfo.targetId })
        const c = this.chrome!
        for (const [m, a] of [['Page.enable', {}], ['Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: false, flatten: true }]] as const) c.send(m, a, p.sessionId).catch(() => {})
        break
      }
      case 'Target.detachedFromTarget':
        for (const t of this.tabs.values()) t.kids.delete(p.sessionId)
        break
      case 'Page.frameNavigated':
        if (!tab) break
        tab.worlds.delete(p.frame.id)
        if (main && !p.frame.parentId) {
          tab.doc = p.frame.loaderId
          tab.url = /^https?:/.test(p.frame.url) ? p.frame.url : tab.url
          tab.broken = p.frame.url.startsWith('chrome-error:')
          tab.stuck = 0
          tab.busy.clear()
          if (tab === this.tab) this.changed()
        }
        break
      case 'Page.navigatedWithinDocument':
        if (main && tab && /^https?:/.test(p.url)) {
          tab.url = p.url
          if (tab === this.tab) this.changed()
        }
        break
      case 'Page.frameStartedLoading':
        if (main && tab && p.frameId === tab.target) (tab.loading = true), void this.info()
        break
      case 'Page.domContentEventFired':
        if (main && tab) (tab.loading = false), void this.name(tab)
        break
      case 'Page.frameStoppedLoading':
        if (main && tab && p.frameId === tab.target) (tab.loading = false), void this.name(tab)
        break
      case 'Network.responseReceived':
        if (main && tab && p.type === 'Document' && p.frameId === tab.target) tab.broken = p.response.status >= 500
        break
      case 'Network.requestWillBeSent':
        if (tab && p.request.method === 'POST' && ['Document', 'XHR', 'Fetch'].includes(p.type)) tab.posted = Date.now()
        if (main && tab && ['Document', 'XHR', 'Fetch', 'Script'].includes(p.type)) tab.busy.set(p.requestId, Date.now()), (tab.net = Date.now())
        break
      case 'Network.loadingFinished':
      case 'Network.loadingFailed':
        if (tab?.busy.delete(p.requestId)) tab.net = Date.now()
        break
      case 'Page.javascriptDialogOpening':
        if (tab) void this.dialog(tab, p)
        break
      case 'Page.javascriptDialogClosed':
        if (tab) (tab.dialog = undefined), void this.info()
        break
      case 'Browser.downloadWillBegin':
        this.tab?.notes.push(`网页要下载「${p.suggestedFilename}」，浏览器里不能下载文件`)
        break
      case 'Inspector.targetCrashed':
      case 'Target.targetCrashed':
        for (const t of this.tabs.values()) if (t === tab || t.target === p.targetId) (t.stuck = Infinity), (t.loading = false), this.chrome?.drop(t.session)
        break
      case 'Page.screencastFrame':
        this.frame(p, session!)
        break
    }
  }
  private async follow(target: string) {
    if ([...this.tabs.values()].some((t) => t.target === target)) return
    try {
      await this.attach(target)
      await this.trim()
      this.changed()
    } catch {}
  }
  /** 太多了就关掉最早的 */
  private async trim() {
    if (this.tabs.size <= MAX_TABS) return
    const old = [...this.tabs.values()].find((t) => t !== this.tab)
    if (old) await this.chrome?.send('Target.closeTarget', { targetId: old.target })
  }
  private dropTab(t: Tab) {
    this.tabs.delete(t.session)
    if (this.tab !== t) return void this.info()
    this.tab = [...this.tabs.values()].at(-1)
    this.casting = undefined
    if (this.tab) void this.chrome?.send('Target.activateTarget', { targetId: this.tab.target }).catch(() => {})
    void this.cast()
    this.changed()
  }
  private async dialog(tab: Tab, p: { type: string; message: string }) {
    const say = clip(p.message.replace(/\s+/g, ' ').trim(), 200)
    // 你正在操作时，让你自己选
    if (this.control === 'user' && this.viewers.size && /confirm|prompt/.test(p.type)) {
      tab.dialog = { type: p.type, message: say }
      return this.info()
    }
    const yes = p.type === 'alert' || p.type === 'beforeunload' || this.ok
    if (p.type !== 'beforeunload') tab.notes.push(p.type === 'alert' ? `网页弹出提示：「${say}」` : `网页弹出确认框：「${say}」，${yes ? '已点确定' : '已点取消。要点确定，就在那一步加 ok: true 再做一次'}`)
    await this.chrome?.send('Page.handleJavaScriptDialog', { accept: yes }, tab.session).catch(() => {})
  }

  // ---------- 网页里的脚本 ----------
  private async world(tab: Tab, f: Frame): Promise<number> {
    const have = tab.worlds.get(f.id)
    if (have) return have
    const c = this.chrome!
    const { executionContextId } = await c.send('Page.createIsolatedWorld', { frameId: f.id, worldName: 'agent' }, f.session)
    const r = await c.send('Runtime.evaluate', { contextId: executionContextId, expression: `(${inPage})(${lang() === 'en'})` }, f.session)
    if (r.exceptionDetails) throw new Broken(r.exceptionDetails)
    tab.worlds.set(f.id, executionContextId)
    return executionContextId
  }
  private async call<K extends keyof InPage>(tab: Tab, f: Frame, name: K, ...args: Parameters<InPage[K]>): Promise<ReturnType<InPage[K]>> {
    if (tab.stuck > Date.now()) throw new Stuck()
    for (let i = 0; ; i++) {
      try {
        const r = await this.chrome!.send('Runtime.callFunctionOn', { executionContextId: await this.world(tab, f), functionDeclaration: 'function(m, a) { return globalThis.__a[m](...a) }', arguments: [{ value: name }, { value: args }], returnByValue: true }, f.session)
        if (r.exceptionDetails) throw new Broken(r.exceptionDetails)
        return r.result.value
      } catch (e) {
        if (e instanceof Stuck) {
          this.jam(tab, f.session)
          throw e
        }
        // 刚好在换页面，旧的环境没了
        tab.worlds.delete(f.id)
        if (i >= 2 || e instanceof Broken) throw e
        await sleep(80)
      }
    }
  }
  /** 问了没有回话：接下来一会儿都不用再问，免得每一样都要等满 */
  private jam(tab: Tab, session: string) {
    if (session === tab.session) tab.stuck = Math.max(tab.stuck, Date.now() + 20_000)
  }
  private async name(tab: Tab) {
    const t = await this.call(tab, this.main(tab), 'title').catch(() => tab.title)
    if (t !== tab.title) tab.title = t
    if (tab === this.tab) this.changed()
  }
  private main = (tab: Tab): Frame => ({ id: tab.target, session: tab.session })
  /** 网页里的全部框架，从外到里 */
  private async frames(tab: Tab): Promise<Frame[]> {
    const c = this.chrome!
    const out: Frame[] = [this.main(tab)]
    if (tab.stuck > Date.now()) return out
    const add = async (session: string, root?: Frame) => {
      const tree = await c.send('Page.getFrameTree', {}, session).catch((e) => void (e instanceof Stuck && this.jam(tab, session)))
      const walk = (n: any, parent?: string) => {
        if (parent) out.push({ id: n.frame.id, session, outer: { session, frame: parent } })
        else if (root) out.push(root)
        for (const k of n.childFrames ?? []) walk(k, n.frame.id)
      }
      if (tree) walk(tree.frameTree)
    }
    await add(tab.session)
    for (const [session, k] of tab.kids) await add(session, { id: k.frame, session, outer: { session: k.parent } })
    // 跨站的框架在外层也会列一次，只留有自己会话的那个
    const own = new Set([...tab.kids.values()].map((k) => k.frame))
    return out.filter((f, i) => i === 0 || !own.has(f.id) || tab.kids.has(f.session)).slice(0, 16)
  }
  private letter(tab: Tab, id: string): string {
    if (id === tab.target) return ''
    let l = tab.letters.get(id)
    if (!l) {
      const i = tab.letters.size
      tab.letters.set(id, (l = (i >= 26 ? String.fromCharCode(96 + Math.floor(i / 26)) : '') + String.fromCharCode(97 + (i % 26))))
    }
    return l
  }
  /** 在外层把装着框架的那个元素认出来。看不见就返回假 */
  private async mark(tab: Tab, f: Frame, all: Frame[]): Promise<boolean> {
    const c = this.chrome!
    try {
      const { backendNodeId } = await c.send('DOM.getFrameOwner', { frameId: f.id }, f.outer!.session)
      const inside = f.outer!.frame ? all.filter((x) => x.id === f.outer!.frame) : all.filter((x) => x.session === f.outer!.session)
      for (const p of inside) {
        const r = await c.send('DOM.resolveNode', { backendNodeId, executionContextId: await this.world(tab, p) }, p.session).catch(() => undefined)
        if (!r) continue
        const v = await c.send('Runtime.callFunctionOn', { objectId: r.object.objectId, functionDeclaration: 'function(id) { return globalThis.__a.frame(this, id) }', arguments: [{ value: f.id }], returnByValue: true }, p.session)
        return v.result.value === true
      }
    } catch {}
    return false
  }
  /** 框架的左上角在整个网页画面里的位置 */
  private async offset(tab: Tab, f: Frame, all: Frame[], scroll = false): Promise<[number, number]> {
    if (!f.outer) return [0, 0]
    const c = this.chrome!
    const { backendNodeId } = await c.send('DOM.getFrameOwner', { frameId: f.id }, f.outer.session)
    const root = all.find((x) => x.session === f.outer!.session)!
    const up = await this.offset(tab, root, all, scroll)
    if (scroll) await c.send('DOM.scrollIntoViewIfNeeded', { backendNodeId }, f.outer.session).catch(() => {})
    const { model } = await c.send('DOM.getBoxModel', { backendNodeId }, f.outer.session)
    return [up[0] + model.content[0], up[1] + model.content[1]]
  }

  // ---------- 给 AI 看 ----------
  private need(): Tab {
    if (!this.running || !this.tab) throw new Friendly(L('浏览器还没打开。先用 browser_open 打开网页。', 'Its browser is not open yet. Open a page with browser_open first.'))
    return this.tab
  }
  /** 等网页停下来：换页、加载、动画都算。全在本机等，不问 AI */
  async settle(max = 9000) {
    const start = Date.now()
    await sleep(120)
    while (Date.now() - start < max && this.running && this.tab) {
      const tab = this.tab
      if (tab.dialog || this.signal?.aborted || tab.stuck > Date.now()) return
      const now = Date.now()
      const busy = [...tab.busy.values()].some((t) => now - t < 4000)
      const quiet = tab.loading ? 0 : await this.call(tab, this.main(tab), 'quiet').catch(() => 0)
      if (tab !== this.tab) continue
      if (!tab.loading && !busy && now - tab.net > 350 && (quiet > 250 || now - start > 1800)) return this.name(tab)
      await sleep(90)
    }
  }
  private async lines(tab: Tab): Promise<{ lines: Line[]; top: number; height: number; full: number }> {
    const all = await this.frames(tab)
    const shown = await Promise.all(all.slice(1).map((f) => this.mark(tab, f, all)))
    const snaps = new Map<string, Line[]>()
    const main = await this.call(tab, all[0]!, 'snap', '')
    await Promise.all(
      all.slice(1).map(async (f, i) => {
        if (shown[i]) snaps.set(f.id, (await this.call(tab, f, 'snap', this.letter(tab, f.id)).catch(() => undefined))?.lines ?? [])
      }),
    )
    const spread = (list: Line[], base?: number, depth = 0): Line[] => list.flatMap((l) => (l.text.startsWith('\0') ? (depth < 5 ? spread(snaps.get(l.text.slice(1)) ?? [], base ?? l.y, depth + 1) : []) : [{ y: base ?? l.y, text: l.text }]))
    return { ...main, lines: spread(main.lines) }
  }
  /** 现在的网页。和上次给 AI 看的比变化不大时，只说变化 */
  async look(whole = false): Promise<string> {
    const tab = this.need()
    let page
    try {
      page = await this.lines(tab)
    } catch (e) {
      if (!this.running) throw new Friendly(L('浏览器关了，重新打开一次。', 'Its browser was closed. Open it again.'))
      throw e
    }
    const head = [`标题：${tab.title || '（无）'}`, `网址：${shortUrl(tab.url)}`]
    if (this.tabs.size > 1) head.push(`标签页：${[...this.tabs.values()].map((t, i) => `${t === tab ? '现在在 ' : ''}${i + 1} ${clip(t.title || siteOf(t.url), 20)}`).join('｜')}`)
    head.push(...tab.notes.splice(0))
    const { lines, top, height } = page
    const text = lines.map((l) => l.text)
    const size = text.reduce((s, t) => s + t.length + 1, 0)
    const old = tab.sent
    tab.sent = { doc: tab.doc, lines: text }
    if (!whole && old?.doc === tab.doc) {
      const had = new Set(old.lines)
      const have = new Set(text)
      const more = text.filter((t) => !had.has(t))
      const less = old.lines.filter((t) => !have.has(t))
      const change = more.reduce((s, t) => s + t.length, 0)
      if (!more.length && !less.length) return [...head, '页面和刚才一样，没有变化。'].join('\n')
      if (change < size * 0.5 && change < VIEW) return [...head, ...(more.length ? ['新出现的：', ...more] : []), ...(less.length ? [`不见了的（${less.length} 行）：` + clip(less.slice(0, 6).map((t) => clip(t, 40)).join(' / '), 260)] : [])].join('\n')
    }
    if (!text.length) return [...head, '（网页上没有文字，可能是图片或画布，要用户自己看：用 browser_ask 请用户接手）'].join('\n')
    if (size <= VIEW) return [...head, '', ...text].join('\n')
    // 太长：只给现在这一屏往下的
    let from = lines.findIndex((l) => l.y >= top - 40)
    if (from < 0) from = 0
    let to = from
    for (let n = 0; to < lines.length && (n += text[to]!.length + 1) < VIEW; ) to++
    if (to === lines.length && top + height >= page.full - 10) for (let n = text.slice(from, to).join('\n').length; from > 0 && (n += text[from - 1]!.length + 1) < VIEW; ) from--
    return [...head, '', ...(from ? [`（上面还有 ${from} 行）`] : []), ...text.slice(from, to), ...(to < lines.length ? [`（下面还有 ${lines.length - to} 行。往下翻用 scroll，找某样东西用 browser_read 的 find）`] : [])].join('\n')
  }
  /** 上次给 AI 看的已经从对话里拿掉了，下次要给完整的 */
  forgetSent() {
    for (const t of this.tabs.values()) t.sent = undefined
  }
  /** 整页的文字，或者只要含有某个词的地方 */
  async read(find = ''): Promise<string> {
    const tab = this.need()
    const { lines } = await this.lines(tab)
    const text = lines.map((l) => l.text)
    if (!find) return `标题：${tab.title}\n\n${clip(text.join('\n'), 20_000)}`
    const words = find.toLowerCase().split(/\s+/).filter(Boolean)
    const hits = text.flatMap((t, i) => (words.some((w) => t.toLowerCase().includes(w)) ? [i] : []))
    if (!hits.length) return `这一页上没有「${find}」。`
    const keep = new Set(hits.slice(0, 25).flatMap((i) => [i - 1, i, i + 1, i + 2]))
    const out: string[] = []
    text.forEach((t, i) => {
      if (keep.has(i)) out.push(t)
      else if (out.at(-1) !== '…') out.push('…')
    })
    return clip(out.join('\n'), VIEW)
  }

  /** 网页上的链接，好让它给你能点开的网址 */
  async links(find = ''): Promise<string> {
    const tab = this.need()
    const words = find.toLowerCase().split(/\s+/).filter(Boolean)
    const all = (await this.call(tab, this.main(tab), 'links')).filter(([name]) => !words.length || words.some((w) => name.toLowerCase().includes(w)))
    return all.length ? all.slice(0, 40).map(([name, url]) => `${name}\n${url}`).join('\n') : `这一页上没有${find ? `写着「${find}」的` : ''}链接。`
  }

  /** 现在是哪个标签页 */
  get at() {
    return this.tab?.target ?? ''
  }
  private pick(target?: string) {
    return (target && [...this.tabs.values()].find((t) => t.target === target)) || this.tab
  }
  /** 某个标签页现在在哪个网址、写着什么标题 */
  spot(target?: string): { url: string; title: string } {
    const t = this.pick(target)
    return { url: t?.url ?? '', title: t?.title ?? '' }
  }
  has(target: string) {
    return [...this.tabs.values()].some((t) => t.target === target)
  }
  /** 登录框没有了，是真的弄好了，还是只走了一半 */
  async mid(login: boolean, target?: string): Promise<Mid> {
    const tab = this.pick(target)
    if (!this.running || !tab || tab.broken) return 'wait'
    if (tab.loading) return 'slow'
    return this.call(tab, this.main(tab), 'mid', login).catch(() => 'slow' as const)
  }
  /** 登录、验证码、人机验证。框架里的也看 */
  async gate(target?: string): Promise<Gate | undefined> {
    const tab = this.pick(target)
    if (!this.running || !tab) return undefined
    const all = await this.frames(tab)
    let best: Gate | undefined
    for (const f of all) {
      if (f.outer && !(await this.mark(tab, f, all))) continue
      const g = await this.call(tab, f, 'gate').catch(() => undefined)
      if (g && (!best || (best.kind === 'login' && g.kind !== 'login') || (best.early && !g.early))) best = g
    }
    if (best) return best
    // 弹出来的拼图、选图片，都是别家的框架
    for (const f of all.slice(1)) {
      const url = await this.frameUrl(f)
      if (/recaptcha\/(api2|enterprise)\/bframe|hcaptcha\.com.*(challenge|frame=challenge)|challenges\.cloudflare\.com|captcha\.(qq|gtimg)|turing\.captcha|geetest/i.test(url) && (await this.big(tab, f, all))) return { kind: 'captcha', hint: '', error: '' }
    }
    return undefined
  }
  private async frameUrl(f: Frame): Promise<string> {
    const t = await this.chrome!.send('Page.getFrameTree', {}, f.session).catch(() => undefined)
    const find = (n: any): string => (n.frame.id === f.id ? n.frame.url : (n.childFrames ?? []).map(find).find(Boolean) ?? '')
    return t ? find(t.frameTree) : ''
  }
  private async big(tab: Tab, f: Frame, all: Frame[]): Promise<boolean> {
    if (!(await this.mark(tab, f, all))) return false
    const c = this.chrome!
    try {
      const { backendNodeId } = await c.send('DOM.getFrameOwner', { frameId: f.id }, f.outer!.session)
      const { model } = await c.send('DOM.getBoxModel', { backendNodeId }, f.outer!.session)
      return model.width > 200 && model.height > 180 && model.content[1] > -50 && model.content[1] < this.size.h
    } catch {
      return false
    }
  }

  // ---------- 动手 ----------
  async open(url: string, fresh = false, ask?: Place) {
    let u: URL
    try {
      u = new URL(/^[a-z][\w+.-]*:/i.test(url) ? url : 'https://' + url)
    } catch {
      throw new Friendly(L('网址不对。', 'This web address is not valid.'))
    }
    if (!/^https?:$/.test(u.protocol)) throw new Friendly(L('只能打开 http 和 https 的网页。', 'Only http and https pages can be opened.'))
    const c = await this.start(ask)
    const dead = this.tab && this.tab.stuck > Date.now() ? this.tab : undefined
    if (!this.tab || dead || (fresh && this.tab.url)) await this.attach((await c.send('Target.createTarget', { url: 'about:blank' })).targetId)
    // 卡住的那个关掉，不然新网页也动不了
    if (dead) await c.send('Target.closeTarget', { targetId: dead.target }).catch(() => {})
    await this.trim()
    const tab = this.tab!
    tab.loading = true
    const r = await within(30_000, c.send('Page.navigate', { url: u.href }, tab.session), { errorText: 'timeout' } as any)
    // 只换了 # 后面的，网页没有重新加载
    if (!r.errorText && !r.loaderId) tab.loading = false
    if (r.errorText && r.errorText !== 'net::ERR_ABORTED') {
      tab.loading = false
      throw new Friendly(/timeout|TIMED_OUT/i.test(r.errorText) ? L('这个网站半天没有反应。', 'This site does not respond.') : L(`打不开 ${u.host}，看看网址对不对，或者换一个。`, `${u.host} does not open. Check the address or try another one.`), 'network')
    }
    tab.url = u.href
    await this.settle(15_000)
    this.changed()
  }

  private find(tab: Tab, ref: string, all: Frame[]): Found {
    const m = /^\[?([a-z]*)(\d+)\]?/.exec(ref.trim().toLowerCase())
    const id = m && (m[1] ? [...tab.letters].find(([, l]) => l === m[1])?.[0] : tab.target)
    const frame = all.find((f) => f.id === id)
    if (!m || !frame) throw new Friendly(L(`网页上没有编号 ${ref}。照最新的页面内容重新选。`, `Number ${ref} is not on the page. Pick again from the latest page content.`))
    return { frame, id: Number(m[2]) }
  }
  async info1(ref: string) {
    const tab = this.need()
    const { frame, id } = this.find(tab, ref, await this.frames(tab))
    return this.call(tab, frame, 'info', id)
  }
  /** 点这个编号（不填就是在光标那里按键），真正会按到什么。看不出来就返回空的 */
  async aim(ref: string | undefined, enter: boolean): Promise<Target | undefined> {
    const tab = this.need()
    const all = await this.frames(tab)
    const at = ref ? this.find(tab, ref, all) : undefined
    for (const f of at ? [at.frame] : all) {
      const a = await this.call(tab, f, 'aim', at?.id ?? 0, enter)
      if (a) return { ...a, draft: a.draft && { ref: this.letter(tab, f.id) + a.draft.id, value: a.draft.value, label: a.draft.label } }
    }
    return undefined
  }
  /** 现在这一页的记号。换过页面、重新加载过就不一样 */
  get place() {
    const t = this.tab
    return t ? `${t.target} ${t.doc} ${t.url}` : ''
  }
  private async point(ref: string): Promise<{ x: number; y: number; name: string }> {
    const tab = this.need()
    const all = await this.frames(tab)
    const { frame, id } = this.find(tab, ref, all)
    if (frame.outer) await this.offset(tab, frame, all, true)
    let s = await this.call(tab, frame, 'spot', id)
    // 可能还在动，或者刚滚过去
    if (s.under || s.error) {
      await sleep(350)
      s = await this.call(tab, frame, 'spot', id)
    }
    if (s.error) throw new Friendly(L(`点不了 ${ref}：${s.error}。照最新的页面内容重新选。`, `${ref} cannot be clicked: ${s.error}. Pick again from the latest page content.`))
    if (s.under) throw new Friendly(L(`「${s.name}」被「${s.under}」挡住了，先处理挡住它的东西。`, `“${s.name}” is covered by “${s.under}”. Deal with what covers it first.`))
    const [dx, dy] = await this.offset(tab, frame, all)
    return { x: s.x + dx, y: s.y + dy, name: s.name }
  }
  /** n 是连着点的第几下，双击是先来一次 1，再来一次 2 */
  private async mouse(x: number, y: number, n = 1, button: 'left' | 'right' = 'left') {
    const s = this.need().session
    const c = this.chrome!
    await c.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y }, s)
    // 点下去网页可能马上弹出对话框，那时松开的回话要等对话框关了才来
    const p = [c.send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button, clickCount: n }, s), c.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button, clickCount: n }, s)]
    await Promise.race([Promise.all(p), sleep(1500)])
  }
  /** 光标在哪个框架的哪一格 */
  private async focused(tab: Tab) {
    for (const f of await this.frames(tab)) {
      const focus = await this.call(tab, f, 'focus').catch(() => undefined)
      if (focus) return { f, focus }
    }
  }
  /** 每个框架里都做一下 */
  private async each<K extends keyof InPage>(name: K, ...args: Parameters<InPage[K]>): Promise<ReturnType<InPage[K]>[]> {
    const tab = this.need()
    return Promise.all((await this.frames(tab)).map((f) => this.call(tab, f, name, ...args).catch(() => undefined as ReturnType<InPage[K]>)))
  }
  private async key(k: string, mods = 0) {
    const s = this.need().session
    const known = KEYS[k]
    const one = k.length === 1
    if (!known && !one) throw new Friendly(L(`没有「${k}」这个键。可以用 ${Object.keys(KEYS).filter((x) => x !== ' ').join('、')}。`, `There is no key “${k}”. You can use ${Object.keys(KEYS).filter((x) => x !== ' ').join(', ')}.`))
    const up = k.toUpperCase()
    const base = { key: k, code: known?.[0] ?? (/[a-z]/i.test(k) ? 'Key' + up : /\d/.test(k) ? 'Digit' + k : ''), windowsVirtualKeyCode: known?.[1] ?? (/[A-Z\d]/.test(up) ? up.charCodeAt(0) : 0), modifiers: mods }
    const text = mods & 6 ? undefined : (known?.[2] ?? (one ? k : undefined))
    const cmd = mods & 2 && { a: 'selectAll', c: 'copy', v: 'paste', x: 'cut', z: 'undo' }[k.toLowerCase()]
    const p = [this.chrome!.send('Input.dispatchKeyEvent', { type: text ? 'keyDown' : 'rawKeyDown', ...base, ...(text ? { text } : {}), ...(cmd ? { commands: [cmd] } : {}) }, s), this.chrome!.send('Input.dispatchKeyEvent', { type: 'keyUp', ...base }, s)]
    await Promise.race([Promise.all(p), sleep(1500)])
  }
  private text(s: string) {
    return this.chrome!.send('Input.insertText', { text: s }, this.need().session)
  }

  /** 做一步。做不了就抛出说得清楚的原因 */
  async step(s: Step, signal?: AbortSignal): Promise<void> {
    this.used = Date.now()
    this.ok = !!s.ok
    this.signal = signal
    try {
      const tab = this.need()
      switch (s.do) {
        case 'click': {
          const p = await this.point(s.ref ?? '')
          await this.mouse(p.x, p.y)
          break
        }
        case 'type': {
          const p = await this.point(s.ref ?? '')
          await this.mouse(p.x, p.y)
          await sleep(60)
          const { frame, id } = this.find(tab, s.ref ?? '', await this.frames(tab))
          const r = await this.call(tab, frame, 'into', id)
          if (r.error) throw new Friendly(r.error)
          if (s.text && (await this.call(tab, frame, 'put', s.text))) break
          if (s.text) await this.text(s.text)
          else await this.key('Delete')
          if (s.enter) await sleep(80), await this.key('Enter')
          break
        }
        case 'select': {
          const { frame, id } = this.find(tab, s.ref ?? '', await this.frames(tab))
          const bad = await this.call(tab, frame, 'pick', id, s.text ?? '')
          if (bad) throw new Friendly(bad)
          break
        }
        case 'press':
          await this.key(s.text ?? 'Enter')
          break
        case 'scroll':
          if (s.ref) await this.point(s.ref)
          else {
            const up = /up|上|top/i.test(s.text ?? '')
            await this.chrome!.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: this.size.w / 2, y: this.size.h / 2, deltaX: 0, deltaY: (up ? -1 : 1) * this.size.h * 0.85 }, tab.session)
            await sleep(250)
          }
          break
        case 'back':
          await this.history(-1)
          break
        case 'wait': {
          const n = Number(s.text)
          if (s.text && !Number.isFinite(n)) {
            for (const end = Date.now() + 15_000; Date.now() < end && !signal?.aborted; await sleep(300)) if ((await this.lines(tab)).lines.some((l) => l.text.includes(s.text!))) return
            throw new Friendly(L(`等了 15 秒，没有出现「${s.text}」。`, `“${s.text}” did not appear within 15 seconds.`))
          }
          for (const end = Date.now() + Math.min(Math.max(n || 2, 0.5), 10) * 1000; Date.now() < end && !signal?.aborted; ) await sleep(100)
          break
        }
        case 'tab':
        case 'close_tab': {
          const t = [...this.tabs.values()][Number(s.text || s.ref) - 1] ?? (s.do === 'close_tab' ? tab : undefined)
          if (!t) throw new Friendly(L('没有这个标签页。', 'There is no such tab.'))
          await (s.do === 'tab' ? this.front(t) : this.chrome!.send('Target.closeTarget', { targetId: t.target }))
          break
        }
      }
      await this.settle()
      if (this.tab && this.tab.stuck > Date.now()) throw new Stuck()
    } finally {
      this.signal = undefined
      this.ok = false
      this.used = Date.now()
    }
  }
  /** 换到这个标签页 */
  async show(target: string) {
    const t = [...this.tabs.values()].find((t) => t.target === target)
    if (t && t !== this.tab) await this.front(t)
  }
  private async front(t: Tab) {
    this.tab = t
    await this.chrome!.send('Target.activateTarget', { targetId: t.target }).catch(() => {})
    await this.resize(t)
    await this.cast()
    this.changed()
  }
  private async history(by: number) {
    const tab = this.need()
    const h = await this.chrome!.send('Page.getNavigationHistory', {}, tab.session)
    const e = h.entries[h.currentIndex + by]
    if (!e || !/^https?:/.test(e.url)) throw new Friendly(by < 0 ? L('前面没有页面了。', 'There is no page to go back to.') : L('后面没有页面了。', 'There is no page to go forward to.'))
    tab.loading = true
    await this.chrome!.send('Page.navigateToHistoryEntry', { entryId: e.id }, tab.session)
    // 从缓存里拿出来的页面没有加载事件
    setTimeout(() => (tab.loading = false), 1500).unref()
  }

  /** 把验证码填进网页。只经过这里，不给 AI，也不存下来 */
  async code(code: string): Promise<'gone' | 'stay' | 'none'> {
    this.used = Date.now()
    const tab = this.need()
    for (const f of await this.frames(tab)) {
      const c = await this.call(tab, f, 'code').catch(() => undefined)
      if (!c) continue
      if (f.session !== tab.session) await this.chrome!.send('Network.enable', { maxTotalBufferSize: 0, maxResourceBufferSize: 0 }, f.session).catch(() => {})
      const start = Date.now()
      if (c.n === 1) {
        await this.call(tab, f, 'codeAt', 0)
        await this.text(code)
      } else
        for (const [i, d] of [...code].slice(0, c.n).entries()) {
          await this.call(tab, f, 'codeAt', i)
          await this.key(d)
        }
      // 有的填满就自动提交
      for (let i = 0; i < 6; i++) {
        await sleep(200)
        if (tab.loading || tab.busy.size) break
      }
      await this.settle(8000)
      // 填满就自动交出去的：再点一次「验证」等于错两次
      for (const end = Date.now() + (tab.posted >= start ? 3000 : 0); ; await sleep(200)) {
        const g = await this.gate()
        if (g?.kind !== 'code') return 'gone'
        const left = await this.call(tab, f, 'code').catch(() => undefined)
        if (left && left.typed < Math.min(code.length, c.n === 1 ? code.length : c.n)) return 'stay'
        if (tab.posted >= start && g.error) return 'stay'
        if (Date.now() >= end) break
      }
      const b = await this.call(tab, f, 'submit').catch(() => undefined)
      if (b) {
        const [dx, dy] = await this.offset(tab, f, await this.frames(tab))
        await this.mouse(b.x + dx, b.y + dy)
      } else await this.key('Enter')
      await this.settle(10_000)
      return (await this.gate())?.kind === 'code' ? 'stay' : 'gone'
    }
    return 'none'
  }

  /** 给卡片用的小图 */
  async shot(): Promise<Buffer | undefined> {
    if (!this.running || !this.tab || this.tab.stuck > Date.now()) return undefined
    const { w, h } = this.size
    const tab = this.tab
    // 点过「显示密码」的，图上也要盖住
    const all = await this.frames(tab).catch(() => [])
    const mask = (on: boolean) => Promise.all(all.map((f) => this.call(tab, f, 'mask', on).catch(() => {})))
    await mask(true)
    const r = await Promise.race([this.chrome!.send('Page.captureScreenshot', { format: 'jpeg', quality: 62, clip: { x: 0, y: 0, width: w, height: h, scale: Math.min(1, 720 / w) } }, this.tab.session).catch(() => undefined), sleep(4000).then(() => undefined)])
    await mask(false)
    return r && Buffer.from(r.data, 'base64')
  }

  // ---------- 你来看、你来点 ----------
  /** 浏览器开着，可以看了 */
  async awake() {
    // 你刚关掉：还在看画面的设备会自己重连，不能又把它打开
    if (!this.running && Date.now() - this.shut < 5000) throw new Friendly(L('浏览器关了。', 'Its browser was closed.'), 'closed', 409)
    if (!this.running) await this.start()
  }
  /** 一直开着的一条 HTTP，只能看，操作另外发 */
  async view(res: ServerResponse, v: { w: number; h: number; dpr: number }) {
    await this.awake()
    // 打开浏览器要几秒，这时你可能已经走了
    if (res.destroyed || res.closed) return
    const put = (type: number, body: Buffer) => {
      const head = Buffer.alloc(5)
      head.writeUInt32BE(body.length)
      head[4] = type
      res.write(Buffer.concat([head, body]))
    }
    const me: Viewer = { ...v, put, full: () => res.writableNeedDrain, end: () => res.end() }
    res.writeHead(200, { 'content-type': 'application/octet-stream', 'cache-control': 'no-store', 'x-accel-buffering': 'no' })
    const ping = setInterval(() => put(0, Buffer.alloc(0)), 10_000)
    res.on('close', () => (clearInterval(ping), this.leave(me)))
    res.on('error', () => {})
    res.on('drain', () => this.flow())
    await this.join(me)
  }
  /** 一条 WebSocket，看和操作都走这里：操作不用等回话，画面看到一张说一声，路上最多两张，不会越积越慢 */
  async watch(ws: WebSocket, v: { w: number; h: number; dpr: number }) {
    let flying = 0
    const put = (type: number, body: Buffer) => {
      if (type === 1) flying++
      ws.send(Buffer.concat([Buffer.from([type]), body]))
    }
    const me: Viewer = { ...v, put, full: () => flying >= 2, end: () => ws.close() }
    const tell = (j: unknown) => ws.readyState === 1 && put(3, Buffer.from(JSON.stringify(j)))
    ws.on('message', (d) => {
      let m: { seen?: number; events?: LiveEvent[] }
      try {
        m = JSON.parse(String(d)) ?? {}
      } catch {
        return
      }
      if (m.seen) {
        flying = Math.max(0, flying - 1)
        this.flow()
      }
      if (!Array.isArray(m.events)) return
      try {
        void this.input(m.events)?.then((copied) => copied && tell({ copied }))
      } catch (e) {
        if (e instanceof Friendly) tell({ error: { code: e.code, message: e.message } })
        else console.error('[浏览器]', e)
      }
    })
    ws.on('close', () => this.leave(me))
    await this.join(me)
  }
  private async join(me: Viewer) {
    this.viewers.add(me)
    this.infoText = ''
    await this.info()
    this.casting = undefined
    await this.cast()
  }
  private leave(me: Viewer) {
    this.viewers.delete(me)
    this.used = Date.now()
    if (this.viewers.size) return this.flow()
    // 没人看就不传画面
    const s = this.casting?.session
    this.casting = undefined
    if (s) this.chrome?.send('Page.stopScreencast', {}, s).catch(() => {})
  }
  private async cast() {
    if (!this.viewers.size || !this.tab || !this.running) return
    const w = Math.min(Math.max(...[...this.viewers].map((v) => v.w * v.dpr)), 2000)
    const h = Math.min(Math.max(...[...this.viewers].map((v) => v.h * v.dpr)), 2000)
    const now = { session: this.tab.session, w: Math.round(w), h: Math.round(h) }
    if (JSON.stringify(now) === JSON.stringify(this.casting)) return
    const old = this.casting?.session
    this.casting = now
    this.unread = []
    for (const v of this.viewers) v.behind = false
    if (old) await this.chrome!.send('Page.stopScreencast', {}, old).catch(() => {})
    await this.chrome!.send('Page.startScreencast', { format: 'jpeg', quality: 68, maxWidth: now.w, maxHeight: now.h, everyNthFrame: 1 }, now.session).catch(() => {})
  }
  private send(type: number, body: Buffer) {
    for (const v of this.viewers) v.put(type, body)
  }
  private frame(p: any, session: string) {
    this.unread.push({ session, id: p.sessionId })
    if (session === this.casting?.session) {
      const size = Buffer.alloc(4)
      size.writeUInt16BE(Math.round(p.metadata.deviceWidth))
      size.writeUInt16BE(Math.round(p.metadata.deviceHeight), 2)
      this.newest = Buffer.concat([size, Buffer.from(p.data, 'base64')])
      for (const v of this.viewers) v.behind = true
    }
    this.flow()
  }
  /** 谁有空就给谁最新的一张，中间的跳过。有人跟上了才要下一张，网速慢时自动少传。
   *  每一张都要给 Chrome 回执：少回两张，它就再也不画了 */
  private flow() {
    for (const v of this.viewers)
      if (v.behind && !v.full()) {
        v.behind = false
        v.put(1, this.newest)
      }
    if (this.viewers.size && [...this.viewers].every((v) => v.behind)) return
    for (const f of this.unread.splice(0)) this.chrome?.send('Page.screencastFrameAck', { sessionId: f.id }, f.session).catch(() => {})
  }
  private async info() {
    if (!this.viewers.size) return
    const tab = this.tab
    const focus = tab && this.control === 'user' && !tab.dialog && !tab.loading ? (await this.focused(tab).catch(() => undefined))?.focus : undefined
    const j = JSON.stringify({ w: this.size.w, h: this.size.h, url: this.url, title: this.title, loading: tab?.loading ?? false, control: this.control, tabs: [...this.tabs.values()].map((t) => ({ id: t.target, title: t.title || siteOf(t.url) || L('新标签页', 'New tab'), on: t === tab })), ...(focus ? { focus } : {}), ...(tab?.dialog ? { dialog: tab.dialog } : {}) })
    if (j === this.infoText) return
    this.infoText = j
    this.send(2, Buffer.from(j))
  }
  /** 你来操作。手机上看时按手机的宽度排版，字才看得清 */
  async take(v?: { w: number; h: number; dpr: number; phone: boolean }) {
    if (!this.running) await this.start()
    if (v?.w && v.h) {
      const k = v.phone ? 1 : Math.max(1, 1100 / v.w)
      const limit = (n: number, a: number, b: number) => Math.round(Math.min(Math.max(n, a), b))
      this.size = { w: limit(v.w * k, 320, 1920), h: limit(v.h * k, 320, 1600), dpr: v.phone ? Math.min(v.dpr, 2) : Math.min(v.dpr / k, 2) }
      await this.resize()
    }
    this.used = Date.now()
    if (this.control !== 'user') {
      this.control = 'user'
      this.onTake()
    }
    this.changed()
  }
  /** 还给它 */
  async give(tell = true) {
    if (this.control !== 'user') return
    this.control = 'agent'
    this.used = Date.now()
    if (this.tab?.dialog) await this.chrome?.send('Page.handleJavaScriptDialog', { accept: false }, this.tab.session).catch(() => {})
    if (JSON.stringify(this.size) !== JSON.stringify(SIZE)) {
      this.size = { ...SIZE }
      await this.resize()
    }
    this.changed()
    if (tell) this.onGive()
  }
  /** 一批一批按顺序做，不等做完就回话，手才跟得上。按了复制的，等拿到选中的字，交给你的剪贴板 */
  private line: Promise<unknown> = Promise.resolve()
  input(events: LiveEvent[]): Promise<string> | undefined {
    if (this.control !== 'user' || !this.running) throw new Friendly(L('先点「接管」再操作。', 'Choose “Take over” first.'), 'control', 409)
    this.used = this.touched = Date.now()
    const copy = events.some(copies)
    const list = !copy && this.next ? this.next : []
    // 实在做不过来的不要了，不然停手以后还会动很久
    if (list.length < 300) for (const e of events.slice(0, 100)) merge(list, e)
    if (list === this.next) return
    this.next = copy ? undefined : list
    const done = this.line
      .then(() => {
        if (this.next === list) this.next = undefined
        return this.play(list)
      })
      .catch((e) => (e instanceof Friendly || console.error('[浏览器]', e), ''))
    this.line = done
    return copy ? within(3000, done, '') : undefined
  }
  /** 排着还没做的那一批，新来的并进去 */
  private next?: LiveEvent[]
  /** 你按着左键 */
  private held = false
  private async play(events: LiveEvent[]) {
    let copied = ''
    for (const e of events) {
      if (this.control !== 'user') break
      if (copies(e)) copied = (await this.each('chosen')).find(Boolean)?.slice(0, 200_000) ?? ''
      // 一件做不了，后面的照做
      await this.one(e).catch((x) => {
        if (x instanceof Stuck || !(x instanceof Friendly)) throw x
      })
    }
    setTimeout(() => void this.info(), 120).unref()
    return copied
  }
  private async one(e: LiveEvent) {
    const c = this.chrome!
    const s = this.need().session
    switch (e.t) {
      case 'click':
        await this.each('ease')
        await this.mouse(e.x, e.y, Math.min(Math.max(e.n ?? 1, 1), 3), e.b === 'right' ? 'right' : 'left')
        break
      case 'down':
      case 'move':
      case 'up':
        if (e.t === 'down') await this.each('ease')
        if (e.t !== 'move') this.held = e.t === 'down'
        await Promise.race([c.send('Input.dispatchMouseEvent', { type: e.t === 'down' ? 'mousePressed' : e.t === 'up' ? 'mouseReleased' : 'mouseMoved', x: e.x, y: e.y, button: this.held || e.t === 'up' ? 'left' : 'none', buttons: this.held ? 1 : 0, clickCount: e.t === 'move' ? 0 : 1 }, s), sleep(1000)])
        break
      case 'wheel':
        await Promise.race([c.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: e.x, y: e.y, deltaX: e.dx ?? 0, deltaY: e.dy ?? 0 }, s), sleep(1000)])
        break
      case 'text':
        await this.text(String(e.s).slice(0, 5000))
        break
      case 'key':
        await this.key(String(e.k), Number(e.mods) || 0)
        break
      case 'fill': {
        const tab = this.need()
        const at = await this.focused(tab)
        if (!at || !(await this.call(tab, at.f, 'put', String(e.s)).catch(() => false))) {
          await this.key('a', 2)
          if (e.s) await this.text(String(e.s).slice(0, 5000))
          else await this.key('Delete')
        }
        // 后面还有空着的就跳过去，都填好了才提交
        if (e.go && !(at && (await this.call(tab, at.f, 'next').catch(() => false)))) await this.key('Enter')
        break
      }
      case 'back':
      case 'forward':
        await this.history(e.t === 'back' ? -1 : 1)
        break
      case 'reload':
        await c.send('Page.reload', {}, s)
        break
      case 'goto':
        // 有事在等你时去别的网站，另开一页，原来那页还要看着
        void this.open(address(String(e.url)), this.hold && siteOf(String(e.url)) !== siteOf(this.url)).catch((x) => (this.tab?.notes.push(String(x.message)), this.info()))
        break
      case 'tab': {
        const t = [...this.tabs.values()].find((t) => t.target === e.id)
        if (t) await this.front(t)
        break
      }
      case 'close':
        if (this.tabs.size > 1) await c.send('Target.closeTarget', { targetId: String(e.id) })
        break
      case 'dialog':
        await c.send('Page.handleJavaScriptDialog', { accept: !!e.ok }, s).catch(() => {})
        break
    }
  }

  // ---------- 没人用就关掉 ----------
  private ticking = false
  private async tick() {
    if (this.ticking || !this.running) return
    this.ticking = true
    try {
      if (this.viewers.size) return this.tab && !this.tab.loading ? await this.name(this.tab) : undefined
      const idle = Date.now() - this.used
      if (idle > (this.hold ? 30 : 10) * 60_000) {
        if (this.control === 'user') await this.give()
        else await this.close()
      }
    } finally {
      this.ticking = false
    }
  }
}

export const browser = new Browser()
// 演示模式里没有真的浏览器，也不能露出你真的在看什么
hub.browser = () => (hub.demo ? { ready: true, open: false, url: '', title: '', control: 'agent' } : browser.state())
