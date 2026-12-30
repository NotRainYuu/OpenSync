import { showCard, tell, yourTurn } from '../agent/engine.ts'
import { toText } from '../agent/files.ts'
import { anyway, bare, blocked, eased, emergency, forbidden, hands, isOpen, itself, lasting, never, ON_PC, ownCard, OWN_CARD, scrub, warns } from '../agent/guard.ts'
import { onEnd, onRecover } from '../agent/hooks.ts'
import { TERMS, covered, current, holding, stash } from '../agent/pass.ts'
import { daily, peeks } from '../agent/peek.ts'
import { given, personal, risky, weighty } from '../agent/risk.ts'
import { dropShot, keepShot } from '../agent/shots.ts'
import { t, type Approval, type Args, type Ask, type Ctx, type Hold, type ToolDef } from '../agent/tool.ts'
import { doingText, low, room } from '../agent/wording.ts'
import { Friendly, hub } from '../hub.ts'
import { L, lang } from '../lang.ts'
import { lend, takeBack } from '../ai/lend.ts'
import { host, onDone, pc, several, type Task } from '../pc.ts'
import type { CardOf, Row } from '../protocol.ts'
import { clip, oneLine, sleep } from '../util.ts'
import { openCheck } from './web.ts'

/** 直接操控你的电脑。每一步动手前，先问电脑「真正会按到的是什么」，再决定要不要问你 */

interface Win {
  id: string
  title: string
  app: string
  exe: string
  active?: boolean
  minimized?: boolean
  blocked?: string
}
interface Node {
  ref: string
  role: string
  name: string
  value?: string
  on?: boolean
  /** 下拉、菜单、能展开的一段：现在开着没有 */
  open?: boolean
  off?: boolean
  focused?: boolean
  secret?: boolean
  depth: number
}
interface Look {
  window: Win
  kind: 'uia' | 'ocr'
  nodes: Node[]
  more?: boolean
}
interface Aim {
  node: Node
  window: Win
  around: string
  real: boolean
  place: string
}
interface Step {
  do: 'click' | 'double' | 'right' | 'type' | 'press' | 'scroll' | 'focus' | 'close' | 'wait'
  ref?: string
  text?: string
  enter?: boolean
}

// ---------- 哪台电脑、一件一件来 ----------
/** 这一轮在哪台电脑上做 */
let here: string | undefined
/** 这次调用在哪台电脑上做。定了就不换：你点头以后还是它；它断了也不会换到另一台上去点 */
function where(c: Ctx): string | undefined {
  c.call.pc ??= here ?? host()?.name
  return (here = c.call.pc)
}
type Opts = { ms?: number; signal?: AbortSignal }
/** 动手的几件。你看过原因、点了「还是做」，电脑那边的围栏也放行这一次；顺带看一眼、拍张图的不放行 */
const ACTS = ['aim', 'step', 'open', 'stat', 'file', 'run', 'code', 'list', 'find', 'grep', 'read']
const on = <T = any>(c: Ctx, op: string, args: object = {}, o: Opts = {}) => pc<T>(op, c.force && ACTS.includes(op) ? { ...args, force: true } : args, { at: where(c), signal: c.signal, ...o })
/** 定下是哪一台。连着好几台时，卡片上写清楚 */
function which(c: Ctx): Row[] {
  const at = where(c) ?? ''
  return several() ? [{ label: L('电脑', 'PC'), value: at }] : []
}
/** 同一台电脑上一次只做一件：两件事的点击不能混在一起 */
const turns = new Map<string, Promise<void>>()
async function turn<T>(c: Ctx, f: () => Promise<T>): Promise<T> {
  const at = where(c) ?? ''
  const before = turns.get(at)
  let free!: () => void
  turns.set(at, new Promise<void>((ok) => (free = ok)))
  await before
  try {
    if (c.signal.aborted) throw c.signal.reason
    return await f()
  } finally {
    free()
  }
}

// ---------- 卡片 ----------
let itemId: string | undefined
/** 最后那一下没做成 */
let flop = false
const card = () => (itemId ? hub.cardOf(itemId, 'pc') : undefined)
const patch = (p: Partial<CardOf<'pc'>>) => itemId && hub.patchCard(itemId, 'pc', p)
function doing(step: string, w?: Win) {
  patch({ step, ...(w ? { app: w.app } : {}) })
  hub.setRun({ state: 'tool', label: doingText(step) })
}
async function begin(c: Ctx, title: string) {
  if (card()?.status === 'working') return
  const at = where(c)
  flop = false
  if (at) itemId = showCard({ type: 'pc', title, host: at, status: 'working' })
  await on(c, 'begin', { title })
}
async function photo(c: Ctx, w?: string) {
  const id = itemId
  // 去连服务的时候，屏幕上随时会冒出密钥
  if (current() || holding()) return
  // 拍不到就没有小图，不耽误办事
  const r = await on<{ jpeg?: string }>(c, 'shot', { window: w, w: 900 }, { ms: 8000 }).catch(() => undefined)
  const old = card()?.shot
  if (!r?.jpeg || !id || id !== itemId) return
  patch({ shot: await keepShot(Buffer.from(r.jpeg, 'base64')) })
  if (old) dropShot(old)
}
onEnd.push((why) => {
  const s = card()
  trusted.clear()
  typed.clear()
  arrowed = ''
  menu = false
  last = here = undefined
  if (s?.status !== 'working') return
  patch({ status: why === 'idle' && !flop ? 'done' : 'stopped', step: undefined })
  hub.log({ kind: flop ? 'error' : 'write', title: L(`操控电脑：${s.title}`, `On the PC: ${s.title}`), detail: s.app ?? s.host, connectorId: 'pc', itemId: itemId! })
  itemId = undefined
  void pc('end', {}, { at: s.host }).catch(() => {})
})
onRecover.push(() => {
  for (const i of hub.db.items.last(300)) if (i.card?.type === 'pc' && i.card.status === 'working') hub.patchCard(i.id, 'pc', { status: 'stopped', step: undefined })
})

// ---------- 看 ----------
const line = (n: Node) =>
  `${'  '.repeat(Math.min(n.depth, 5))}[${n.ref} ${n.role}${n.off ? '（灰的）' : ''}] ${oneLine(n.name, n.role === '文字' ? 300 : 120)}${n.secret ? '（密码框，用户自己填）' : n.value ? ` = ${oneLine(n.value, 200)}` : ''}${n.on === true ? '（选中）' : n.on === false ? '（没选）' : ''}${n.open ? '（展开着）' : ''}${n.focused ? '（光标在这）' : ''}`
let last: { window: string; lines: string[] } | undefined
/** 变化不大时只说变化，省得每一步都把整个窗口再念一遍 */
function describe(l: Look, whole: boolean): string {
  const lines = l.nodes.map(line)
  const head = `窗口：${l.window.app} · ${l.window.title}（${l.window.id}）${l.kind === 'ocr' ? '\n这个程序读不出按钮，下面是认出来的字，位置可能不准。' : ''}`
  // 只是光标挪了地方，不算那一行变了
  const plain = (x: string) => x.replace('（光标在这）', '')
  const cursor = (all: string[]) => all.findLast((x) => x.includes('（光标在这）'))?.trim() ?? ''
  const before = last?.window === l.window.id ? last.lines : undefined
  const old = before && new Set(before.map(plain))
  last = { window: l.window.id, lines }
  const more = l.more ? '\n（还有很多没列出来，用 pc_look 的 find 找）' : ''
  if (old && !whole) {
    const now = new Set(lines.map(plain))
    const add = lines.filter((x) => !old.has(plain(x)))
    const gone = [...old].filter((x) => !now.has(x))
    const at = cursor(lines)
    const moved = at && plain(at) !== plain(cursor(before!)) && !add.some((x) => x.trim() === at) ? `\n光标现在在：${plain(at)}` : ''
    if (!add.length && !gone.length) return moved ? `${head}\n其他没变。${moved}` : `${head}\n和刚才一样，没有变化。`
    if (add.length + gone.length < lines.length * 0.5) return `${head}\n其他没变。${moved}${add.length ? `\n新的：\n${add.join('\n')}` : ''}${gone.length ? `\n不见了：\n${gone.slice(0, 20).join('\n')}` : ''}`
  }
  return `${head}\n${lines.join('\n') || '（没有看到内容）'}${more}`
}
const look = async (c: Ctx, a: { window?: string; find?: string } = {}) => {
  const l = await on<Look>(c, 'look', a, { ms: 15_000 })
  const url = BROWSER.test(l.window.exe) && l.nodes.find((n) => n.role === '网页' && /^https?:/.test(n.value ?? ''))?.value
  if (url) pages.set(l.window.id, { url, title: l.window.title })
  else if (!a.find) pages.delete(l.window.id)
  return l
}
/** 浏览器的每个窗口里，刚才开着哪一页。标题变了就是换了页，不算数 */
const pages = new Map<string, { url: string; title: string }>()
const pageOf = (w: Win) => (pages.get(w.id)?.title === w.title ? pages.get(w.id)!.url : '')
/** 你同意它自己去连一个服务，这一步就在那几个网页上 */
const agreed = (w: Win, q: Approval) => hub.connector('pc')?.ask !== 'always' && covered(pageOf(w), q, chatty(w) ? q.body : undefined)

// ---------- 要你点头的 ----------
/** 桌面程序里，点了会丢东西、改系统、放行别人的 */
const LOSE = /不保存|替换|覆盖|卸载|^(快速)?格式化(磁盘|驱动器|U ?盘)?$|重置(?!.{0,2}(筛选|过滤|条件|搜索|查询|排序|视图|缩放|列宽))|恢复出厂|^还原(所有|设置|默认|系统)|永久|清空(?!.{0,2}(筛选|过滤|条件|搜索|查询|输入))|关机|重启|注销|始终允许|^允许|^信任|^运行|^安装|don.?t save|\breplace\b|\boverwrite\b|\buninstall\b|\bformat (disk|drive)|factory reset|^empty\b|shut ?down|\brestart\b|sign out|always allow|^allow|^trust( (this )?(computer|site|location|publisher|document|file|sender))?$|^run$|^install/i
/** 聊天和邮件：回车、没写名字的按钮都可能是发出去 */
const CHAT = /^(weixin|wechat|wxwork|whatsapp|telegram|line|discord|slack|ms-teams|teams|qq|tim|dingtalk|feishu|lark|signal|skype|zoom|messenger|outlook|olk|hxoutlook|thunderbird|foxmail|mailmaster|phoneexperiencehost|yourphone|kakaotalk|viber|element|zalo)/i
/** 在浏览器里开着的聊天和邮件，看标题 */
const CHATS = /whatsapp|微信|wechat|telegram|messenger|instagram|slack|discord|teams|gmail|outlook|mail|邮箱|邮件|收件箱|inbox|\bline\b|linkedin|facebook|twitter|\/ x\b|微博|weibo|小红书|reddit|飞书|钉钉|lark|聊天|chat|私信/i
const BROWSER = /^(chrome|msedge|firefox|brave|opera|vivaldi|arc|360|qqbrowser|sogou|chromium|zen|librewolf)/i
/** 只改自己这份文件的：回车就是换行，不会发给谁 */
const LOCAL = /^(winword|excel|powerpnt|onenote|notepad|notepad\+\+|wordpad|wps|et|wpp|soffice|swriter|scalc|simpress|mspaint|calculatorapp|obsidian|typora|sublime_text)\.exe$/i
const WEBDOC = /- Google (docs|sheets|slides|文档|表格|幻灯片)/i
/** 平台明说不许软件替人操作的 */
const STRICT: [RegExp, zh: string, en: string][] = [
  [/^(weixin|wechat)/i, '微信不允许软件替人操作，账号可能被限制功能', 'WeChat doesn’t allow software to act for people, and may limit the account'],
  [/^whatsapp/i, 'WhatsApp 不允许自动操作，账号可能被限制', 'WhatsApp doesn’t allow automation, and may limit the account'],
]
/** 浏览器的地址栏。网页里写着「地址」的格子不是 */
const BAR = /地址和搜索|搜索或输入|输入网址|address and search|search or enter|enter address|アドレス.{0,4}検索|แถบที่อยู่/i
const SCHEME = /^\s*(javascript|data|file|vbscript|view-source|chrome|edge|about|blob|shell|search-ms|ms-[\w-]+|tel|mailto|tg|whatsapp|weixin)\s*:/i
/** 会被当成网址打开的。只是像也算：看错了多问一次，漏掉了就带出去了 */
const URLISH = /:\/\/|\\\\|\/\/|@|\S[.。．:]\S*[/?#]|^\S+[.。．](\p{L}|xn--)[^\s.。．]+$|^[\w.-]+:\d+$/u
const SEARCH = /搜索|搜尋|查找|筛选|找什么|想找|search|\bfind\b|filter|looking for|ค้นหา|検索/i
/** 名字里带着搜索，但其实是写东西的 */
const WRITES = /消息|发送|发布|评论|回复|留言|私信|正文|message|comment|reply|post|write/i
/** 聊天窗口里，写消息的格子常常就叫对方的名字，所以整个名字都得是搜索的说法 */
const CHATFIND = /^(搜索|搜尋|查找|筛选|search|find|filter|ค้นหา|検索)([\s,，、/()（）+.…&]|联系人|聊天|记录|消息|群聊?|文件|邮件|全部|网络结果|或|和|开始|新|对话|输入|号码|contacts?|chats?|messages?|people|conversations?|mail|or|and|start|an?|new|slack|teams|in|for|by|name|number|all|everything|ctrl|[a-z](?![a-z]))*$/i
const CALLING = /^(拨打|拨号|呼叫|打电话|接听|(语音|视频|音视频)(通话|聊天|会议)|发起(通话|会议)|call|dial|(start |join )?((voice|video|audio) ?)?(call|chat with voice)|answer)( .{0,30})?$/i
/** 打开也不会跑起来的。其他的一律请你自己点，和电脑那边的名单一样 */
const SHOWS = new Set('txt md log csv tsv json xml yaml yml pdf rtf doc docx xls xlsx ppt pptx odt ods odp wps et dps png jpg jpeg gif webp bmp heic avif tif tiff svg ico mp3 wav flac m4a aac ogg wma mp4 mov mkv avi webm wmv zip 7z rar epub mobi ics vcf eml srt psd ai fig sketch dwg blend xmind drawio'.split(' '))
/** 只是拿来看和编辑文件的程序。别的程序加上一个文件，可能就是在运行它，例如 Python */
const VIEWS = /word|excel|powerpoint|wps|onenote|记事本|notepad|画图|paint|photoshop|illustrator|chrome|edge|firefox|浏览器|照片|photos|vlc|播放器|player|预览|acrobat|reader|pdf|typora|obsidian/i
/** 点开就会跑起来的 */
const RUNS = /\.(exe|com|scr|pif|cmd|bat|ps1|psm1|psd1|vbs|vbe|js|jse|mjs|wsf|wsh|hta|msi|msp|mst|msix|msixbundle|appx|appxbundle|appinstaller|lnk|url|website|reg|jar|jnlp|py|pyw|pyz|cpl|msc|inf|scf|sct|dll|sys|ocx|application|appref-ms|gadget|chm|hlp|iso|img|vhdx?|xll|wll|diagcab|theme|themepack|settingcontent-ms|library-ms|search-ms|sh|rb|pl)$/i
/** 浏览器里：amazon.com、node.js 是网站的名字，不是程序 */
const PROGRAM = /\.(exe|msi|msix|msixbundle|appx|appinstaller|bat|cmd|ps1|vbs|scr|hta|jar|lnk|reg|iso|img)(?![\w-])/i
/** 文件夹窗口里会运行东西的、会挪动文件的 */
const RUNNING = /打开|开启|開啟|运行|執行|执行|安装|powershell|管理员|终端|命令提示|挂载|装载|\b(open|run|install|mount|terminal|administrator|command)\b/i
const MOVING = /粘贴|貼上|剪切|剪下|重命名|撤消|撤销|\b(paste|cut|rename|undo|redo)\b/i
/** 选文件、存文件的小窗口 */
const DIALOG = /^(打开|开启|開啟|另存为|保存|存储为|浏览|选择|插入|上传|文件上传|open|save|browse|select|choose|insert|file upload|upload)(?!.* - )/i
const PICK = /^(打开|开启|開啟|选择(文件夹)?|上传|open|select( folder)?|choose|upload)$/i
/** 像一条命令、一个路径，不是普通的字 */
const PATHY = /^\s*["']?([a-z]:|\\\\|\/\/|[~%]|\.{0,2}[\\/])|^\s*\w{2,}:(\/\/|\\\\)|^\s*(shell|search-ms|file|ms-[\w-]+)\s*:/i
const NETWORK = /^\s*["']?(\\\\|\/\/)\S|^\s*file:/i
/** Windows 不管结尾的点和空格 */
const trim = (p: string) => p.trim().replace(/^["']+|["']+$/g, '').replace(/[. ]+$/, '')
const ends = (p: string) => /\.([^.\\/]+)$/.exec(trim(p))?.[1]?.toLowerCase() ?? ''
const RUN = () => L('点开它就等于运行它。这一步要用户自己点', 'Opening it means running it, so you have to click it yourself')
/** 只是移动光标和常用的编辑键。其他的组合在不同程序里意思不一样，要问 */
const CALM = /^(shift\+)?(tab|arrow)?(up|down|left|right|tab|home|end|pageup|pagedown|pgup|pgdn|上|下|左|右)$|^(esc|escape|f2|f3|(shift\+)?f5|f11)$|^ctrl\+(shift\+)?(up|down|left|right|home|end|tab|pageup|pagedown)$|^ctrl\+[abcefghijklnoprstuvwxyz0-9=+-]$|^ctrl\+shift\+[tvn]$|^alt\+(left|right|up|f4)$/i
/** 你同意过的：在哪个程序里操作、在哪里填私人内容 */
const trusted = new Set<string>()
/** 它在哪些窗口里写过东西。写过以后，「评论」「完成」这些就是发出去 */
const typed = new Set<string>()
/** 刚在哪个窗口里按过上下键：接着在下拉框里按回车，是选中那一项，不是提交 */
let arrowed = ''
/** 刚在选文件的小窗口里右键点了一个文件，接着点的菜单是对那个文件做事 */
let menu = false
interface Keep extends Record<string, unknown> {
  i: number
  place: string
  print: string
  trust?: string
  /** 围栏拦下过，你点了「还是做」。当时还没看清是哪个窗口的，就没有 place */
  forced?: boolean
  /** 你在卡片里改过的字 */
  text?: string
  /** 点了就把写的东西发出去了 */
  sends?: boolean
  /** 要发东西的那个对话当时的样子。换了一个人，就不是你看到的那个了 */
  scene?: Scene
}
/** 倒计时、钟点会变，不算变了 */
const steady = (x: string) => x.replace(/\d+\s*[:：]\s*\d\d(\s*[:：]\s*\d\d)?/g, '').replace(/\d+\s*(秒钟?|分钟?|小时)|\d+\s*(s|secs?|seconds?|m|mins?|minutes?)\b/gi, '')
const print = (a: Aim, sends: boolean) => JSON.stringify([a.window.id, steady(a.window.title), a.node.ref, steady(a.node.name), a.node.value, ...(sends ? [] : [steady(a.around)])])
const key = (s: Step) => (s.text ?? '').trim().toLowerCase().replace(/\s*\+\s*/g, '+').replace(/^page (up|down)$/, 'page$1')
const isEnter = (s: Step) => s.do === 'press' && /^([a-z]+\+)*(enter|return|回车)$/.test(key(s))
const isField = (s: Step, a: Aim) => s.do === 'type' || /输入框|编辑|文档|网页|数字框|下拉框/.test(a.node.role)
const chatty = (w: Win) => CHAT.test(w.exe) || (BROWSER.test(w.exe) && CHATS.test(w.title))
const isSearch = (w: Win, n: string) => (chatty(w) ? CHATFIND.test(n) : SEARCH.test(n) && !WRITES.test(n))
/** 正在写的就是文件本身：Word 的正文、Excel 的格子。宏编辑器不算，那里写的是程序 */
const isDoc = (a: Aim) =>
  /^calculatorapp/i.test(a.window.exe) || (LOCAL.test(a.window.exe) ? !/visual basic|\bvba\b/i.test(a.window.title) && !DIALOG.test(a.window.title) && !/文件名|文件夹|地址|路径|file ?name|folder|address|path/i.test(a.node.name) && !/按钮|菜单|链接|勾选|单选|标签|列表|树|下拉/.test(a.node.role) : WEBDOC.test(a.window.title) && BROWSER.test(a.window.exe) && /文档|编辑|网页/.test(a.node.role))
/** 这一步会按下一个按钮吗 */
const pushes = (s: Step, field: boolean) => s.do === 'click' || s.do === 'double' || (!field && (isEnter(s) || /^(space|空格)?$/.test(key(s)) && s.do === 'press'))
const PHONE = /(?<![\w.:/])\+?\d[\d -]*(?!\s*(人|位|条|个|members|people|participants|online|[\d.:/%]))/gi
const SOS = () => L('报警和急救电话只能由你来打', 'Only you can call emergency numbers')
/** 只能你自己来的。你点过头以后、动手前也会再看一次 */
function yours(s: Step, a: Aim): string | undefined {
  const field = isField(s, a)
  const n = bare(a.node.name)
  const chat = chatty(a.window)
  if (field) {
    if (!isEnter(s) && !s.enter) return
    const text = s.do === 'type' ? (s.text ?? '') : (a.node.value ?? '')
    if (chat && emergency(text.trim())) return SOS()
    // 在输入框里按回车，按下去的是旁边那个「确定」。写文件、发消息不是
    return chat || isDoc(a) || isSearch(a.window, n) || BAR.test(n) ? undefined : hands('确定', a.around, true)
  }
  if (s.do !== 'press' && !pushes(s, field)) return
  if (CALLING.test(n) && (`${a.node.name} ${a.around}`.match(PHONE) ?? []).some((x) => emergency(x.trim()))) return SOS()
  // 聊天里说起钱不算；真要转账的按钮不叫「发送」
  return hands(n, chat && /^(发送|send)$/i.test(n) ? '' : a.around, a.real) ?? (s.do === 'press' && !CALM.test(key(s)) ? hands('确定', a.around, true) : undefined)
}

type Verdict = { hands: string } | { ask: Approval; trust?: string; sends?: boolean } | undefined
/** 选了 No rejection：本来要你自己点的，它来点，点之前问你一次。报警电话除外 */
const handed = (why: string, s: Step, a: Aim, rows: Row[]): Verdict =>
  !isOpen() || why === SOS() ? { hands: why } : { ask: { title: label(s, a) + L('？', '?'), rows: [...rows, ...(a.around ? [{ label: INSIDE(), value: oneLine(a.around, 200) }] : []), { label: NOTE(), value: why }], ...(s.do === 'type' && s.text ? { body: s.text } : {}), confirm: OK(), done: String(label(s, a)), danger: true, grave: true } }
const NOTE = () => L('注意', 'Note')
const INSIDE = () => L('窗口里写着', 'The window says')
const OK = () => L('可以', 'Approve')
const NAMELESS = () => L('（没有名字）', '(no name)')
const DIAL = () => L('拨打', 'Call')
/** 没认出是安全的，就先问 */
async function judge(s: Step, a: Aim, c: Ctx): Promise<Verdict> {
  const w = a.window
  const spot = `fill:${w.exe}|${w.title}`
  const rows: Row[] = [...which(c), { label: L('程序', 'App'), value: w.app === w.title ? w.app : `${w.app} · ${oneLine(w.title, 60)}` }]
  const beside: Row[] = a.around ? [{ label: INSIDE(), value: oneLine(a.around, 200) }] : []
  const strict = STRICT.find(([re]) => re.test(w.exe))
  if (strict && !trusted.has(w.exe)) return { trust: w.exe, ask: { title: L(`操作${/^[A-Za-z]/.test(w.app) ? ' ' : ''}${w.app}？`, `Use ${w.app}?`), rows: [...rows, { label: NOTE(), value: L(strict[1], strict[2]) }], confirm: L('继续', 'Continue'), done: L(`可以操作 ${w.app}`, `Allowed to use ${w.app}`), danger: true } }
  const n = bare(a.node.name)
  const k = s.do === 'press' ? key(s) : ''
  const field = isField(s, a)
  const web = BROWSER.test(w.exe)
  const chat = chatty(w)
  const doc = isDoc(a)
  const find = isSearch(w, n)
  const enter = (isEnter(s) && !(field && /^shift\+/.test(k))) || (s.do === 'type' && !!s.enter)
  const text = s.do === 'type' ? (s.text ?? '') : (a.node.value ?? '')
  const row = /列表项|树节点|^行$/.test(a.node.role)
  const button = /菜单项|按钮|链接|可点的/.test(a.node.role)

  // 文件夹窗口：双击、回车、在地址栏里打字，都可能是在运行程序；粘贴、剪切绕过了整理文件的卡片
  const files = /^explorer/i.test(w.exe)
  if (files || (menu && button)) {
    if (s.do === 'double' || k === 'ctrl+o' || (enter && !find) || (button && s.do === 'click' && RUNNING.test(n))) throw new Friendly('在文件夹里不双击、不按回车，也不点「打开」「运行」这些：那样可能会运行程序。打开文件或文件夹用 pc_open。')
    if (/^(ctrl\+[vxzy]|f2|shift\+insert)$/.test(k) || (button && s.do === 'click' && MOVING.test(n))) throw new Friendly('不在文件夹里粘贴、剪切、改名和撤消。这些用 pc_change 做，用户能一次看到全部改动。')
    if (files && s.do === 'type' && !find) throw new Friendly('不往文件夹窗口里打字。打开文件夹用 pc_open，改名用 pc_change。')
  }
  // 换行打进去是 Shift+回车。聊天和文档里只是换行，单行的格子和终端里就是执行
  if (s.do === 'type' && !enter && !doc && !chat && !files && /\n/.test(text))
    return { ask: { title: L('写进去？', 'Type this in?'), rows: [...rows, { label: L('写在', 'Into'), value: n || NAMELESS() }, { label: NOTE(), value: L('里面有换行，有的格子会当成按了回车', 'It has line breaks, and some fields treat those as Enter') }], body: text, editable: true, confirm: L('写进去', 'Type it in'), done: L('写好了', 'Typed in') } }
  if (!c.force && s.do === 'type' && !web && !doc && !chat && NETWORK.test(text)) throw blocked(L('只能用这台电脑上的文件，不能打开网络地址。', 'Only files on this PC can be used, not network addresses.'))
  // 把电脑上的文件交给网页或者聊天软件
  if ((web || chat) && DIALOG.test(w.title) && (enter || s.do === 'double' || (s.do === 'click' && PICK.test(n))))
    return { ask: { title: L('把这个文件交出去？', 'Hand over this file?'), rows: [...rows, ...(text || row ? [{ label: L('文件', 'File'), value: oneLine(text || a.node.name, 200) }] : []), ...beside], confirm: OK(), done: L('选好了文件', 'File picked'), danger: true } }
  if ((s.do === 'double' || (enter && !field) || a.node.role === '菜单项') && ((web ? PROGRAM : RUNS).test(trim(a.node.name)) || (s.do === 'double' && /^(setup|install(er)?|安装(程序|向导)?)$/i.test(n)))) return handed(RUN(), s, a, rows)
  if (web && button && s.do === 'click' && PROGRAM.test(a.node.name)) return handed(RUN(), s, a, rows)

  if (ownCard(n, `${w.exe} ${w.title}`, a.around)) throw forbidden(OWN_CARD())
  const own = yours(s, a)
  if (own) return handed(own, s, a, rows)
  // 聊天和邮件里，回车就是发出去
  const dials = chat && /^\+?\d[\d\s()-]{2,}$/.test(text.trim())
  if (chat && !BAR.test(n) && ((enter && field && (!find || dials)) || /^(alt\+s|ctrl\+enter)$/.test(k)))
    return { sends: true, ask: { title: find ? L('拨打？', 'Call this number?') : L('发出去？', 'Send this?'), rows: [...rows, ...beside], ...(text ? { body: text, editable: s.do === 'type' } : {}), confirm: find ? DIAL() : L('发送', 'Send'), done: find ? L('拨打了', 'Called') : L('发出去了', 'Sent') } }
  // 看过外面来的内容以后，要往别处填你的私事。网页可以把任何格子叫做「搜索」，所以要先看这一条
  const bar = web && field && BAR.test(n)
  // 地址栏里打的是网址，按网站同意就够了，见 openCheck
  if (s.do === 'type' && c.outside && personal(text) && !doc && (!enter || find || bar) && !(bar && URLISH.test(text.trim())) && !trusted.has(spot) && !given(text))
    return { trust: spot, ask: { title: L(`在 ${w.app} 里填写这些？`, `Fill this in in ${w.app}?`), rows: [...rows, { label: n || L('内容', 'Text'), value: oneLine(text, 200) }], confirm: OK(), done: L(`在 ${w.app} 里填好了`, `Filled in in ${w.app}`) } }
  if (bar) {
    if (!c.force && SCHEME.test(text)) throw blocked(L('地址栏里只能打开 http 和 https 的网址。', 'Only http and https addresses can be opened from the address bar.'))
    const url = text.trim()
    const ask = URLISH.test(url) ? openCheck(/^https?:/i.test(url) ? url : 'https://' + url, c) : undefined
    return ask && { ask: { ...ask, rows: [...which(c), ...ask.rows] } }
  }

  if (field) {
    // 下拉框开着，或者刚用上下键挑过：回车是选中那一项
    if (isEnter(s) && a.node.role === '下拉框' && (a.node.open || a.node.on || arrowed === w.id)) return
    if (s.do === 'press' && !enter) return doc || isEnter(s) || CALM.test(k) || /^((shift\+)?.|space|空格|backspace|退格|delete|del)$/u.test(k) ? undefined : keys()
    if (!enter || find || doc) return
    // 存文件时写个名字按回车，和点「保存」一样；写的是路径或者命令就要看一眼
    if (LOCAL.test(w.exe) && !PATHY.test(text) && !RUNS.test(trim(text)) && !/地址|address/i.test(n) && !risky('确定', a.around, false, false)) return
    const r = risky('确定', a.around, false, false)
    return { sends: !r, ask: { title: r ? L('按回车确定？', 'Press Enter to confirm?') : L('按回车提交？', 'Press Enter to submit?'), rows: [...rows, ...beside], ...(text && !r ? { body: text, editable: s.do === 'type' } : {}), confirm: r ? L('回车', 'Press Enter') : L('提交', 'Submit'), done: L('按了回车', 'Pressed Enter'), ...(r ? { danger: true, ...(weighty('', a.around, r.asks) ? { grave: true } : {}) } : {}) } }
  }
  if (/^(shift\+)?(delete|del)$/.test(k) && !doc) return { ask: { title: L('按 Delete 删除？', 'Press Delete to delete?'), rows: [...rows, { label: L('选中的', 'Selected'), value: n || NAMELESS() }], confirm: L('删除', 'Delete'), done: L('按了 Delete', 'Pressed Delete'), danger: true } }
  if (!pushes(s, field)) {
    if (s.do !== 'press' || doc) return
    // 不在写字的地方粘贴、剪切，动的可能是文件
    return (CALM.test(k) && !/^ctrl\+[vxzy]$/.test(k)) || k === 'backspace' ? undefined : keys()
  }

  const short = oneLine(n, room(16))
  const clicked = L(`点了「${short}」`, `Clicked “${short}”`)
  if (CALLING.test(n) && (a.real || chat)) return { sends: true, ask: { title: L(`点「${short}」打电话？`, `Click “${short}” to call?`), rows: [...rows, ...beside], confirm: DIAL(), done: clicked, danger: true } }
  if (!n && (chat || typed.has(w.id))) return { sends: true, ask: { title: L('点一个没写名字的按钮？', 'Click a button with no name?'), rows: [...rows, ...beside], confirm: L('可以点', 'Click it'), done: L('点了那个按钮', 'Clicked that button'), danger: true } }
  const r = risky(n, a.around, a.real, typed.has(w.id)) ?? (a.real && (LOSE.test(n) || (web && /^(仍?要?保留|keep( anyway| dangerous file)?)$/i.test(n))) ? { asks: a.around } : undefined)
  if (!r) return
  const sends = /发送|发出|发布|发表|评论|回复|留言|分享|转发|提交|完成|\b(send|post|publish|reply|comment|share|submit|done)\b/i.test(n)
  return { sends, ask: { title: L(`点「${short}」？`, `Click “${short}”?`), rows: [...rows, ...(r.asks || chat ? beside : [])], confirm: short.length <= L(6, 16) ? short : L('可以点', 'Click it'), done: clicked, danger: true, ...(weighty(n, a.around, r.asks) ? { grave: true } : {}) } }

  function keys(): Verdict {
    return { ask: { title: L(`按 ${s.text}？`, `Press ${s.text}?`), rows: [...rows, ...(n ? [{ label: L('光标在', 'Cursor in'), value: oneLine(n, 40) }] : []), ...beside], confirm: L('可以按', 'Press it'), done: L(`按了 ${s.text}`, `Pressed ${s.text}`), danger: true } }
  }
}

/** 一个对话现在的样子 */
interface Scene {
  /** 列表里选中的那一行，和它是谁 */
  row?: string
  who?: string
  names: string[]
}
async function scene(c: Ctx, w: string): Promise<Scene> {
  const { nodes } = await look(c, { window: w })
  const row = nodes.find((x) => x.on && x.name && /列表项|树节点|^行$/.test(x.role))?.name
  // 「小王 晚上见 12:30」和标题里的「小王」：标题正好是这一行开头的那几个字
  const who = row && nodes.map((x) => x.name).filter((x) => x && x !== row && row.startsWith(x)).sort((a, b) => b.length - a.length)[0]
  return { ...(row ? { row: oneLine(row, 80), who: who || row.split(/[\s,，]/)[0] } : {}), names: nodes.map((x) => oneLine(steady(x.name), 40)).filter(Boolean) }
}
/** 还是同一个对话吗。来了一两句新消息不要紧；换了人，标题和好几句话会一起不见 */
function still(was: Scene, now: Scene): boolean {
  if (was.who && now.row) return now.row.startsWith(was.who) && now.names.some((x) => x === was.who) === was.names.some((x) => x === was.who)
  const count = (all: string[]) => all.reduce((m, x) => m.set(x, (m.get(x) ?? 0) + 1), new Map<string, number>())
  const [a, b] = [count(was.names), count(now.names)]
  let gone = 0
  for (const [x, n] of a) {
    const left = b.get(x) ?? 0
    // 列表里有一次、标题里又有一次的，现在少了一次：标题换人了
    if (n === 2 && left === 1) return false
    gone += Math.max(0, n - left)
  }
  return gone <= 3 && gone <= was.names.length / 2
}

const label = (s: Step, a?: Aim) => {
  const n = a?.node.name ? L(`「${oneLine(a.node.name, 16)}」`, ` “${oneLine(a.node.name, 32)}”`) : ''
  return L(
    { click: `点${n || '一下'}`, double: `双击${n}`, right: `右键点${n}`, type: `填${n || '写'}`, press: `按 ${s.text}`, scroll: '往下看', focus: '切换窗口', close: '关窗口', wait: '等一下' },
    { click: `Click${n}`, double: `Double-click${n}`, right: `Right-click${n}`, type: `Fill in${n || ' a field'}`, press: `Press ${s.text}`, scroll: 'Scroll', focus: 'Switch windows', close: 'Close the window', wait: 'Wait a moment' },
  )[s.do]
}
/** 电脑那边说控件是什么，一直用中文，上面的判断都认它。写到卡片上给你看时才换成英文 */
const ROLES: Record<string, string> = { 按钮: 'button', 勾选框: 'checkbox', 下拉框: 'drop-down', 输入框: 'field', 链接: 'link', 图片: 'picture', 列表项: 'list item', 列表: 'list', 菜单: 'menu', 菜单项: 'menu item', 进度条: 'progress bar', 单选: 'option', 滑块: 'slider', 数字框: 'number field', 状态栏: 'status bar', 标签栏: 'tab bar', 标签页: 'tab', 树: 'tree', 树节点: 'tree item', 表格: 'table', 行: 'row', 列头: 'column header', 网页: 'web page', 文档: 'document', 窗口: 'window', 文字: 'text', 可点的: 'clickable', 一组: 'group' }
const MARKS: [string, string][] = [['（密码框，用户自己填）', ' (password)'], ['（选中）', ' (selected)'], ['（没选）', ' (not selected)'], ['（展开着）', ' (open)'], ['（光标在这）', '']]
const shown = (s: string) => {
  if (lang() !== 'en') return s
  const [, role = '', off = '', rest = ''] = /^(\S+?)(（灰的）)?(\s[\s\S]*|)$/.exec(s) ?? []
  // 只换末尾那几个记号，名字里正好写着的不动
  let end = ROLES[role] ? ROLES[role] + (off && ' (disabled)') + rest : s
  for (const [zh, en] of [...MARKS].reverse()) if (end.endsWith(zh)) end = end.slice(0, -zh.length) + en
  return end
}
/** 一步写成一行：点哪个、写什么，照它刚看到的窗口 */
const said = async (s: Step, c: Ctx) => {
  let at = s.ref ? last?.lines.find((l) => l.trimStart().startsWith(`[${s.ref} `))?.trim().replace(/^\[\S+ ([^\]]*)\]\s*/, '$1 ') : ''
  // 这一轮还没看过窗口，就现在问一下电脑那是什么
  if (s.ref && !at) at = await on<Aim>(c, 'aim', { ref: s.ref }, { ms: 8000 }).then((a) => `${a.node.role} ${a.node.name}`, () => L('（现在看不到是哪一个）', '(can’t see which one right now)'))
  return `${at ? label(s)!.replace(/ a field$/, '') : label(s)}${at ? `${L('：', ': ')}${oneLine(shown(at), 60)}` : ''}${s.do === 'type' ? `\n   ${L('写：', 'Text: ')}${s.text ?? ''}` : ''}${s.enter ? L('，再按回车', ', then press Enter') : ''}`
}
const lines = async (all: Step[], c: Ctx, from = 0) => {
  const out: string[] = []
  for (const [i, s] of all.entries()) out.push(`${from + i + 1}. ${await said(s, c)}`)
  return out
}
const aims = (s: Step) => ['click', 'double', 'right', 'type', 'press'].includes(s.do)

async function act(a: Args, c: Ctx): Promise<string | Hold | Ask> {
  const steps = (a.steps as Step[]).slice(0, 10)
  const keep = c.call.gate === 'approve' ? (c.call.keep as Keep | undefined) : undefined
  if (keep?.trust) trusted.add(keep.trust)
  /** 你点过「还是做」的那一步，窗口和按钮照样要对得上 */
  const forced = !!keep?.forced
  await begin(c, oneLine(a.goal || L('操控电脑', 'Working on the PC'), room(24)))
  let window: string | undefined
  for (let i = keep?.i ?? 0; i < steps.length; i++) {
    const s = { ...steps[i]!, ...(keep?.i === i && keep.text !== undefined ? { text: keep.text } : {}) }
    if (c.signal.aborted) throw c.signal.reason
    const done = i ? `前 ${i} 步做了，` : ''
    let aim: Aim | undefined
    try {
      // 上一步可能换了页：先看清楚现在是哪一页，才知道你同意过没有
      if (i && current() && window && !pages.has(window)) await look(c, { window }).catch(() => undefined)
      if (!c.force && s.do === 'press' && /\b(win|windows|meta|cmd|command|super)\b|ctrl\+alt\+del/i.test(key(s))) throw blocked(L('不能按 Windows 键组合。打开程序用 pc_open。', 'Windows key shortcuts can’t be pressed. Use pc_open to open a program.'))
      if (aims(s)) {
        aim = await on<Aim>(c, 'aim', { ref: s.ref })
        window = aim.window.id
        if (aim.node.secret && s.do !== 'click') return `${done}第 ${i + 1} 步是密码框，只能用户自己填。用 pc_wait 等用户填好，填好会自动接着。`
        if (current() && TERMS.test(aim.node.name)) return `${done}第 ${i + 1} 步是对方的条款，只能用户自己同意，没有点。说一句要用户勾什么、点什么，再用 pc_wait 等。`
        /** 你刚点过头的就是这一步 */
        const yes = keep?.i === i && !keep.trust && !forced
        if (keep?.i === i && keep.place && aim.place !== keep.place) throw new Friendly(L('窗口已经变了，没有动。要做就重新来一次。', 'The window has changed, so nothing was done. Start over if you still want it.'), 'changed')
        if (yes && print(aim, !!keep.scene) !== keep.print) throw new Friendly(L('那个按钮，或者窗口里写的内容已经变了，没有点。要做就重新来一次。', 'That button or the text in the window has changed, so nothing was clicked. Start over if you still want it.'), 'changed')
        if (yes && keep.scene && !still(keep.scene, await scene(c, window))) throw new Friendly(L('已经换成别的对话了，没有点。要做就重新来一次。', 'A different chat is open now, so nothing was clicked. Start over if you still want it.'), 'changed')
        const own = yes && !isOpen() ? yours(s, aim) : undefined
        let q = own ? { hands: own } : yes ? undefined : await judge(s, aim, c)
        // 「能不能动这个程序」不用问你，也只是这一问不用：按下去的是什么还要再看
        while (q && 'ask' in q && q.trust && !trusted.has(q.trust) && (eased(q.ask, 'pc') || agreed(aim.window, q.ask))) {
          trusted.add(q.trust)
          q = await judge(s, aim, c)
        }
        if (q && 'hands' in q) return yourTurn(), `${done}第 ${i + 1} 步（${label(s, aim)}）没有做：${q.hands}。窗口已经停在那里，请用户在电脑上自己点，点完说一声。`
        if (q && !eased(q.ask, 'pc') && !agreed(aim.window, q.ask)) {
          doing(L('等你点头', 'Waiting for your approval'), aim.window)
          // 对话里一直有新消息，所以发东西的时候认人，不认旁边的每一个字
          const now = q.sends && chatty(aim.window) ? await scene(c, window) : undefined
          await photo(c, window)
          return { ask: q.ask, keep: { i, place: aim.place, print: print(aim, !!now), trust: q.trust, ...(q.sends ? { sends: true } : {}), ...(now ? { scene: now } : {}) } satisfies Keep }
        }
        if (yes && c.body !== undefined && s.do === 'type') s.text = c.body
        if ((yes && keep.sends) || (q && 'ask' in q && q.sends)) typed.delete(window)
        menu = s.do === 'right' && DIALOG.test(aim.window.title) && /列表项|树节点|^行$/.test(aim.node.role)
      }
      doing(label(s, aim), aim?.window)
      flop = true
      await on(c, 'step', { ...s, ...(aim ? { place: aim.place } : {}) }, { ms: s.do === 'wait' ? 15_000 : 20_000 })
      flop = false
      arrowed = aim && s.do === 'press' && /^(arrow)?(up|down)$/.test(key(s)) ? aim.window.id : ''
      if (aim && !(s.do === 'type' && !s.enter)) pages.delete(aim.window.id)
      // 贴上去的、一个键一个键打的，也是写过
      const wrote = aim && ((s.do === 'type' && !s.enter) || (s.do === 'press' && isField(s, aim) && /^(ctrl\+v|(shift\+)?.)$/u.test(key(s))))
      if (aim && wrote && !isDoc(aim) && !isSearch(aim.window, bare(aim.node.name))) typed.add(aim.window.id)
    } catch (e) {
      // 选了 No rejection：围栏拦下的那一步，问你要不要还是做。同意以后从这一步接着
      if (e instanceof Friendly && e.code === 'fence' && isOpen() && !c.force) {
        const rest = (await lines([s, ...steps.slice(i + 1)], c, i)).join('\n')
        return { ask: anyway(`${label(s, aim)}${aim ? L(`（${aim.window.app}）`, ` (${aim.window.app})`) : ''}`, e.message, rest), keep: { i, place: aim?.place ?? '', print: '', forced: true, ...(s.text !== steps[i]!.text ? { text: s.text } : {}) } satisfies Keep }
      }
      if (!(e instanceof Friendly) || ['expired', 'offline', 'fence', 'final', 'stopped'].includes(e.code)) throw e
      if (keep?.i === i && !keep.trust) c.failed = e.message
      const now = await look(c, window ? { window } : {}).then((l) => describe(l, false)).catch(() => '')
      return `${done}第 ${i + 1} 步没做成：${e.message}\n\n${now}`
    }
  }
  // 做都做完了，只是现在前面的窗口不能看
  const l = await look(c).catch((e) => {
    if (e instanceof Friendly && ['fence', 'final'].includes(e.code)) return e.message
    throw e
  })
  if (typeof l === 'string') return `都做了。现在最前面的窗口不能看：${l}`
  const text = stash(describe(l, false))
  await photo(c, l.window.id)
  return text
}

// ---------- 文件 ----------
const size = (n: number) => (n < 1024 ? `${n} B` : n < 1048576 ? `${Math.round(n / 1024)} KB` : `${(n / 1048576).toFixed(1)} MB`)
const day = (ms: number) => new Date(ms).toISOString().slice(0, 10)
interface Entry {
  name?: string
  path?: string
  dir: boolean
  size: number
  modified: number
}
const entry = (e: Entry) => `${e.dir ? '📁 ' : ''}${e.path ?? e.name}${e.dir ? '' : `（${size(e.size)}，${day(e.modified)}）`}`
interface Change {
  do: 'write' | 'append' | 'edit' | 'mkdir' | 'copy' | 'move' | 'trash'
  path: string
  to?: string
  text?: string
  /** edit 时：原来的那一段 */
  find?: string
}
const VERB: Record<Change['do'], string> = { write: '写', append: '接着写', edit: '改一段', mkdir: '新建文件夹', copy: '复制', move: '移动', trash: '放进回收站' }
const VERB_EN: typeof VERB = { write: 'Write', append: 'Add to', edit: 'Edit part of', mkdir: 'New folder', copy: 'Copy', move: 'Move', trash: 'Recycle' }
const changeText = (x: Change) => `${L(VERB, VERB_EN)[x.do]} ${x.path}${x.to ? ` → ${x.to}` : ''}`

/** 这一批改动写成卡片：动哪些、盖掉哪些、写进去什么，一样不少 */
function changesCard(c: Ctx, list: Change[], over: Set<string>): { rows: Row[]; body: string; danger: boolean } {
  const bins = list.filter((x) => x.do === 'trash').length
  const runs = list.filter((x) => x.do !== 'trash' && x.do !== 'mkdir' && RUNS.test(trim(x.to ?? x.path))).length
  const start = list.some((x) => /启动|startup/i.test(x.to ?? x.path))
  const count = (k: number) => L(`${k} 项`, String(k))
  const covers = [...over].filter((p) => list.some((x) => x.path === p))
  return {
    rows: [
      ...which(c),
      { label: L('一共', 'Changes'), value: count(list.length) },
      ...(bins ? [{ label: L('放进回收站', 'To the Recycle Bin'), value: L(`${bins} 项，能找回来`, `${bins}, can be restored`) }] : []),
      ...(covers.length ? [{ label: L('会盖掉原来的', 'Overwrites'), value: covers.join('\n') }] : []),
      ...(start ? [{ label: NOTE(), value: L('放在「启动」里的，每次开机都会自动运行', 'Anything in Startup runs every time the PC starts') }] : runs ? [{ label: NOTE(), value: L('里面有能运行的文件', 'Some of these files can run') }] : []),
    ],
    // 要写进去的内容可能有好几行，和下一项隔开才分得清
    body: list.map((x, i) => changeText(x) + (x.do === 'edit' ? `\n- ${(x.find ?? '').replace(/\n/g, '\n- ')}\n+ ${(x.text ?? '').replace(/\n/g, '\n+ ')}${i < list.length - 1 ? '\n' : ''}` : x.text ? `\n${x.text}${i < list.length - 1 ? '\n' : ''}` : '')).join('\n'),
    danger: !!(bins || covers.length || runs || start),
  }
}
/** 不能碰的地方，动手的时候会说清楚 */
const quietly = (e: unknown) => {
  if (e instanceof Friendly && e.code === 'fence' && isOpen()) return false
  throw e
}
/** 那里有没有同名的。选了 No rejection，不能碰的地方也先看一眼有没有，才能告诉你会不会盖掉 */
const there = async (c: Ctx, path: string) => (await on<{ exists: boolean }>(c, 'stat', { path, ...(isOpen() ? { force: true } : {}) })).exists

/** 等你的时候，多久看一眼、最多等多久；page 是等网页自己打开 */
export const WAIT = { every: 2500, most: 10 * 60_000, page: 20_000 }
/** 「等你输密码」「请你输密码」都说成「输密码」 */
const waits = (what: unknown) => oneLine(String(what ?? ''), room(24)).replace(/^(等待|等着|等|请)?((你|用户)(来|去|自己)*)?\s*/, '').replace(/^(wait(ing)? (for |until )?)?((you|the user|user) (to )?)?(?=\S)/i, '')
const ITSELF = /^(?!.*\b(you|your|user|enter|type|fill|scan|tick|check|approve|confirm|phone|text|code|password|log ?in|sign ?in)\b).*\b(to )?(load|open|appear|show up|finish|respond|refresh|redirect|loading|opening|loaded)$/i
/** 等的是网页、程序自己，不是等你：不能说「等你」，也不该把窗口弹到你面前 */
const itsOwn = (what: string) => ITSELF.test(what) || /(加载|载入|打开|跳转|刷新|出现|弹出来?|显示|响应|反应)(完成?|完毕|好|出来|了)*$/.test(what) && !/你|用户|输|填|扫|勾|自己|手机|短信|验证|密码|登录/.test(what)
const waiting = (what: unknown) => (itsOwn(waits(what)) ? L(`等${apart(waits(what))}`, `Wait for ${low(waits(what))}`) : L(`等你${waits(what)}`, `Wait for you: ${low(waits(what))}`))
/** 顶上那行状态。中文本来就是「等你……」，不用加「正在」 */
const doingWait = (what: unknown) => L(waiting(what), doingText(waiting(what)))
/** 中文挨着英文名字，空一格 */
const apart = (x: string) => (/^[A-Za-z\d]/.test(x) ? ' ' : '') + x
/** 网址里的网站名，给你看 */
const siteOf = (u: unknown) => {
  try {
    return oneLine(new URL(String(u)).hostname.replace(/^www\./, ''), 30)
  } catch {
    return L('网页', 'the page')
  }
}
/** 要打开的叫什么 */
const target = (a: Args) => (a.app ? String(a.app) : a.path ? (String(a.path).split(/[\\/]/).filter(Boolean).pop() ?? L('文件', 'the file')) : siteOf(a.url))
const DEMO = '演示模式不会真的动电脑。告诉用户：退出演示模式就能用。'
const base = { connectors: ['pc'], kind: 'write' as const, outside: true }

export const pcTools: ToolDef[] = [
  {
    ...base,
    name: 'pc_look',
    description: '看用户自己的电脑屏幕：开着哪些窗口、最前面的窗口里有什么按钮和文字，网页里的字和填好的内容也在里面，不要用全选复制去读，那会盖掉用户的剪贴板。不是你自己的浏览器。返回的方括号开头是编号，[e12 按钮] 的编号是 e12。',
    parameters: t.obj({ window: t.str('只看这个窗口，填窗口编号。不填就是最前面的'), find: t.str('只要含有这些字的部分') }),
    free: '只看，不动',
    looks: true,
    label: () => L('看电脑屏幕', 'Look at the PC screen'),
    moves: () => '',
    then: () => L('看电脑上的窗口', 'look at the windows on your PC'),
    async run(a, c) {
      if (hub.demo) return DEMO
      const w = await on<{ windows: Win[]; locked?: boolean }>(c, 'windows')
      if (w.locked) return '电脑锁着，要用户先解锁。'
      const list = w.windows.map((x) => `- ${x.id} ${x.app} · ${oneLine(x.title, 60)}${x.active ? '（最前面）' : ''}${x.minimized ? '（最小化）' : ''}${x.blocked ? `（不能碰：${x.blocked}）` : ''}`).join('\n') || '（没有开着的窗口）'
      const l = await look(c, { window: a.window, find: a.find, ...(c.force ? { force: true } : {}) }).catch((e) => {
        if (e instanceof Friendly && e.code === 'fence' && isOpen() && !c.force) throw e
        if (e instanceof Friendly && !['expired', 'offline'].includes(e.code)) return e.message
        throw e
      })
      return `开着的窗口：\n${list}\n\n${typeof l === 'string' ? l : a.find ? l.nodes.map(line).join('\n') || `没有找到「${a.find}」。` : describe(l, true)}`
    },
  },
  {
    ...base,
    name: 'pc_act',
    description: '在用户的电脑上动手：点按钮、打字、按快捷键、滚动、切换和关闭窗口。先用 pc_look 看到编号。能一次想好的几步放在一起。发送、付款、删除、不保存这类会先弹卡片问用户，你直接做就行；密码只能用户自己填。不要用它打开命令行窗口打命令，要跑命令用 pc_run。',
    parameters: t.obj(
      {
        goal: t.str('在办什么，10 个字以内，给用户看，例如「整理简历的格式」'),
        steps: t.list(
          t.obj(
            {
              do: t.str('click 点；double 双击；right 右键；type 填写（先清空再写）；press 按键；scroll 滚动，text 填 up、down 或要滚到的字；focus 把窗口放到前面；close 关窗口；wait 等一会儿', { enum: ['click', 'double', 'right', 'type', 'press', 'scroll', 'focus', 'close', 'wait'] }),
              ref: t.str('编号，例如 e12。focus 和 close 填窗口编号'),
              text: t.str('要写的字、按键（Enter、Ctrl+S……）、毫秒数'),
              enter: t.bool('写完按回车'),
            },
            ['do'],
          ),
          '1 到 10 步，按顺序做。点了以后会换窗口的，等看到新窗口再做下一步',
        ),
      },
      ['goal', 'steps'],
    ),
    need: 'write',
    free: '每一步动手前都看着窗口判断，见 judge',
    looks: true,
    /** 选了「每次都问」：动手前把这几步都列出来。里面有发送、付款的，到那一步还会再问 */
    async approve(a, c) {
      if (hub.demo || hub.prefs.mode !== 'ask') return
      if (last && covered(pages.get(last.window)?.url ?? '')) return
      const steps = (a.steps as Step[]).slice(0, 10)
      if (steps.every((s) => ['scroll', 'wait', 'focus'].includes(s.do))) return
      return { title: L('在电脑上操作：', 'Do this on the PC: ') + oneLine(a.goal || '', room(24)), rows: which(c), body: (await lines(steps, c)).join('\n'), confirm: OK(), done: oneLine(a.goal || L('操控了电脑', 'Done on the PC'), room(24)) }
    },
    stops: true,
    then: (a) => a.goal,
    moves: (a) => a.goal || L('操控一下窗口', 'use a window'),
    run: (a, c) => (hub.demo ? DEMO : turn(c, () => act(a, c))),
  },
  {
    ...base,
    name: 'pc_open',
    looks: (a) => !!a.url && !a.app && !a.path,
    description: '在用户的电脑上打开一个程序、文件、文件夹或网址，返回打开后的窗口。用户想在自己的电脑上看到的才用它；只是上网查东西，用 web_search 或你自己的浏览器。',
    parameters: t.obj({ app: t.str('程序的名字，例如「记事本」「Excel」'), path: t.str('文件或文件夹。可以用 ~、桌面、下载、文档、图片 开头'), url: t.str('网址，会用用户默认的浏览器打开') }),
    need: 'write',
    label: (a) => L(`打开 ${oneLine(target(a), 24)}`, `Open ${oneLine(target(a), 48)}`),
    then: (a) => L(`打开${a.app ?? '它'}`, `open ${a.app ?? 'it'}`),
    moves: (a) => L(`打开${a.path && !a.app ? `「${target(a)}」` : apart(target(a))}`, `open ${a.path && !a.app ? `“${target(a)}”` : target(a)}`),
    stops: true,
    async approve(a, c) {
      if (hub.demo) return
      if (a.path) {
        const st = await on<{ exists: boolean; dir?: boolean }>(c, 'stat', { path: a.path })
        // Windows 会自己把「setup」补成「setup.exe」，所以没有的也不往下传
        if (!st.exists) throw new Friendly('没有这个文件。先用 pc_files 找到它的完整名字。')
        if (!c.force && !st.dir && !SHOWS.has(ends(a.path))) throw blocked(L('这种文件点开可能会运行程序，不替你打开。请用户自己点。', 'Opening this kind of file can run a program, so it isn’t opened for you. Click it yourself.'))
        if (a.app && !VIEWS.test(a.app)) return { title: L(`用 ${oneLine(a.app, 20)} 打开这个文件？`, `Open this file with ${oneLine(a.app, 40)}?`), rows: [...which(c), { label: L('文件', 'File'), value: a.path }], confirm: L('打开', 'Open'), done: L('打开了', 'Opened'), danger: true }
      }
      const ask = a.url ? openCheck(a.url, c) : undefined
      return ask && { ...ask, rows: [...which(c), ...ask.rows] }
    },
    run: (a, c) => (hub.demo ? DEMO : turn(c, async () => {
      if (!a.app && !a.path && !a.url) throw new Friendly('要填 app、path 或 url 里的一个。')
      if (a.url && !/^https?:\/\//i.test(a.url)) throw new Friendly('网址要以 http:// 或 https:// 开头。')
      let app: string | undefined
      if (a.app) {
        const { apps } = await on<{ apps: { name: string; id: string }[] }>(c, 'find_app', { name: a.app })
        if (!apps.length) throw new Friendly(L(`电脑上没找到「${a.app}」。`, `Couldn’t find “${a.app}” on the PC.`))
        const same = apps.find((x) => x.name.toLowerCase() === String(a.app).toLowerCase())
        if (!same && apps.length > 1 && !apps[0]!.name.toLowerCase().includes(String(a.app).toLowerCase())) return `没有正好叫「${a.app}」的，像的有：${apps.slice(0, 6).map((x) => x.name).join('、')}。用准确的名字再试一次。`
        app = (same ?? apps[0]!).id
      }
      await begin(c, L(`打开${apart(oneLine(target(a), 20))}`, `Open ${oneLine(target(a), 40)}`))
      flop = true
      const r = await on<{ window?: string }>(c, 'open', { app, path: a.path, url: a.url }, { ms: 30_000 })
      flop = false
      // 没说是哪个窗口的，不去猜：最前面的可能是你自己正在用的
      const l = r.window ? await look(c, { window: r.window }).catch(() => undefined) : undefined
      if (!l || (a.url && !BROWSER.test(l.window.exe) && !l.nodes.some((n) => n.role === '网页'))) return '打开了，但是还没认出是哪个窗口。用 pc_look 看一下开着哪些，再看要的那个。'
      const text = stash(describe(l, true))
      await photo(c, l.window.id)
      return text
    })),
  },
  {
    ...base,
    name: 'pc_wait',
    description: '电脑上停在一步只有用户能做的（输密码、验证码、在手机上确认、扫码、勾选条款）时用，等网页打开不用它（那用 pc_act 的 wait）：等用户弄好，窗口一往下走就自动接着，结果里有新的样子。调用前先说一句要用户做什么。',
    parameters: t.obj({ what: t.str('等用户做什么，12 个字以内，例如「输 Google 密码」'), until: t.str('弄好以后窗口里会出现的字。弄好了网址和标题也不变的（弹出一个小窗口）一定要填'), window: t.str('哪个窗口，填窗口编号。不填就是最前面的') }, ['what']),
    free: '只是等你',
    looks: true,
    stops: true,
    label: (a) => waiting(a.what),
    async run(a, c) {
      if (hub.demo) return DEMO
      // 调用之前最后看到的样子：你可能已经输完了
      const old = last
      const first = await look(c, { window: a.window })
      const w = first.window.id
      const begun = first.nodes.map((n) => n.name)
      const asks = (l: Look) => l.nodes.some((n) => n.secret)
      const print = (l: Look) => `${pageOf(l.window).split('?')[0]}|${steady(l.window.title)}|${asks(l)}|${fresh(l)}`
      /** 网址和标题都没变，里面的东西大半换了：扫完码就是这样 */
      const fresh = (l: Look) => {
        const names = new Set(l.nodes.map((n) => n.name))
        return begun.length > 2 && begun.filter((n) => !names.has(n)).length > begun.length * 0.6
      }
      const went = (l: Look) => `窗口往下走了，看看是不是弄好了。\n\n${describe(l, true)}`
      if (old?.window === w && old.lines.some((x) => x.includes('（密码框')) && !asks(first)) return went(first)
      const shows = (l: Look) => !!a.until && l.nodes.some((n) => n.name.includes(a.until))
      if (shows(first)) return went(first)
      if (itsOwn(waits(a.what))) {
        hub.setRun({ state: 'tool', label: doingWait(a.what) })
        const looks = (l: Look) => l.window.title + l.nodes.map((n) => n.name + (n.value ?? '')).join('|')
        let [l, was] = [first, '']
        for (const end = Date.now() + WAIT.page; Date.now() < end && (a.until ? !shows(l) : looks(l) !== was); ) {
          was = looks(l)
          await sleep(Math.min(WAIT.every, 800), c.signal)
          l = await look(c, { window: w }).catch(() => l)
        }
        return `${a.until && !shows(l) ? `等了一会儿，「${oneLine(a.until, 30)}」还没出现。现在是这样：` : '现在是这样：'}\n\n${describe(l, true)}`
      }
      /** 要的密钥已经出现在页面上了 */
      const keys = () => current()?.got.size ?? 0
      const had = keys()
      const was = print(first)
      hub.setRun({ state: 'tool', label: doingWait(a.what), yours: true })
      let now = was
      let away = 0
      for (const end = Date.now() + WAIT.most; Date.now() < end; ) {
        await sleep(WAIT.every, c.signal)
        // 你说话了，先听你说
        if (hub.db.inbox.all().some((m) => m.msg.role === 'user' && !m.msg.hidden)) return '用户说话了，先看用户说什么。这一步还没弄好，要接着等就再用一次 pc_wait。'
        const l = await look(c, { window: w }).catch((e) => {
          if (e instanceof Friendly && ['expired', 'offline', 'fence', 'final'].includes(e.code)) throw e
          return undefined
        })
        if (!l) continue
        if (current()) stash(l.nodes.map(line).join('\n'))
        if (shows(l) || keys() > had) return went(l)
        const p = print(l)
        // 换了样子，而且停稳了：输完密码中间会跳好几页
        if (p !== was && p === now) {
          // 去别的标签页拿验证码，不算弄好
          if (current() && !covered(pageOf(l.window)) && (asks(l) || ++away < 6)) continue
          return went(l)
        }
        now = p
      }
      return '等了很久还没弄好。告诉用户弄好以后说一声，你再接着。'
    },
  },
  {
    ...base,
    name: 'pc_files',
    description: '看用户电脑上的文件：list 列出文件夹；find 按名字找；read 读里面的文字（文档、表格、PDF、代码），代码和长文件可以只读几行；grep 在一个文件夹的全部文件里找字，看代码、找内容用它；send 把文件发到对话里给用户（人不在电脑前时，在手机上也能收到）。',
    parameters: t.obj({ do: t.str('做什么', { enum: ['list', 'find', 'grep', 'read', 'send'] }), path: t.str('文件或文件夹。可以用 ~、桌面、下载、文档、图片 开头。find 时是在哪里找，不填就找用户自己的几个文件夹'), query: t.str('find 时：文件名里的字；grep 时：内容里的字'), days: t.num('find 时：只要最近几天改过的'), types: t.str('grep 时：只看这几种文件，例如 ts,tsx'), from: t.num('read 时：从第几行开始，会带行号'), lines: t.num('read 时：读几行，默认 400') }, ['do']),
    free: '只看，不改',
    looks: true,
    label: (a) => L(
      { list: '看文件夹', find: `找「${a.query ?? '文件'}」`, grep: `在文件里找「${oneLine(a.query ?? '', 16)}」`, read: '读文件', send: '取文件' },
      { list: 'Look in a folder', find: a.query ? `Find “${a.query}”` : 'Find files', grep: `Search files for “${oneLine(a.query ?? '', 32)}”`, read: 'Read a file', send: 'Get a file' },
    )[a.do as 'list'] ?? L('看文件', 'Look at files'),
    then: () => L('找文件', 'find the file'),
    async run(a, c) {
      if (hub.demo) return DEMO
      if (a.do === 'find') {
        const r = await on<{ items: Entry[]; more?: boolean }>(c, 'find', { query: a.query ?? '', in: a.path, days: a.days }, { ms: 20_000 })
        return r.items.length ? r.items.map(entry).join('\n') + (r.more ? '\n（还有更多，把名字写具体一点）' : '') : '没有找到。换个词，或者换个文件夹。'
      }
      if (!a.path) throw new Friendly('要填 path。')
      if (a.do === 'list') {
        const r = await on<{ path: string; items: Entry[]; more?: boolean }>(c, 'list', { path: a.path })
        return `${r.path}\n${r.items.map(entry).join('\n') || '（空的）'}${r.more ? '\n（太多了，只列出前面的）' : ''}`
      }
      if (a.do === 'grep') {
        const r = await on<{ hits: { path: string; line: number; text: string }[]; more?: boolean; looked: number }>(c, 'grep', { path: a.path, query: a.query ?? '', types: a.types }, { ms: 25_000 })
        let at = ''
        return r.hits.length ? r.hits.map((h) => (h.path === at ? '' : `${(at = h.path)}\n`) + `  ${h.line}：${h.text}`).join('\n') + (r.more ? '\n（还有更多，把字写具体一点，或者换个小一点的文件夹）' : '') : `看了 ${r.looked} 个文件，没有找到。`
      }
      const r = await on<{ name: string; size: number; data: string }>(c, 'read', { path: a.path }, { ms: 60_000 })
      const data = Buffer.from(r.data, 'base64')
      if (a.do === 'read' && a.from) {
        const all = (await toText(data, '', r.name)).split(/\r?\n/)
        const from = Math.max(1, Math.round(a.from))
        return `${r.name}（共 ${all.length} 行）\n\n${clip(all.slice(from - 1, from - 1 + Math.min(1000, a.lines || 400)).map((l, i) => `${from + i}\t${l}`).join('\n'), 39_000)}`
      }
      if (a.do === 'read') return `${r.name}\n\n${clip(await toText(data, '', r.name), 39_000)}`
      const mime = MIME[r.name.split('.').pop()!.toLowerCase()] ?? 'application/octet-stream'
      const url = await keepShot(data, r.name, mime)
      hub.add({ kind: 'agent', text: '', files: [{ id: url.split('/').pop()!, name: r.name, mime, size: data.length, url }] })
      return `已经把 ${r.name} 发到对话里。`
    },
  },
  {
    ...base,
    name: 'pc_change',
    description: '改用户电脑上的文件：write 新建或重写文字文件；append 接着写；edit 只改其中一段（find 填原文，text 填改成什么，改代码和配置用它，不用整个重写）；mkdir 新建文件夹；copy 复制；move 移动或改名；trash 放进回收站。整理文件时把所有改动放在一次里，用户只要点头一次。不会覆盖已有的同名文件（write 除外）。',
    parameters: t.obj(
      {
        summary: t.str('一句话说明在做什么，例如「把下载里的发票按月份分好」'),
        changes: t.list(t.obj({ do: t.str('做什么', { enum: Object.keys(VERB) }), path: t.str('文件或文件夹'), to: t.str('copy、move 的目的地，写完整的新路径'), text: t.str('write、append 的内容；edit 时是改成什么'), find: t.str('edit 时：原来的那一段，照原样抄，要只有一处') }, ['do', 'path']), '1 到 200 项，按顺序做'),
      },
      ['summary', 'changes'],
    ),
    need: 'write',
    outside: false,
    label: (a) => a.summary,
    then: (a) => a.summary.replace(/[。.]$/, ''),
    stops: true,
    /** 每一批都问。一次能放两百项，点一下就够了，所以不提供「以后都允许」 */
    async approve(a, c) {
      if (hub.demo) return
      const list = (a.changes as Change[]).slice(0, 200)
      for (const x of list) if (['copy', 'move'].includes(x.do) && !x.to) throw new Friendly(`「${changeText(x)}」少了 to。`)
      const same = (p: string) => trim(p).toLowerCase().replace(/[\\/]+/g, '\\')
      /** 这一批里自己先放过去的，后面再写也是盖掉 */
      const made = new Set<string>()
      const over = new Set<string>()
      for (const x of list) {
        if (x.do === 'write' && (made.has(same(x.path)) || (await there(c, x.path).catch(quietly)))) over.add(x.path)
        if (x.do !== 'trash') made.add(same(x.to ?? x.path))
      }
      // 点头的时候会再算一次，以卡片上写的为准
      if (c.call.gate !== 'approve') c.call.keep = { over: [...over] }
      const card = changesCard(c, list, over)
      return { title: a.summary, rows: card.rows, body: card.body, confirm: OK(), done: a.summary, ...(card.danger ? { danger: true } : {}) }
    },
    run: (a, c) => (hub.demo ? DEMO : turn(c, async () => {
      const list = (a.changes as Change[]).slice(0, 200)
      const { over = [], from = 0 } = (c.call.keep ?? {}) as { over?: string[]; from?: number }
      for (const [i, x] of list.entries()) {
        if (i < from) continue
        try {
          // 你点头以后才冒出来的同名文件，不能悄悄盖掉
          if (x.do === 'write' && !over.includes(x.path) && (await there(c, x.path))) throw new Friendly(L('那里刚刚多了一个同名的文件，没有盖掉它。', 'A file with the same name just showed up there, so it wasn’t overwritten.'))
          await on(c, 'file', x, { ms: 60_000 })
        } catch (e) {
          if (e instanceof Friendly && e.code === 'fence' && isOpen() && !c.force) {
            const card = changesCard(c, list.slice(i), new Set(over))
            const ask = anyway(`${i ? L(`前 ${i} 项做好了。接下来：`, `The first ${i} are done. Next: `) : ''}${a.summary}`, e.message, card.body)
            return { ask: { ...ask, rows: [...ask.rows, ...card.rows] }, keep: { over, from: i } }
          }
          const m = c.signal.aborted ? L('你按了停。', 'You pressed Stop.') : (e as Error).message
          c.failed = i ? L(`做到第 ${i + 1} 项停了：${m}`, `Stopped at change ${i + 1}: ${m}`) : m
          return `${i ? `前 ${i} 项做好了。` : ''}第 ${i + 1} 项（${changeText(x)}）没做成：${m}后面的都没有做。${c.force && e instanceof Friendly && e.code === 'fence' ? ON_PC : ''}`
        }
      }
      return `${list.length} 项都做好了。`
    })),
  },
  {
    ...base,
    name: 'pc_run',
    description: '在用户的电脑上运行 PowerShell，在后台跑，不弹窗口，也不用动鼠标键盘。查系统信息、进程、磁盘、网络、文件夹大小，跑脚本、git、npm、编译、批量处理文件，都用它，比在窗口里点快得多。只看不改的直接就跑；会改动东西的，会自动弹卡片给用户点头。要跑很久的（服务、编译、下载）填 background，跑完会告诉你。不会弹出管理员权限。',
    parameters: t.obj({ command: t.str('命令全文，可以有好几行'), why: t.str('一句话告诉用户它做什么、会不会改动东西，12 个字以内最好'), cwd: t.str('在哪个文件夹里运行'), background: t.bool('放到后台接着跑，不等它跑完') }, ['command', 'why']),
    need: 'write',
    label: (a) => oneLine(a.why, room(24)),
    then: () => L('运行命令', 'run the command'),
    stops: true,
    async approve(a, c) {
      if (hub.demo) return
      if (itself(`${a.command}\n${a.cwd ?? ''}`)) throw forbidden(L('这条命令会碰到密钥、登录信息或者我自己的控制权。', 'This command touches keys, sign-ins or the controls of this assistant.'))
      const bad = never(a.command, a.cwd)
      if (bad && !c.force) throw blocked(L(`这条命令${bad}。`, `This command ${bad}.`))
      if (!hub.connector('pc')?.granted.includes('run')) throw new Friendly('用户没有打开「运行命令」。告诉用户可以在连接器页的「这台电脑」里打开。')
      const notes = warns(a.command)
      // 只看不改的不问。读的是哪里，由电脑那边再看一遍；老版本不会看，就还是问
      if (hub.prefs.mode !== 'ask' && !notes.length && !a.background && peeks(a.command) && (await on<{ ok?: boolean }>(c, 'quiet', { command: a.command, cwd: a.cwd }).catch(() => undefined))?.ok) return
      const often = notes.length || a.background ? undefined : daily(a.command)
      return {
        title: a.background ? L('在电脑后台运行这条命令？', 'Run this command in the background?') : L('在电脑上运行这条命令？', 'Run this command on the PC?'),
        rows: [...which(c), { label: L('它说是', 'What it’s for'), value: a.why }, ...notes.map((value) => ({ label: NOTE(), value })), ...(a.cwd ? [{ label: L('在哪里', 'Folder'), value: a.cwd }] : [])],
        body: a.command,
        confirm: L('运行', 'Run'),
        done: L('运行了命令', 'Ran the command'),
        ...(often ? { always: { key: `pc_run:${often}`, label: L(`以后都允许 ${often}`, `Always allow ${often}`) } } : {}),
        danger: true,
        ...(lasting(a.command) ? { grave: true } : {}),
      }
    },
    run: (a, c) => (hub.demo ? DEMO : turn(c, async () => {
      const r = await on<{ code?: number | null; out: string; cut?: boolean; id?: string; running?: boolean }>(c, 'run', { command: a.command, cwd: a.cwd, why: a.why, background: a.background }, { ms: 120_000 })
      const out = `${clip(r.out, 30_000) || '（没有输出）'}${r.cut ? '\n（输出太长，中间的没有了）' : ''}`
      if (r.running && r.id) {
        c.done = L('在后台跑着', 'Running in the background')
        mine.add(r.id)
        return `在后台跑着，编号 ${r.id}。跑完会告诉你，不用一直问；想看进度用 pc_task。开头的输出：\n${out}`
      }
      if (r.code) c.done = L(`运行了命令，它报错了（${r.code}）`, `Ran the command, it reported an error (${r.code})`)
      return `${r.code ? `退出码 ${r.code}\n` : ''}${out}`
    })),
  },
  {
    ...base,
    name: 'pc_code',
    description: '把一整件写代码的事交给用户电脑上装的 OpenCode：在一个项目文件夹里读代码、改很多文件、照你给的命令验证，没过就接着改。要动好几个文件、要来回改和验证的，用它；只改一两处的，自己用 pc_files 和 pc_change 更快。它在后台做，做完会告诉你。它看不到我们的对话，所以 task 要写全。',
    parameters: t.obj(
      {
        folder: t.str('项目文件夹的完整路径。要具体的项目，不能是整个桌面或文档'),
        task: t.str('要做什么，写给一个没看过这段对话的程序员：现在怎样、要改成怎样、有什么要求、相关的文件在哪里'),
        why: t.str('一句话告诉用户在做什么，12 个字以内'),
        check: t.str('验证用的命令，例如 npm test、cargo check。它只能运行这一条，一字不差。不需要验证就不填'),
      },
      ['folder', 'task', 'why'],
    ),
    need: 'write',
    label: (a) => oneLine(a.why, room(24)),
    then: () => L('写代码', 'write the code'),
    stops: true,
    async approve(a, c) {
      if (hub.demo) return
      if (!hub.connector('pc')?.granted.includes('run')) throw new Friendly('用户没有打开「运行命令」。告诉用户可以在连接器页的「这台电脑」里打开。')
      if (itself(`${a.check ?? ''}\n${a.folder}`)) throw forbidden(L('会碰到密钥、登录信息或者我自己的控制权。', 'It touches keys, sign-ins or the controls of this assistant.'))
      const bad = a.check && never(a.check, a.folder)
      if (bad && !c.force) throw blocked(L(`验证的命令${bad}。`, `The check command ${bad}.`))
      return {
        title: L('交给 OpenCode 改代码？', 'Hand the code to OpenCode?'),
        rows: [...which(c), { label: L('文件夹', 'Folder'), value: a.folder }, ...(a.check ? [{ label: L('会运行', 'Will run'), value: a.check }] : []), { label: NOTE(), value: L('它会直接改这个文件夹里的文件，代码会发给你接的 AI', 'It changes files in this folder directly, and the code goes to the AI you connected') }],
        body: a.task,
        confirm: L('开始', 'Start'),
        done: L('交给 OpenCode 了', 'Handed to OpenCode'),
        danger: true,
      }
    },
    run: (a, c) => (hub.demo ? DEMO : turn(c, async () => {
      const pass = lend()
      try {
        const r = await on<{ code?: number | null; out: string; id?: string; running?: boolean }>(c, 'code', { folder: a.folder, task: a.task, why: a.why, check: a.check, pass }, { ms: 60_000 })
        const out = clip(plain(r.out), 12_000) || '（没有输出）'
        if (r.running && r.id) {
          c.done = L('OpenCode 在后台做着', 'OpenCode is on it in the background')
          mine.add(r.id)
          lentTo.set(r.id, pass)
          return `OpenCode 在后台做着，编号 ${r.id}，做完会告诉你。现在先跟用户说一声就行，不要自己去改同一个文件夹；想看进度用 pc_task。`
        }
        takeBack(pass)
        if (r.code) c.done = L(`OpenCode 没做成（${r.code}）`, `OpenCode couldn’t finish it (${r.code})`)
        return `${r.code ? `没做成，退出码 ${r.code}\n` : '做完了。\n'}${out}`
      } catch (e) {
        takeBack(pass)
        throw e
      }
    })),
  },
  {
    ...base,
    name: 'pc_task',
    description: '看用户电脑上在后台跑着的命令：不填 id 列出全部；填 id 看它的输出；stop 停掉它。',
    parameters: t.obj({ id: t.str('编号'), stop: t.bool('停掉它') }),
    need: 'write',
    free: '只能看和停它自己开的命令',
    looks: true,
    label: (a) => (a.stop ? L('停掉后台的命令', 'Stop the background command') : L('看后台的命令', 'Check the background commands')),
    then: () => L('看后台的命令', 'check the background commands'),
    async run(a, c) {
      if (hub.demo) return DEMO
      const state = (x: Task) => `${x.what}：${x.running ? `跑了 ${x.seconds} 秒，还在跑` : `跑完了，退出码 ${x.code ?? '不知道'}`}`
      if (!a.id) {
        const { tasks } = await on<{ tasks: Task[] }>(c, 'task')
        return tasks.map((x) => `- ${x.id} ${state(x)}`).join('\n') || '后台没有命令在跑。'
      }
      if (a.stop) mine.delete(a.id), takeBack(lentTo.get(a.id) ?? ''), lentTo.delete(a.id)
      const x = await on<Task>(c, 'task', { id: a.id, stop: a.stop })
      return `${state(x)}\n${clip(plain(x.out), 20_000) || '（没有输出）'}`
    },
  },
]

/** 它放到后台的命令，跑完要说一声 */
const mine = new Set<string>()
/** 哪件写代码的事拿着哪个口令 */
const lentTo = new Map<string, string>()
const plain = (s = '') => s.replace(/\x1b\[[0-9;?]*[a-zA-Z]/g, '')
onDone.push((x) => {
  const pass = lentTo.get(x.id)
  if (pass) takeBack(pass), lentTo.delete(x.id)
  if (!mine.delete(x.id) || hub.demo) return
  hub.log({ kind: x.code ? 'error' : 'write', title: L(`后台命令跑完了：${x.what}`, `Background command finished: ${x.what}`), detail: x.code ? L(`退出码 ${x.code}`, `Exit code ${x.code}`) : undefined, connectorId: 'pc' })
  tell(`你放到后台的命令跑完了（${x.what}），用了 ${x.seconds} 秒，退出码 ${x.code ?? '不知道'}。用一两句话告诉用户结果；没成功就说原因。输出的最后一部分：\n${scrub(plain(x.out).slice(-6000)) || '（没有输出）'}`, { tainted: true, event: { label: L('后台命令', 'Background command'), connectorId: 'pc' } })
})

const MIME: Record<string, string> = { pdf: 'application/pdf', png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', txt: 'text/plain', md: 'text/markdown', csv: 'text/csv', json: 'application/json', docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation', zip: 'application/zip', mp3: 'audio/mpeg', mp4: 'video/mp4' }
