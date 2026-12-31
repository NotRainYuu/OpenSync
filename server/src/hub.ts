import { randomUUID } from 'node:crypto'
import { CATALOG, entry, type Entry } from './catalog.ts'
import { START_DEMO, VERSION } from './config.ts'
import { L, lang, setLang } from './lang.ts'
import { Docs, getMeta, setMeta, transaction, type Space } from './db.ts'
import type {
  Activity,
  AiState,
  BrowserState,
  Card,
  CardOf,
  Connector,
  Goal,
  Grant,
  Item,
  Made,
  Memory,
  NewEvent,
  Page,
  PcState,
  Persona,
  Prefs,
  Reminder,
  Run,
  ServerEvent,
  State,
} from './protocol.ts'
import type { Msg } from './ai/types.ts'
import { onMemory } from './agent/hooks.ts'
import { soul } from './agent/self.ts'
import type { Approval } from './agent/tool.ts'

export const uid = (p = '') => p + randomUUID().replaceAll('-', '').slice(0, 16)

/** 连接器会变的部分 */
export interface Link {
  id: string
  status: Connector['status']
  granted: string[]
  ask: 'some' | 'always'
  events: boolean
  since?: number
  account?: string
  error?: string
}

/** 你自己加的服务 */
export interface Custom {
  id: string
  name: string
  url: string
  token: boolean
}

export interface StoredReminder extends Reminder {
  /** task 和 watch 要做的事，写给 AI 看 */
  task?: string
  /** 几点几分，例如 08:00。换夏令时那天顺延过的，第二天要回到原来的钟点 */
  clock?: string
  /** 是在读过外部内容的那一轮里定的，到时候也当成外部内容引起的 */
  tainted?: boolean
  /** 定的时候对话里有外部内容 */
  outside?: boolean
  /** 到点的时候正停着，后来你又让它接着：不能说成服务器没开 */
  held?: boolean
  /** 连续几次没看成，和有没有真的看成过 */
  fails?: number
  looked?: boolean
  /** 哪个「看不了」的原因已经告诉过你 */
  told?: string
  /** watch 每隔多少分钟看一次 */
  every?: number
  /** watch 和 event 最晚盯到什么时候 */
  until?: number
  /** 是哪个目标的哪一步在等它 */
  goal?: { id: string; step: string }
}

export interface StoredGoal extends Goal {
  /** 步骤的编号用到几了 */
  n: number
  /** 是在读过外部内容的那一轮里列的，接着做时也当成外部内容引起的 */
  tainted?: boolean
  outside?: boolean
  /** 上次叫它接着做时计划的样子。没变过就是没有进展，不再叫 */
  seen?: string
  /** 用户没说话的这段时间里，自己接着做了几轮 */
  auto?: number
}

/** 还没有了结的工具调用。存进数据库，所以等你点卡片时重启也不会丢 */
export interface Call {
  id: string
  tool: string
  args: Record<string, unknown>
  state: 'running' | 'waiting' | 'done'
  result?: string
  /** 是在 Telegram 里说起的，结果也要发回那里 */
  telegram?: boolean
  /** 等哪张卡片 */
  itemId?: string
  /** connect 等连接；approve 等同意；custom 由工具自己处理 */
  gate?: 'connect' | 'approve' | 'custom'
  /** 用哪个连接器做 */
  via?: string
  /** 做到一半停下来问你的：问的是什么、做到哪里了 */
  ask?: Approval
  keep?: Record<string, unknown>
  /** 围栏本来会拦下，你点了「还是做」 */
  force?: boolean
  /** 你在卡片里改过的正文，又被围栏拦下，重新问的时候留着 */
  body?: string
  /** 在问能不能打开哪个网站 */
  site?: string
  /** 在哪台电脑上做。你点头时连着好几台，也不会做到别的那台上 */
  pc?: string
  /** 可以用哪些连接器做 */
  options?: string[]
  /** 你先说了别的或按了停止。之后点了卡片还会照做，再单独告诉 AI */
  detached?: string
  /** 已经给过 AI 一个答复了 */
  told?: boolean
  /** 这次对话里读过外部内容，「以后都允许」不生效 */
  tainted?: boolean
  /** 结果里有外面来的内容 */
  outside?: boolean
}

export interface StoredMsg {
  id: string
  /** 系统提示和工具换过一次就加一，旧的思考内容不能再传回去 */
  epoch: number
  msg: Msg
  /** 只是让 AI 知道，不用回答 */
  quiet?: boolean
  /** 这一轮是因为什么开始的，显示在回答上面 */
  event?: { label: string; connectorId?: string }
  /** 内容来自外部，例如新邮件 */
  tainted?: boolean
  /** 说这句话时对话里有外部内容。没有 tainted 那么严：以前说过「以后都允许」的照样算数，只是打开网址、往外发东西要再问 */
  outside?: boolean
  /** 说到一半断了，不算答完 */
  broken?: boolean
  at?: number
  /** 从以前的对话里找出来、一起带给 AI 的。不是你说的，所以不和你的话放在一起 */
  recall?: string
  /** 从资料库里翻出来带上的，和是哪几页的哪一版 */
  library?: string
  pages?: string[]
  /** 说这句话时手上有哪些目标 */
  plans?: string
  /** 旧的工具结果，已经缩短过 */
  short?: boolean
  /** 从 Telegram 发来的，回答也发回去 */
  telegram?: boolean
  /** 是你自己定的哪件事，没做成时要说清楚是哪件 */
  about?: string
}

const DEFAULT_PREFS = (): Prefs => ({
  mode: 'auto',
  proactive: 'important',
  morning: '08:10',
  mute: [],
  quiet: true,
  quietFrom: '23:00',
  quietTo: '08:00',
  timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC',
  bark: '',
  voice: 'stella',
  voiceSpeed: 1,
  voicePitch: 0,
  place: 'auto',
})

function open(space: Space) {
  return {
    items: new Docs<Item>(space, 'item'),
    messages: new Docs<StoredMsg>(space, 'message'),
    inbox: new Docs<StoredMsg>(space, 'inbox'),
    calls: new Docs<Call>(space, 'call'),
    links: new Docs<Link>(space, 'link'),
    customs: new Docs<Custom>(space, 'custom'),
    reminders: new Docs<StoredReminder>(space, 'reminder'),
    goals: new Docs<StoredGoal>(space, 'goal'),
    activities: new Docs<Activity>(space, 'activity'),
    memories: new Docs<Memory>(space, 'memory'),
    pages: new Docs<Page>(space, 'page'),
    made: new Docs<StoredMade>(space, 'made'),
    grants: new Docs<Grant & { id: string }>(space, 'grant'),
  }
}

type Listener = (e: ServerEvent) => void

/** 全部状态和改动都经过这里，并推给所有在线的客户端 */
class Hub {
  private listeners = new Set<Listener>()
  private recent: ServerEvent[] = []
  /** 从启动时间开始数，重启后旧客户端的序号一定对不上，会重新取整个状态 */
  seq = Date.now()
  run: Run = { state: 'idle' }
  /** 由 ai/index.ts 提供，避免互相引用 */
  ai: () => AiState = () => {
    throw new Error(L('AI 还没准备好', 'The AI is not ready yet'))
  }

  /** 由 pc.ts 提供 */
  pc: () => PcState = () => ({ away: false })
  /** 由 browser/index.ts 提供 */
  browser: () => BrowserState = () => ({ ready: false, open: false, url: '', title: '', control: 'agent' })

  demo = getMeta('demo', START_DEMO)
  private spaces = { main: open('main'), demo: open('demo') }

  constructor() {
    if (START_DEMO) this.demo = true
    // 以前选过的。没选过就看环境变量，写在 .env 里的这时候才读得到
    setLang(this.prefs.lang ?? (process.env.AGENT_LANG === 'en' ? 'en' : undefined))
  }

  get space(): Space {
    return this.demo ? 'demo' : 'main'
  }
  get db() {
    return this.spaces[this.space]
  }

  // ---------- 推送 ----------
  subscribe(since: number, f: Listener): () => void {
    const first = this.recent[0]?.seq ?? this.seq + 1
    if (since > this.seq || since < first - 1) f({ seq: this.seq, type: 'reset' })
    else for (const e of this.recent) if (e.seq > since) f(e)
    this.listeners.add(f)
    return () => this.listeners.delete(f)
  }
  emit(e: NewEvent) {
    const full = { ...e, seq: ++this.seq } as ServerEvent
    this.recent.push(full)
    if (this.recent.length > 2000) this.recent.splice(0, 500)
    for (const f of this.listeners) f(full)
    if (e.type === 'pc' || (e.type === 'connector' && e.connector.id === 'pc')) this.onPc()
  }
  /** 电脑连上、断开、改了权限 */
  onPc: () => void = () => {}
  get online() {
    return this.listeners.size
  }

  // ---------- 对话 ----------
  add(item: Omit<Item, 'id' | 'at'> & { id?: string }): Item {
    const v: Item = { id: uid('i'), at: Date.now(), ...item }
    this.db.items.put(v)
    // 发出去的是当时的样子。回答是边写边改这一条的，不复制的话，晚一步连上的客户端会把前半句看到两遍
    this.emit({ type: 'item', item: { ...v } })
    return v
  }
  card(card: Card) {
    return this.add({ kind: 'card', card })
  }
  /** 改一条消息；改完整条推送 */
  patch(id: string, f: (i: Item) => void): Item | undefined {
    const v = this.db.items.get(id)
    if (!v) return
    f(v)
    this.db.items.put(v)
    this.emit({ type: 'item', item: v })
    return v
  }
  patchCard<T extends Card['type']>(id: string, type: T, p: Partial<CardOf<T>>): CardOf<T> | undefined {
    const v = this.patch(id, (i) => {
      if (i.card?.type === type) Object.assign(i.card, p)
    })
    return v?.card?.type === type ? (v.card as CardOf<T>) : undefined
  }
  cardOf<T extends Card['type']>(id: string, type: T): CardOf<T> | undefined {
    const c = this.db.items.get(id)?.card
    return c?.type === type ? (c as CardOf<T>) : undefined
  }
  remove(id: string) {
    this.db.items.delete(id)
    this.emit({ type: 'itemRemoved', id })
  }
  /** 等着的时候名字下面写什么：电话打着的时候不是在等你点 */
  waitFor(itemId?: string) {
    const call = itemId && this.cardOf(itemId, 'call')
    const b = itemId && this.cardOf(itemId, 'browser')
    const need = L({ code: '等你填验证码', login: '等你登录', captcha: '等你过人机验证', confirm: '等你确认', other: '等你操作' }, { code: 'Needs your code', login: 'Needs you to sign in', captcha: 'Needs a human check', confirm: 'Needs your OK', other: 'Needs you' })
    const what = b && (b.status === 'user' ? L('你在操作浏览器', 'You are using its browser') : b.block?.auto?.state === 'looking' ? L('在等验证码', 'Waiting for a code') : b.block && need[b.block.kind])
    const calling = call && ['dialing', 'live'].includes(call.status)
    // 电话打着、验证码它自己在找、你已经在弄了，都不用叫你
    const yours = !calling && !(b && (b.status === 'user' || b.block?.auto?.state === 'looking'))
    this.setRun({ state: 'waiting', label: what || (calling ? L('正在打电话', 'On a call') : L('等你点一下', 'Waiting for you')), ...(itemId ? { waitingItemId: itemId } : {}), ...(yours ? { yours } : {}) })
  }
  setRun(run: Run) {
    if (JSON.stringify(run) === JSON.stringify(this.run)) return
    this.run = run
    this.emit({ type: 'run', run })
  }

  // ---------- 连接器 ----------
  link(id: string): Link {
    const e = this.entry(id)
    const on = e?.route === 'handoff'
    return (
      this.db.links.get(id) ?? {
        id,
        status: on ? 'on' : 'off',
        granted: on ? (e?.scopes.map((s) => s.id) ?? []) : [],
        ask: 'some',
        events: !!e?.event,
      }
    )
  }
  entry(id: string): Entry | undefined {
    const e = entry(id)
    if (e) return e
    const c = this.db.customs.get(id)
    return (
      c && {
        id,
        name: c.name,
        category: L('你添加的', 'Added by you'),
        blurb: new URL(c.url).host,
        icon: 'symbol:plug',
        can: [L('由这个服务自己提供的功能', 'Whatever this service offers')],
        scopes: [
          { id: 'read', label: L('读取内容', 'Read content'), kind: 'read', required: true },
          { id: 'write', label: L('新建和修改内容', 'Create and change content'), kind: 'write' },
        ],
        route: 'mcp',
        auth: c.token ? 'none' : 'oauth',
        custom: true,
        mcp: { url: c.url, token: c.token },
      }
    )
  }
  /** 由连接器模块提供：还缺什么要先填 */
  setupFor: (e: Entry) => Connector['setup'] = (e) => e.setup

  connector(id: string): Connector | undefined {
    const e = this.entry(id)
    if (!e) return
    const { app: _a, google: _g, mcp: _m, ...rest } = e
    return { ...rest, ...this.link(id), setup: this.setupFor(e), ...(this.linking === id ? { linking: true } : {}) }
  }
  connectors(): Connector[] {
    return [...CATALOG.map((c) => c.id), ...this.db.customs.all().map((c) => c.id)].map((id) => this.connector(id)!)
  }
  isOn(id: string) {
    return this.link(id).status === 'on'
  }
  /** Google 的三个服务共用一份应用信息：一个填好或失效了，其他几个「要不要填」也跟着变 */
  appChanged(id: string) {
    const app = this.entry(id)?.app
    if (app) for (const e of CATALOG) if (e.app === app && e.id !== id) this.emit({ type: 'connector', connector: this.connector(e.id)! })
  }
  /** 它正在自己去连的那个服务 */
  linking?: string
  setLink(id: string, p: Partial<Link>): Connector {
    this.db.links.put({ ...this.link(id), ...p, id })
    const c = this.connector(id)!
    this.emit({ type: 'connector', connector: c })
    return c
  }

  // ---------- 其他 ----------
  log(a: Omit<Activity, 'id' | 'at'>) {
    const v = this.db.activities.put({ id: uid('a'), at: Date.now(), ...a })
    this.emit({ type: 'activity', activity: v })
  }
  /** 后台每隔一会儿就做一遍的事，半天只记一次，不把别的挤掉 */
  logOnce(a: Omit<Activity, 'id' | 'at'>) {
    if (!this.db.activities.last(100).some((x) => x.title === a.title && x.kind === a.kind && Date.now() - x.at < 12 * 3600_000)) this.log(a)
  }
  putReminder(r: StoredReminder) {
    this.db.reminders.put(r)
    this.emit({ type: 'reminder', reminder: publicReminder(r) })
    return r
  }
  deleteReminder(id: string) {
    this.db.reminders.delete(id)
    this.emit({ type: 'reminderRemoved', id })
  }
  putGoal(g: StoredGoal) {
    this.db.goals.put(g)
    this.emit({ type: 'goal', goal: publicGoal(g) })
    return g
  }
  deleteGoal(id: string) {
    this.db.goals.delete(id)
    this.emit({ type: 'goalRemoved', id })
  }
  putMade(m: StoredMade) {
    this.db.made.put(m)
    this.emit({ type: 'made', made: publicMade(m) })
    return m
  }
  deleteMade(id: string) {
    this.db.made.delete(id)
    this.emit({ type: 'madeRemoved', id })
  }
  madeAnywhere = (id: string) => this.spaces.main.made.get(id) ?? this.spaces.demo.made.get(id)
  /** 小工具里存了东西，App 不用知道 */
  saveMade = (m: StoredMade) => void (this.spaces.main.made.get(m.id) ? this.spaces.main : this.spaces.demo).made.put(m)
  /** own：它自己记的，对话里已经有了，不用为它换掉系统提示（换了要从头读一遍，费钱） */
  putMemory(m: Memory, own = false) {
    this.db.memories.put(m)
    this.ownMemory(m.id, own)
    this.emit({ type: 'memory', memory: m })
    for (const f of onMemory) f()
    return m
  }
  private ownMemory(id: string, own: boolean) {
    const key = 'own:' + this.space
    const rest = getMeta<string[]>(key, []).filter((x) => x !== id)
    setMeta(key, own ? [...rest, id] : rest)
  }
  /** 删掉的马上从系统提示里拿掉。旧的对话里可能还有，记着别又捡回来 */
  deleteMemory(id: string) {
    const m = this.db.memories.get(id)
    this.db.memories.delete(id)
    this.ownMemory(id, false)
    const key = 'gone:' + this.space
    if (m) setMeta(key, [...getMeta<{ text: string; at: number }[]>(key, []), { text: m.text, at: Date.now() }].slice(-50))
    this.emit({ type: 'memoryRemoved', id })
    for (const f of onMemory) f()
  }
  putPage(p: Page) {
    this.db.pages.put(p)
    this.emit({ type: 'page', page: p })
    return p
  }
  deletePage(id: string) {
    this.db.pages.delete(id)
    this.emit({ type: 'pageRemoved', id })
  }
  allowed(key: string) {
    return !!this.db.grants.get(key)
  }
  allow(g: Grant) {
    this.db.grants.put({ ...g, id: g.key })
    this.emit({ type: 'grants', grants: this.grants() })
  }
  revoke(key: string) {
    this.db.grants.delete(key)
    this.emit({ type: 'grants', grants: this.grants() })
  }
  grants(): Grant[] {
    return this.db.grants.all().map(({ id: _, ...g }) => g)
  }

  get persona(): Persona {
    return getMeta('persona', { name: '', tone: '', callMe: '' })
  }
  setPersona(p: Partial<Persona>) {
    setMeta('persona', { ...this.persona, ...p })
    this.emit({ type: 'persona', persona: this.persona })
  }
  get prefs(): Prefs {
    return { ...DEFAULT_PREFS(), ...getMeta<Partial<Prefs>>('prefs', {}) }
  }
  setPrefs(p: Partial<Prefs>) {
    setMeta('prefs', { ...this.prefs, ...p })
    const was = lang()
    setLang(p.lang)
    this.emit({ type: 'prefs', prefs: this.prefs })
    // 连接器、AI 的说明都是另一种语言了，重新取一遍
    if (lang() !== was) this.emit({ type: 'reset' })
  }

  setDemo(on: boolean) {
    this.demo = on
    setMeta('demo', on)
    this.run = { state: 'idle' }
    this.emit({ type: 'reset' })
  }

  /** 清空对话。提醒、目标、记忆和连接都留着 */
  clearChat() {
    transaction(() => {
      // 那张卡片没了，下次从「目标」页开始
      for (const { itemId: _, ...g } of this.db.goals.all()) this.db.goals.put(g)
      for (const k of ['items', 'messages', 'inbox', 'calls'] as const) this.db[k].clear()
    })
    this.run = { state: 'idle' }
    this.emit({ type: 'reset' })
  }

  /** 办完的只留最近的一些 */
  goals(): Goal[] {
    const all = this.db.goals.all()
    const done = all.filter((g) => g.state === 'done').sort((a, b) => a.updated - b.updated).slice(-30)
    return all.filter((g) => g.state !== 'done' || done.includes(g)).map(publicGoal)
  }

  state(): State {
    const items = this.db.items.last(201)
    return {
      seq: this.seq,
      now: Date.now(),
      version: VERSION,
      demo: this.demo,
      run: this.run,
      items: items.slice(-200),
      hasMore: items.length > 200,
      connectors: this.connectors(),
      reminders: this.db.reminders.all().map(publicReminder),
      goals: this.goals(),
      activities: this.db.activities.last(200).reverse(),
      memories: this.db.memories.all(),
      grants: this.grants(),
      persona: this.persona,
      soul: soul(),
      prefs: this.prefs,
      ai: this.ai(),
      browser: this.browser(),
      pc: this.pc(),
    }
  }
}

export function publicReminder(r: StoredReminder): Reminder {
  const { task, every: _e, until: _u, clock: _c, tainted: _t, outside: _o, fails: _f, looked: _l, told: _d, goal: _g, ...rest } = r
  // 到时候要做什么要让你看见：别人写在邮件里的话，可能会骗它定一个标题很普通的任务
  return r.kind === 'task' && task && task !== r.text ? { ...rest, task } : rest
}

export interface StoredMade extends Made {
  /** 只有小工具有：链接里的钥匙 */
  key?: string
  /** 小工具里存的内容 */
  data?: Record<string, string>
  /** 内容改过几次。别的设备改了，这边就重新打开 */
  turn?: number
}
export const publicMade = ({ key: _k, data: _d, turn: _t, ...m }: StoredMade): Made => m

export function publicGoal({ n: _n, tainted: _t, outside: _o, seen: _s, auto: _a, ...rest }: StoredGoal): Goal {
  return rest
}

export const hub = new Hub()

/** 能直接给用户看的错误 */
export class Friendly extends Error {
  code: string
  status: number
  constructor(message: string, code = 'bad', status = 400) {
    super(message)
    this.code = code
    this.status = status
  }
}
