/**
 * 服务器和客户端之间传的全部数据。iOS 的 Core/Models.swift 和 Windows 的 src/core/model.rs 与这里一一对应。
 * 时间一律是毫秒时间戳；字段名一律 camelCase；客户端遇到不认识的字段或卡片类型要忽略，不能报错。
 */

// ---------- 连接器 ----------
export type ConnectorStatus = 'off' | 'connecting' | 'on' | 'expired'

export interface Scope {
  id: string
  label: string
  kind: 'read' | 'write'
  /** 必需的权限不能在授权时关掉 */
  required?: boolean
}

export interface Field {
  id: string
  label: string
  placeholder?: string
  secret?: boolean
  optional?: boolean
  /** 已保存的非机密内容，用来预填 */
  value?: string
}

/** 连接之前要你先填的东西。有它就先显示这张表单，再连接 */
export interface Setup {
  steps: string[]
  link?: { label: string; url: string }
  fields: Field[]
  /** 它会自己连：点了同意以后会做哪几件事。没有这一项的，只能照着填 */
  auto?: string[]
}

export interface Connector {
  id: string
  name: string
  category: string
  blurb: string
  /** "brand:gmail" 用 shared/icons 里的官方图标；"symbol:mail" 用系统图标 */
  icon: string
  can: string[]
  /** 明确说清做不到的事 */
  cannot?: string
  scopes: Scope[]
  /** direct 自己写的；mcp 对方官方服务；handoff 只能跳到对方 App */
  route: 'direct' | 'mcp' | 'handoff'
  /** oauth 打开对方登录页；fields 填表；none 点一下就好 */
  auth: 'oauth' | 'fields' | 'none'
  setup?: Setup
  /** 能主动推送的事件，例如「新邮件」 */
  event?: string
  status: ConnectorStatus
  granted: string[]
  /** some：改动前问；always：每一步都问 */
  ask: 'some' | 'always'
  events: boolean
  since?: number
  /** 连的是哪个账号 */
  account?: string
  error?: string
  /** 你自己加的服务，可以删除 */
  custom?: boolean
  /** 你点了同意，它正在自己去连 */
  linking?: boolean
}

// ---------- 对话 ----------
export interface FileRef {
  id: string
  name: string
  mime: string
  size: number
  /** 相对服务器地址，要带授权头 */
  url: string
}

export interface CallShare {
  id: string
  label: string
  value: string
  on: boolean
}

export interface Row {
  label: string
  value: string
  /** 改动前的值，显示成划掉的旧值 */
  was?: string
}

export interface LinkItem {
  id: string
  title: string
  url: string
  /** 例如 youtube.com */
  site: string
  /** 一句短的：「5:54，2 天前」「4.6 分，走路 8 分钟」 */
  note?: string
  /** 连货币一起写好的：「฿1,290」 */
  price?: string
  /** 最突出的一点，两到五个字 */
  tag?: string
  /** 封面，在这个服务器上的地址，要带授权头。没有就是没找到 */
  image?: string
  video?: boolean
}
/** 搜以前的对话找到的一条 */
export interface Found {
  id: string
  at: number
  /** 是你说的 */
  mine: boolean
  /** 对上的那一小段 */
  text: string
}
export type Card =
  | {
      type: 'connect'
      connectorId: string
      status: 'idle' | 'connecting' | 'on' | 'expired' | 'declined' | 'failed'
      /** 连好以后接着做的事 */
      then: string
      error?: string
      /** 也可以改连的其他连接器 */
      alternatives?: string[]
      /** 缺哪种权限。服务已经连着、只差这一项时也会弹这张卡片，所以要看 granted 里有没有它，不能只看连没连上 */
      need?: 'read' | 'write'
    }
  | {
      type: 'approval'
      connectorId?: string
      title: string
      rows: Row[]
      /** 正文，例如邮件内容。editable 为真时可以直接改 */
      body?: string
      editable?: boolean
      confirm: string
      deny: string
      /** 完成后收成一行时显示的字 */
      done: string
      /** 有这个文字才提供「以后都允许」 */
      always?: string
      danger?: boolean
      status: 'waiting' | 'sending' | 'done' | 'denied' | 'failed'
      /** 按「以后都允许」自动通过的 */
      auto?: boolean
      /** status 为 sending 时，在这个时间之前可以撤销 */
      undoUntil?: number
      error?: string
      /** status 为 failed 时：确定没做成，可以点「再试一次」照原样重做。没有这个就只显示原因 */
      retry?: boolean
    }
  | {
      type: 'progress'
      steps: { id: string; label: string; state: 'doing' | 'done' | 'failed'; connectorId?: string }[]
      done: boolean
      stopped?: boolean
    }
  | {
      type: 'agenda'
      title: string
      items: { id: string; start: number; end: number; allDay?: boolean; title: string; note?: string; clash?: boolean }[]
    }
  | {
      type: 'choices'
      title: string
      options: { id: string; title: string; meta: string[]; tag?: string }[]
      picked?: string
    }
  | {
      type: 'basket'
      title: string
      currency: string
      items: { id: string; name: string; price: number; qty: number; note?: string }[]
      fee: number
      confirm: string
      status: 'editing' | 'confirmed'
    }
  | {
      type: 'handoff'
      connectorId: string
      title: string
      note: string
      button: string
      url: string
      /** 对方 App 没装时打开的网页 */
      fallbackUrl?: string
      opened?: boolean
    }
  | { type: 'reminder'; reminderId: string }
  | {
      /** 一件大事的计划。内容在 State.goals 里，一直是最新的；那边没有这个编号就是删掉了 */
      type: 'plan'
      goalId: string
    }
  | { type: 'sources'; items: { title: string; url: string; site: string }[] }
  | {
      /** 推荐的几样东西：视频、文章、店、酒店、商品。点一下打开 url */
      type: 'links'
      title?: string
      items: LinkItem[]
    }
  | {
      type: 'call'
      name: string
      number: string
      purpose: string
      shares: CallShare[]
      status: 'waiting' | 'denied' | 'dialing' | 'live' | 'ended' | 'failed'
      startedAt?: number
      endedAt?: number
      lines: { who: 'ai' | 'them'; text: string }[]
      result?: string
      /** 你中途挂断的 */
      cut?: boolean
      /** 演示模式里的模拟通话 */
      simulated?: boolean
      /** 从你的电脑上打：手机连接（你自己的号码）、WhatsApp、微信。没有就是 Twilio */
      app?: 'phone' | 'whatsapp' | 'wechat'
      /** 现在要你做什么，例如「在 WhatsApp 里点一下语音通话」 */
      guide?: string
    }
  | {
      /** 它做好的一个文件或小工具 */
      type: 'made'
      made: Made
    }
  | {
      /** 它在操控你的电脑 */
      type: 'pc'
      title: string
      /** 哪台电脑 */
      host: string
      /** 现在在哪个程序里 */
      app?: string
      step?: string
      shot?: string
      status: 'working' | 'done' | 'stopped'
    }
  | {
      /** 它在自己的浏览器里办事。点开能看实时画面，随时可以接管 */
      type: 'browser'
      /** 在办什么，例如「查曼谷到清迈的火车票」 */
      title: string
      /** 例如 web.telegram.org */
      site: string
      url: string
      /** 现在这一步，例如「点「搜索」」 */
      step?: string
      /** 网页的小图，和 FileRef.url 一样要带授权头。每换一张地址都不同 */
      shot?: string
      /** working 它在操作；blocked 停下来等你；user 你在操作；done 办完了；stopped 中途停了 */
      status: 'working' | 'blocked' | 'user' | 'done' | 'stopped'
      block?: BrowserBlock
    }

export interface BrowserBlock {
  /** code 填验证码；login 登录；captcha 人机验证；confirm 在别的设备上点确认或扫码；other 别的只有你能做的 */
  kind: 'code' | 'login' | 'captcha' | 'confirm' | 'other'
  /** 要你做什么，例如「填一下短信验证码」 */
  title: string
  /** 网页上的说明，例如「验证码已发到 138****0000」 */
  hint?: string
  /** 哪里没通过，例如「验证码不对」 */
  error?: string
  /** 验证码正在填进网页 */
  sending?: boolean
  /** 有这个，说明连着能收到验证码的地方，它可以自己去拿来填。你自己填也照样行 */
  auto?: {
    /** ask 等你允许；looking 正在等它发来；found 收到一个，但看不出是不是这个网站发的，要你认一下；none 等了几分钟没有 */
    state: 'ask' | 'looking' | 'found' | 'none'
    /** 去哪里拿，例如「Gmail、短信」 */
    from: string
    /** found 时：是谁发来的、写着什么（码盖住了） */
    text?: string
  }
}

export type CardOf<T extends Card['type']> = Extract<Card, { type: T }>

export interface Item {
  id: string
  at: number
  kind: 'user' | 'agent' | 'card'
  text?: string
  files?: FileRef[]
  /** 还在往后写 */
  streaming?: boolean
  /** 通话时说的 */
  voice?: boolean
  /** 建议回答。只有对话里最后一条 agent 消息的才显示 */
  replies?: string[]
  /** 它主动找你时，说明是因为什么 */
  event?: { label: string; connectorId?: string }
  error?: { code: string; action: 'settings' | 'retry' | 'none' }
  card?: Card
}

/** 你在卡片上做的操作 */
export type CardAction =
  | { type: 'declined' }
  | { type: 'approve'; body?: string; always?: boolean }
  | { type: 'deny' }
  | { type: 'undo' }
  | { type: 'pick'; id: string }
  | { type: 'qty'; id: string; qty: number }
  | { type: 'confirm' }
  | { type: 'opened' }
  | { type: 'share'; id: string; on: boolean }
  | { type: 'call' }
  | { type: 'hangup' }
  /** 浏览器卡片：验证码。直接填进网页，不给 AI，也不存 */
  | { type: 'code'; code: string }
  /** 浏览器卡片：让它自己去拿验证码；found 时是「就用这个」；none 时是再等一次。always：这个网站以后都这样 */
  | { type: 'autocode'; always?: boolean }
  /** 浏览器卡片：我弄好了，接着做 */
  | { type: 'resume' }
  /** 浏览器卡片：这件事不做了 */
  | { type: 'skip' }

export interface Run {
  /** idle 空闲；thinking 在想；tool 在用工具；writing 在写回答；waiting 等你点卡片 */
  state: 'idle' | 'thinking' | 'tool' | 'writing' | 'waiting'
  /** 显示在名字下面的状态，例如「正在看明天的日程」 */
  label?: string
  waitingItemId?: string
  /** 轮到你了：要你点卡片、在电脑上弄一步，或者它在电脑上做到一半问了你一句。电脑版的窗口这时自己到最前面 */
  yours?: boolean
}

// ---------- 其他 ----------
/** 它做好的东西。小工具（app）是一个能操作、能保存内容的网页 */
export interface Made {
  id: string
  kind: 'app' | 'pdf' | 'word' | 'sheet' | 'text' | 'audio'
  title: string
  /** 一句话说明 */
  note?: string
  file: FileRef
  /** 只有 app 有：在浏览器里打开的地址，相对服务器。里面带着钥匙，有这个链接的人就能打开 */
  link?: string
  at: number
}

/** 「点子」页里的一条：它想到的、现在能替你做的事 */
export interface Idea {
  id: string
  title: string
  /** 为什么想到这个，会怎么做 */
  text: string
  /** 点了以后替你说的话 */
  say: string
  /** 会用到哪个服务，拿来显示图标 */
  connectorId?: string
}
export interface Ideas {
  ideas: Idea[]
  at: number
  /** 正在想新的 */
  making: boolean
  /** 没想出来的原因 */
  error?: string
}

/** 电脑上弹出来的一条通知 */
export interface Notice {
  id: string
  app: string
  title: string
  text: string
  at: number
}

export interface Reminder {
  id: string
  text: string
  /** time 到点说一句；task 到点去做一件事；watch 盯着一个条件；event 某个服务有新动静时 */
  kind: 'time' | 'task' | 'watch' | 'event'
  /** 下一次运行的时间；watch 是下一次检查的时间 */
  at: number
  repeat?: 'daily' | 'weekdays' | 'weekly' | 'monthly'
  /** 条件的说明，例如「房东 2 天没回邮件」 */
  when?: string
  /** kind 是 task 时，到时候要它做的事 */
  task?: string
  /** 每月几号。小月没有 31 号时，at 会落在月底，下个月再回到 31 号 */
  day?: number
  /** 盯不了的原因，例如「Gmail 没连上」 */
  problem?: string
  connectorId?: string
  paused?: boolean
  done?: boolean
}

/** 计划里的一步 */
export interface GoalStep {
  id: string
  title: string
  /** todo 还没做；doing 正在做；waiting 在等（等时间、等回信、等你）；done 做完了；skipped 不做了；failed 没做成 */
  state: 'todo' | 'doing' | 'waiting' | 'done' | 'skipped' | 'failed'
  /** 做完的写结果，在等的写在等什么 */
  note?: string
  /** 等的是你：要你决定、付款、去现场这些 */
  you?: boolean
  /** 到时候叫它接着做的那个提醒 */
  reminderId?: string
}

/** 一件要分好几步、可能跨好几天的事。它自己一步步往前做 */
export interface Goal {
  id: string
  title: string
  /** 做成什么样算完成 */
  aim?: string
  /** draft 列好了，等你点开始；active 在办；paused 先停着；done 办完了 */
  state: 'draft' | 'active' | 'paused' | 'done'
  /** paused 时，为什么停着，例如「你按了停止」 */
  why?: string
  steps: GoalStep[]
  at: number
  /** 最后一次有进展 */
  updated: number
  /** 对话里的那张卡片 */
  itemId?: string
}

/** PATCH /v1/goals/:id。steps 要给全：带 id 的是原来那步（可以改名、换位置），没有 id 的是新加的，没列出来的就是删掉 */
export interface GoalChange {
  title?: string
  aim?: string
  steps?: { id?: string; title: string }[]
  /** active 开始或继续；paused 先停着；done 当作办完了 */
  state?: 'active' | 'paused' | 'done'
}

export interface Activity {
  id: string
  at: number
  kind: 'read' | 'write' | 'call' | 'perm' | 'remind' | 'error'
  title: string
  detail?: string
  connectorId?: string
  /** 点开跳到对话里的哪一条 */
  itemId?: string
}

export interface Memory {
  id: string
  text: string
  /** 从哪来的，例如「你在 12 月 26 日说的」 */
  from: string
  at: number
  /** 在 MEMORY.md 的哪一段。不写就是「关于你」 */
  group?: MemoryGroup
}
export type MemoryGroup = 'about' | 'likes' | 'open'

/** 它的人设，也是数据文件夹里的 SOUL.md */
export interface Soul {
  text: string
  /** 什么时候改的。0 是还没改过 */
  at: number
  by: 'start' | 'you' | 'it'
}
/** 它自己的两个文件 */
export interface SelfFiles {
  soul: Soul
  memory: { text: string; at: number }
  /** 文件在服务器的哪个文件夹里 */
  folder: string
}

/** 配对过的手机和电脑 */
export interface Device {
  id: string
  name: string
  at: number
  /** 就是现在这台 */
  current?: boolean
}

export interface Grant {
  key: string
  label: string
  connectorId?: string
}

export interface Persona {
  name: string
  /** 相对服务器地址；空就用默认头像 */
  avatar?: string
  /** 你给它的性格和说话方式 */
  tone: string
  /** 它怎么称呼你 */
  callMe: string
}

/**
 * 它动手前问你多少。
 * ask 每个会动手的步骤都问，新网站也先问；auto 打开网页这类安全的不问（平常用这个）；
 * full 直接做，只有花钱和收不回来的才问；open 连围栏拦下的也能做，拦下的那一步改成问你一次
 */
export type Mode = 'ask' | 'auto' | 'full' | 'open'
export interface Prefs {
  mode: Mode
  proactive: 'off' | 'important' | 'all'
  /** 每天早上第一条消息什么时候来，例如 08:10。空就是不要 */
  morning: string
  /** 这些程序的通知不看 */
  mute: string[]
  quiet: boolean
  quietFrom: string
  quietTo: string
  timezone: string
  /** Bark 推送地址或 key，空就不用 */
  bark: string
  /** 它说话的声音：stella 女声，tide 男声，el: 开头的是 ElevenLabs 上的 */
  voice: string
  /** 说多快，0.7 到 1.4，平常是 1 */
  voiceSpeed: number
  /** 高几个半音，-5 到 5，平常是 0 */
  voicePitch: number
  /** 服务器在云上时，浏览器开在哪里：auto 它自己看着办（平常在云端），cloud 云端，pc 你的电脑 */
  place: 'auto' | 'cloud' | 'pc'
  /** 程序自己写的字用哪种语言。没说过就是没有，由第一台连上来的设备定 */
  lang?: 'zh' | 'en'
}
/** 你的电脑 */
export interface PcState {
  /** 连着的话，叫什么 */
  name?: string
  /** 服务器不在这台电脑上，有两个地方可以选 */
  away: boolean
}

export interface Voice {
  id: string
  name: string
  note?: string
}
export interface Voices {
  voices: Voice[]
  /** 现成的几种快慢高低 */
  styles: { name: string; speed: number; pitch: number }[]
  /** 更多的声音没取到，为什么 */
  error?: string
}

export interface AiPreset {
  id: string
  name: string
  api: 'openai' | 'anthropic' | 'demo'
  baseUrl: string
  models: string[]
  needsKey: boolean
  keyUrl?: string
  note?: string
}

export type AiAccountId = 'chatgpt' | 'antigravity'
/** 不用密钥，用你订阅的账号。官方的程序在你电脑上登录和运行 */
export interface AiAccount {
  id: AiAccountId
  name: string
  /** unknown 还没看过；missing 电脑上没装；out 没登录；busy 正在登录；in 可以用 */
  state: 'unknown' | 'missing' | 'out' | 'busy' | 'in'
  /** 是哪一档订阅，例如 pro */
  plan?: string
  models: { id: string; name: string }[]
  /** 官方的安装说明 */
  install: string
}

export interface AiState {
  accounts: AiAccount[]
  /** 聊天正在用哪个账号。没有就是用密钥 */
  account?: { id: AiAccountId; model: string; effort: AiState['effort'] }
  /** 账号这会儿用不了，先换成密钥的原因 */
  accountNote?: string
  configured: boolean
  preset: string
  name: string
  model: string
  baseUrl: string
  /** 只给最后四位 */
  keyHint: string
  effort: 'none' | 'low' | 'high' | 'max'
  presets: AiPreset[]
  lastError?: { code: string; message: string }
  /** 能不能语音通话：听写和念都用 DeepSeek 的 */
  voice: boolean
  /** 现在的模型看得懂图片吗 */
  sees: boolean
}

/** 它自己的浏览器 */
export interface BrowserState {
  /** 服务器上装了能用的浏览器 */
  ready: boolean
  open: boolean
  url: string
  title: string
  /** 现在谁在操作 */
  control: 'agent' | 'user'
  /** 正在办的事是哪张卡片 */
  itemId?: string
  /** 开在你的电脑上，不是服务器上 */
  onPc?: boolean
}

export type PageKind = '人' | '项目' | '事情' | '地点' | '喜好' | '资料'
/** 资料库里的一页。不在 State 里，用 GET /v1/library 取 */
export interface Page {
  id: string
  title: string
  kind: PageKind
  /** Markdown */
  text: string
  /** 别的叫法和相关的词，找的时候用 */
  keys: string[]
  /** 怎么来的，例如「12月27日聊天时整理的」 */
  from: string
  at: number
  /** 里面可能有外面来的内容 */
  outside?: boolean
}

export interface State {
  seq: number
  now: number
  version: string
  /** 演示模式：AI 和连接器都是模拟的 */
  demo: boolean
  run: Run
  items: Item[]
  hasMore: boolean
  connectors: Connector[]
  reminders: Reminder[]
  goals: Goal[]
  activities: Activity[]
  memories: Memory[]
  grants: Grant[]
  persona: Persona
  soul: Soul
  prefs: Prefs
  ai: AiState
  browser: BrowserState
  pc: PcState
}

/** 事件流里的一条。seq 连续；断开重连时带上最后一个 seq，对不上就重新取整个 State */
export type ServerEvent = { seq: number } & (
  | { type: 'item'; item: Item }
  | { type: 'delta'; id: string; text: string }
  | { type: 'itemRemoved'; id: string }
  | { type: 'run'; run: Run }
  | { type: 'connector'; connector: Connector }
  | { type: 'connectorRemoved'; id: string }
  | { type: 'reminder'; reminder: Reminder }
  | { type: 'reminderRemoved'; id: string }
  | { type: 'goal'; goal: Goal }
  | { type: 'goalRemoved'; id: string }
  | { type: 'activity'; activity: Activity }
  | { type: 'memory'; memory: Memory }
  | { type: 'memoryRemoved'; id: string }
  | { type: 'page'; page: Page }
  | { type: 'pageRemoved'; id: string }
  | { type: 'grants'; grants: Grant[] }
  | { type: 'made'; made: Made }
  | { type: 'madeRemoved'; id: string }
  | ({ type: 'ideas' } & Ideas)
  | { type: 'persona'; persona: Persona }
  | { type: 'soul'; soul: Soul }
  | { type: 'prefs'; prefs: Prefs }
  | { type: 'ai'; ai: AiState }
  | { type: 'demo'; demo: boolean }
  | { type: 'browser'; browser: BrowserState }
  | { type: 'pc'; pc: PcState }
  /** 该弹系统通知了 */
  | { type: 'notify'; title: string; body: string; itemId?: string }
  /** 全部重取，例如清空了对话 */
  | { type: 'reset' }
)

/** 给 ServerEvent 去掉 seq，保留联合类型 */
type WithoutSeq<T> = T extends unknown ? Omit<T, 'seq'> : never
export type NewEvent = WithoutSeq<ServerEvent>

export interface ConnectRequest {
  /** 你点了「同意，让它自己连」：不用填 fields，它去对方网站弄好再填回来 */
  auto?: boolean
  granted?: string[]
  fields?: Record<string, string>
  /** 客户端自己在本机监听回调时给，例如 http://127.0.0.1:53121 */
  redirectBase?: string
}
export type ConnectResult =
  | { ok: true; status: ConnectorStatus; authUrl?: string }
  | { ok: false; error: string; field?: string }

export interface AiTestResult {
  ok: boolean
  message: string
  ms?: number
  /** 逐项结果：能连上、会用工具、能流式输出 */
  checks: { label: string; ok: boolean; detail?: string }[]
}
