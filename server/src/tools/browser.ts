import { announce, resolve, showCard } from '../agent/engine.ts'
import { baseOf, fits, type Found, grantKey, grave, hunt, learnSender, places, shared, wholeSite } from '../agent/codes.ts'
import { eased, forbidden, hands, isOpen, ownCard, OWN_CARD } from '../agent/guard.ts'
import { onEnd, onRecover, onTyped } from '../agent/hooks.ts'
import { TERMS, covered, current, holding, stash } from '../agent/pass.ts'
import { ACTION, given, GONE, HINT, MONEY, personal, risky, weighty } from '../agent/risk.ts'
import { dropShot, keepShot } from '../agent/shots.ts'
import { doingText, room } from '../agent/wording.ts'
import { t, type Approval, type Args, type Ask, type Ctx, type Hold, type ToolDef } from '../agent/tool.ts'
import { browser, siteOf, type Step, type Target } from '../browser/index.ts'
import type { Gate } from '../browser/page.ts'
import { Friendly, hub, type Call } from '../hub.ts'
import { L } from '../lang.ts'
import type { BrowserBlock, CardAction, CardOf } from '../protocol.ts'
import { clip, MIN, oneLine, sleep } from '../util.ts'
import { openCheck, opened } from './web.ts'

type Card = CardOf<'browser'>
type Kind = BrowserBlock['kind']
const ask = (k: Kind) => L({ code: '填一下验证码', login: '登录一下', captcha: '过一下人机验证', confirm: '去确认一下', other: '这一步要你来' }, { code: 'Fill in the code', login: 'Sign in', captcha: 'Prove you’re human', confirm: 'Confirm it', other: 'This step needs you' })[k]
/** 同一句话要用好几次的 */
const DONE_ALREADY = () => new Friendly(L('这一步已经处理过了。', 'This step is already taken care of.'), 'late', 409)
const YOUR_OK = () => L('等你点头', 'Waiting for your approval')
const TASK = () => L('用浏览器办事', 'Working in the browser')

// ---------- 卡片 ----------
const card = () => (browser.itemId ? hub.cardOf(browser.itemId, 'browser') : undefined)
const patch = (p: Partial<Card>) => browser.itemId && hub.patchCard(browser.itemId, 'browser', p)
/** 等着这张卡片的那次调用 */
const waiter = (id = browser.itemId) => hub.db.calls.all().find((c) => c.itemId === id && c.state === 'waiting' && c.gate === 'custom')

function begin(title: string) {
  browser.itemId = showCard({ type: 'browser', title, site: '', url: '', status: 'working' })
}
/** 换一张小图，旧的删掉，不越攒越多 */
async function photo() {
  const id = browser.itemId
  // 刚建好的密钥就写在页面上。去连服务的时候，只拍登录那一页
  if (holding() || (current() && !/^https:\/\/accounts\.|login|sign-?in/i.test(browser.url))) return
  const data = await browser.shot()
  const old = card()?.shot
  if (!data || !id || browser.itemId !== id) return
  const { url } = here()
  patch({ shot: await keepShot(data), url, site: siteOf(url) })
  if (old) dropShot(old)
}
function doing(step: string) {
  patch({ step, url: browser.url, site: siteOf(browser.url) })
  hub.setRun({ state: 'tool', label: doingText(step) })
}

// ---------- 自己去拿验证码 ----------
/** 在等你的那一页。网页可能弹一个别的网站的小窗口出来，前面显示的不一定是它 */
const here = () => {
  const s = browser.spot(watch?.tab)
  return { url: s.url || browser.url || card()?.url || '', title: s.title }
}
/** 正在找。last 是找到了、但看不出是不是这个网站的 */
let hunting: { stop(): void; last?: Found } | undefined
/** 用过的不再用：不管对不对，同一个码填两次只会把账号锁住 */
const used = new Set<string>()
/** 给你认过、你没点的，下次登录别的网站不再拿出来问 */
const offered = new Set<string>()
function unseek() {
  hunting?.stop()
  hunting = undefined
}
/** 付钱、改密码的那一页，验证码等于签字，只能你自己填 */
const signing = (b: BrowserBlock) => grave([b.hint, here().title].join('\n')) || /\b3ds|\bacs\b|securecode|checkout|payment|\/pay\b|cashier|reset|recover/i.test(here().url)
/** 要验证码时，看看能不能替你拿 */
function withAuto(b: BrowserBlock): BrowserBlock {
  const site = siteOf(here().url)
  // 谁都能在上面放网页的地方（github.io 这种），不知道收码的是谁
  const from = b.kind === 'code' && !shared(site) && !signing(b) ? places() : ''
  if (!from) return b
  return { ...b, auto: { state: hub.allowed(grantKey(site)) ? 'looking' : 'ask', from } }
}
const auto = (p: Partial<NonNullable<BrowserBlock['auto']>>) => {
  const b = card()?.block
  if (b?.auto) patch({ block: { ...b, auto: { ...b.auto, ...p } } })
}
const SEEK = { every: 3000, wait: 4 * MIN, calm: 9000 }
/** 测试时改短 */
export const seekTimes = SEEK
async function seek() {
  unseek()
  const id = browser.itemId
  const site = siteOf(here().url)
  const start = Date.now()
  // 验证码可能在停下来之前就发出来了；早先别的登录留下的不要
  const h = hunt(start - 3 * MIN)
  let on = true
  let tries = 0
  let nagged = false
  const me = (hunting = { stop: () => ((on = false), h.close()) } as NonNullable<typeof hunting>)
  const mine = () => on && hunting === me && browser.itemId === id && card()?.block?.kind === 'code'
  /** 你按过停止、在说别的时，顶上的状态不归这张卡片管 */
  const show = () => {
    const c = waiter(id)
    if (c && !c.detached) hub.waitFor(id)
  }
  auto({ state: 'looking', text: undefined })
  show()
  let odd: Found | undefined
  while (mine() && Date.now() - start < SEEK.wait) {
    // 你正在里面点，不和你抢
    if (!sending && !going && !(browser.control === 'user' && browser.still < 5000)) {
      const got = (await h.look()).filter((f) => !used.has(f.key))
      if (!mine()) break
      const sure = got.find((f) => fits(f, site))
      if (sure?.grave) {
        // 说的是付款、改密码：不碰
        used.add(sure.key)
        const { auto: _, ...b } = card()!.block!
        patch({ block: { ...b, hint: L('这个验证码是付款或改账号用的，要你自己填', 'This code is for a payment or an account change, so you have to fill it in') } })
        show()
        announce(id!)
        break
      }
      if (sure && tries < 3) {
        tries++
        await fill(sure, site)
        continue
      }
      odd = got.find((f) => !f.grave && f.at > start - MIN && (f.key === me.last?.key || !offered.has(f.key)))
      // 先多等几秒，对得上的那个可能还在路上
      if (odd && me.last?.key !== odd.key && Date.now() - Math.max(odd.at, start) > SEEK.calm) {
        me.last = odd
        offered.add(odd.key)
        auto({ state: 'found', text: odd.shown })
        show()
        announce(id!)
      }
    }
    // 一分钟还没来，叫你一声，边等边找
    if (!nagged && !me.last && Date.now() - start > MIN && browser.control !== 'user') (nagged = true), announce(id!)
    await sleep(SEEK.every)
  }
  if (mine() && !me.last) {
    auto({ state: 'none' })
    show()
  }
  h.close()
  if (hunting === me && !me.last) hunting = undefined
}
/** 把找到的那个填进去。和你自己填走的是同一条路 */
async function fill(f: Found, site: string) {
  const b = card()?.block
  if (!b) return
  // 找的这一会儿里网页换到别处去了：这个码不是给现在这一页的
  if (siteOf(here().url) !== site || signing(b)) {
    unseek()
    return void patch({ block: withAuto({ ...b, auto: undefined, error: undefined }), site: siteOf(here().url), url: here().url })
  }
  used.add(f.key)
  if (hunting) hunting.last = undefined
  auto({ state: 'looking', text: undefined })
  hub.log({ kind: 'write', title: L(`把${f.via}里的验证码填进了 ${site}`, `Filled in the code from ${f.via} on ${site}`), detail: f.from, itemId: browser.itemId })
  await sendCode(f.code, site)
  // 没通过，又没有在继续找的：说一声，别一直显示「正在等」
  if (!hunting && card()?.block?.auto?.state === 'looking') auto({ state: 'none' })
}

// ---------- 被拦下 ----------
/** 只在本机看网页，每秒看一眼，不问 AI */
let watch: { timer: NodeJS.Timeout; clean: number; seen: boolean; tab: string; base: Set<string>; slow: number } | undefined
let sending = false
/** 弄好了，正在接着做 */
let going = false
const LOGIN = /(log|sign)[-_]?(in|on)\b|passport|\bauth|oauth|\bsso\b|challenge|\b2fa|\bmfa|verif|checkpoint/i
const words = async () => new Set((await browser.read().catch(() => '')).split('\n').slice(2, 400))

function unwatch() {
  clearInterval(watch?.timer)
  watch = undefined
  unseek()
}
async function watching(seen: boolean) {
  unwatch()
  const w = { clean: 0, seen, slow: 0, tab: browser.at, base: seen ? new Set<string>() : await words(), timer: setInterval(() => void check(), 900) }
  w.timer.unref()
  watch = w
}

/** 停下来等你。卡片挪到最下面，手机上也会响一声 */
async function stop(kind: Kind | 'user', what = '', g?: Gate): Promise<Hold> {
  if (kind === 'user') {
    patch({ status: 'user', step: undefined, block: undefined })
    return { hold: browser.itemId! }
  }
  await photo()
  await watching(!!g)
  const old = card()!
  const last = hub.db.items.last(1)[0]?.id === browser.itemId
  const next: Card = { ...old, url: here().url, site: siteOf(here().url), status: browser.control === 'user' ? 'user' : 'blocked', step: undefined, block: withAuto({ kind, title: what || ask(kind), ...(g?.hint ? { hint: g.hint } : {}), ...(g?.error ? { error: g.error } : {}) }) }
  if (last) patch(next)
  else {
    hub.remove(browser.itemId!)
    browser.itemId = hub.card(next).id
  }
  browser.hold = true
  browser.changed()
  // 说过以后都让它自己拿的，先去拿，拿不到再叫你
  if (next.block!.auto?.state === 'looking') void seek()
  else announce(browser.itemId!)
  again(browser.itemId!)
  return { hold: browser.itemId! }
}

/** 停下来的那一刻，二维码这些可能还没出来：过一会儿再拍两次 */
function again(id: string) {
  for (const ms of [2500, 8000]) setTimeout(() => browser.itemId === id && card()?.status === 'blocked' && browser.running && void photo().catch(() => {}), ms).unref()
}

let checking = false
async function check() {
  if (!watch || checking || sending || going || !browser.running) return
  const id = browser.itemId
  const b = card()?.block
  if (!b) return unwatch()
  if (b.kind === 'other') return
  checking = true
  try {
    const w = watch
    // 看的是要登录的那一页，你另外开一页去查邮件不算。登录用的小窗口弄完会自己关掉
    if (!browser.has(w.tab)) w.tab = browser.at
    const g = await browser.gate(w.tab)
    const mid = g ? '' : await browser.mid(b.kind === 'login', w.tab)
    // 看的这一会儿里，卡片可能已经处理掉了
    if (watch !== w || browser.itemId !== id || !card()?.block) return
    const turn = (b: BrowserBlock) => {
      const block = withAuto(b)
      patch({ block, url: here().url, site: siteOf(here().url) })
      hub.waitFor(id)
      if (block.auto?.state === 'looking') return void seek()
      unseek()
      // 你就在浏览器前面，不用再提醒
      if (browser.control !== 'user') announce(id!)
    }
    // 验证码框还在，只是又能再发一次了，或者你在改手机号：都还没弄好
    if (g && (!g.early || b.kind === 'login' || b.kind === 'code')) {
      Object.assign(w, { clean: 0, slow: 0, seen: true })
      const kind: Kind = g.early ? b.kind : g.kind
      if (kind !== b.kind && !(b.kind === 'confirm' && kind === 'login')) turn({ kind, title: ask(kind), ...(g.hint ? { hint: g.hint } : {}), ...(g.error ? { error: g.error } : {}) })
      else if (g.error && g.error !== b.error) patch({ block: { ...b, error: g.error } })
      return
    }
    // 密码对了，还要在手机上点一下
    if (mid === 'phone' && b.kind !== 'confirm') {
      Object.assign(w, { clean: 0, seen: true })
      return turn({ kind: 'confirm', title: L('在手机上点一下确认', 'Confirm it on your phone') })
    }
    const mine = browser.control === 'user'
    // 找回密码、打不开、还在转圈、问要不要信任这台设备：都不算弄好
    if (mid === 'phone' || mid === 'wait' || (mid === 'choose' && mine && browser.still < 15_000)) return void (w.clean = 0)
    if (mid !== 'slow') w.slow = 0
    else if (((w.slow ||= Date.now()), Date.now() - w.slow < 12_000)) return void (w.clean = 0)
    // 一开始就没认出登录框的，要整个页面都换了、你也停手了才算
    if (!w.seen) {
      if (browser.still < 4000 || browser.at !== w.tab) return
      const now = await words()
      const same = [...now].filter((x) => w.base.has(x)).length
      if (watch !== w || same > Math.min(now.size, w.base.size) * 0.3 || now.size < 2) return
    }
    // 你的手还没停，别把浏览器抢过来
    if (mine && browser.still < 1800) return
    if (++w.clean >= (LOGIN.test(browser.url) ? 8 : 2)) await go(b.kind === 'code' ? '用户填好了验证码。' : b.kind === 'login' ? '用户登录好了。' : '用户弄好了。')
  } catch (e) {
    console.error('[浏览器]', e)
  } finally {
    checking = false
  }
}

/** 弄好了，马上接着做 */
async function go(say: string) {
  if (going) return
  const c = waiter()
  const tab = watch?.tab
  unwatch()
  browser.hold = false
  going = true
  let text: string
  try {
    if (tab) await browser.show(tab)
    await browser.give(false)
    patch({ status: 'working', block: undefined })
    if (!c) return void patch({ status: 'done' })
    await browser.settle(5000)
    text = await browser.look(true)
    await photo()
  } catch (e) {
    text = '页面看不了：' + (e as Error).message
  } finally {
    going = false
  }
  // 这一会儿里可能已经不做了、清空了
  if (c && hub.db.calls.get(c.id)?.state === 'waiting') resolve(c, `${say}现在的页面：\n${text}`, true)
}

/** 浏览器关过（太久没人理、服务器重启）：等你来的时候再打开，停在原来那一页 */
export async function rouse() {
  const c = card()
  if (browser.running || !c?.block) return
  await browser.open(c.url)
  await watching(c.block.kind !== 'other' && c.block.kind !== 'confirm' && !!(await browser.gate()))
}

/** 换别的事了，旧的那张不等了 */
function leave(status: 'done' | 'stopped') {
  unwatch()
  browser.hold = false
  const s = card()?.status
  if (s === 'working' || s === 'blocked' || s === 'user') patch({ status, step: undefined, block: undefined })
  browser.itemId = undefined
  browser.changed()
}

browser.onTake = () => {
  if (card() && ['working', 'blocked'].includes(card()!.status)) patch({ status: 'user', step: undefined })
}
browser.onGive = () => {
  const c = card()
  if (c?.status !== 'user') return
  // 你操作的时候它已经做完了
  if (!waiter()) return hub.run.state === 'idle' ? leave('done') : void patch({ status: 'working' })
  // 还没登录好就还回来的，接着等
  if (c.block && c.block.kind !== 'other' && c.block.kind !== 'confirm') {
    patch({ status: 'blocked' })
    if (watch) watch.clean = 1
    return void check()
  }
  void go(c.block ? '用户弄好了。' : '用户刚才自己操作了浏览器，现在交还给你了。')
}
browser.onGone = (mine) => {
  const c = card()
  // 在等你的，你来的时候会再打开
  if (c?.block) return c.status === 'user' ? void patch({ status: 'blocked' }) : undefined
  const w = waiter()
  if (w) patch({ status: 'working' }), resolve(w, mine ? '用户把浏览器关了。这件事先放下，不要自己又打开。' : '浏览器关了。要接着做，就重新打开网页；登录可能要重来。')
  else if (c?.status === 'user') leave('done')
}

export async function browserAction(id: string, a: CardAction, c: Call | undefined): Promise<void> {
  const b = hub.cardOf(id, 'browser')!
  if (!b.block || !c || going) throw DONE_ALREADY()
  if (a.type === 'skip') {
    if (browser.itemId === id) {
      await browser.give(false)
      leave('stopped')
    } else hub.patchCard(id, 'browser', { status: 'stopped', block: undefined })
    return resolve(c, '用户说这件事先不做了。不要再弹，先放下。')
  }
  browser.itemId = id
  if (a.type === 'resume') {
    await rouse()
    return go('用户说弄好了。')
  }
  if (a.type === 'autocode') {
    if (b.block.kind !== 'code' || !b.block.auto) throw DONE_ALREADY()
    const site = siteOf(here().url || b.url)
    // 卡片上写的是哪个网站，你点的就是哪个
    if (b.site && site !== b.site) {
      patch({ block: withAuto({ ...b.block, auto: undefined }), site, url: here().url })
      throw new Friendly(L('网页刚刚换了一个网站，看一眼再点。', 'The page just moved to another site. Take a look before you click.'), 'late', 409)
    }
    if (a.always) hub.allow({ key: grantKey(site), label: L(`${baseOf(site)} 的验证码自己去拿`, `Get codes for ${baseOf(site)} by itself`) })
    // 你认出来就是它
    if (b.block.auto.state === 'found' && hunting?.last) {
      learnSender(hunting.last, site)
      return void fill(hunting.last, site)
    }
    void seek()
    return
  }
  if (a.type === 'code') {
    const code = String(a.code ?? '').replace(/[\s-]/g, '')
    if (!/^[\da-z]{3,12}$/i.test(code)) throw new Friendly(L('验证码不对，再看看。', 'That doesn’t look like the code. Check it again.'), 'code')
    void sendCode(code)
    return
  }
  throw new Friendly(L('这张卡片不能这样操作。', 'That doesn’t work on this card.'))
}
/** site：这个码是给哪个网站的。填之前网页换了地方就不填 */
async function sendCode(code: string, site = '') {
  if (sending) return
  sending = true
  patch({ block: { ...card()!.block!, sending: true, error: undefined } })
  let error = ''
  try {
    await rouse()
    if (watch) await browser.show(watch.tab)
    if (site && siteOf(browser.url) !== site) throw new Friendly(L('网页换到别的网站了，没有填。', 'The page moved to another site, so the code wasn’t filled in.'), 'network')
    let r = await browser.code(code)
    // 还在转圈，等网页说对不对
    for (const end = Date.now() + 15_000; r === 'gone' && Date.now() < end; await sleep(300)) {
      const g = await browser.gate()
      if (g?.kind === 'code') r = 'stay'
      else if (g || (await browser.mid(false)) !== 'slow') break
    }
    if (r === 'gone') {
      sending = false
      if (watch) watch.clean = 1
      return await check()
    }
    error = r === 'none' ? L('网页上没有填验证码的地方了，打开浏览器看看。', 'There’s nowhere to enter the code anymore. Open the browser and look.') : (await browser.gate())?.error || L('没有通过，看看验证码对不对。', 'It didn’t go through. Check the code.')
  } catch (e) {
    error = e instanceof Friendly && ['network', 'no_browser'].includes(e.code) ? e.message : L('没有填进去，再试一次，或者打开浏览器自己填。', 'It couldn’t be filled in. Try again, or open the browser and type it there.')
  } finally {
    sending = false
    // 自己拿的那个不对，或者你填错了：网站多半会再发一个，接着等
    const now = card()?.block
    if (now?.sending) patch({ block: { ...now, sending: undefined, ...(error ? { error } : {}) } })
  }
}
/** 从「验证码 482913」「G-482914」里拿出验证码。说的是别的话就返回空的 */
export function codeIn(text: string): string {
  const s = text.trim()
  if (s.length > 40) return ''
  const m = /(?<![\da-z])(\d(?:[ -]?\d){3,7}|(?=[a-z]*\d)(?=\d*[a-z])[a-z\d]{5,10})(?![\da-z])/i.exec(s)
  if (!m) return ''
  const rest = s.slice(0, m.index) + ' ' + s.slice(m.index + m[0].length)
  return /^(\s|[:：,，。.!！=「」"'-]|我的|短信|邮箱|手机|收到了?|验证码|校验码|动态码|安全码|码|是|为|来了|给你|填|这个|['’]s\b|\b(g|code|otp|the|my|is|sms|it|this|here|says|got|came|in|from|text|message|e-?mail|verification|security|login|sign-?in|passcode|pin)\b)*$/i.test(rest) && !(/手机|邮箱/.test(rest) && !/码/.test(rest)) && !(/text|message|mail|\bfrom\b|\bin\b|verification|security|login|sign/i.test(rest) && !/\b(code|otp|passcode|pin|sms)\b/i.test(rest)) ? m[0].replace(/[\s-]/g, '') : ''
}
/** 英文说的「你自己去邮箱看」「允许」「就用这个」 */
const SELF_EN = /^((ok(ay)?|yes|sure|go ahead)[,.!]* )?((you can |just )?(go )?(and )?(get|grab|read|check|find|take|look for|look in|look at|fill in|use) (it|them|the (code|email|text)|my (e-?mails?|gmail|inbox|mail|texts?|messages|sms|notifications))( (yourself|from|in|for me|there|out|my|the|e-?mails?|gmail|inbox|mail|texts?|messages|sms|notifications))*|get it yourself|allow( it)?|approved?|use (this|that)( one)?)[.!]*$/i
const DONE_EN = /^((ok(ay)?|yes|yep)[,.]? )?((it['’]?s |i['’]?m |i |i['’]?ve |that['’]?s )?(all )?(done|finished|logged in|signed in|in|through|confirmed( it)?|approved( it)?|scanned( it)?|filled( it)? in|passed)( now)?|ready)[.!]*$/i
const SELF = /^(好的?|可以|行|嗯|允许|同意)?[，, ]*((那?你|让它|帮我)?(自己|直接)?去?(我的)?(邮箱|邮件|短信|gmail|通知)?里?面?(拿|看|找|读|填|取|查)(一下|就行|就好|吧)*|允许|同意|用这个|就用这个)[。.!！~]*$/i
const DONE = /^(我)?(已经)?(都)?(登录|登陆|登|弄|搞|填|扫|确认|验证|点)?(好|完|过)(了|啦)[。.!！~～]*$|^(done|ok了)$/i
export const saysSelf = (s: string) => SELF.test(s.trim()) || SELF_EN.test(s.trim())
export const saysDone = (s: string) => DONE.test(s.trim()) || DONE_EN.test(s.trim())
/** 它最后一句是在问你 */
const asked = () => {
  const i = hub.db.items.last(20).findLast((i) => i.kind !== 'card')
  return i?.kind === 'agent' && (!!i.replies?.length || /[？?]/.test((i.text ?? '').slice(-30)))
}
// 直接在对话里打验证码也行：填进网页，不给 AI 看。说「好了」也不用再问一次 AI
onTyped.push((text) => {
  const b = card()?.block
  const c = waiter()
  if (!b || !c || going) return
  // 你已经在说别的了：它刚问你一个问题，你答的「20000」「好了」是在答它，不是验证码
  const other = !!c.detached && asked()
  const code = b.kind === 'code' && (!other || /码|code|otp|\bpin\b/i.test(text)) && codeIn(text)
  if (code) return void sendCode(code), L('验证码 ••••••', 'Code ••••••')
  if (other) return
  // 「你自己去邮箱看」「允许」：和点按钮一样
  if (b.kind === 'code' && b.auto && b.auto.state !== 'looking' && saysSelf(text)) return void browserAction(browser.itemId!, { type: 'autocode' }, c).catch(() => {}), text
  if (b.kind !== 'code' && saysDone(text)) return void browserAction(browser.itemId!, { type: 'resume' }, c).catch(() => {}), text
})
onEnd.push((why) => {
  if (why === 'halt') return trusted.clear(), wrote.clear(), leave('stopped')
  // 按了停止就不找了。卡片还在，想继续再点一次
  if (why === 'stop') {
    unseek()
    if (['looking', 'found'].includes(card()?.block?.auto?.state ?? '')) auto({ state: 'ask', text: undefined })
  }
  if (going) return
  if (card()?.status === 'working') {
    const c = card()!
    if (c.url) hub.log({ kind: 'write', title: L(`用浏览器：${c.title}`, `In the browser: ${c.title}`), detail: c.site, itemId: browser.itemId })
    leave(why === 'stop' ? 'stopped' : 'done')
  }
})
onRecover.push(() => {
  for (const c of hub.db.calls.all()) {
    const b = c.itemId && hub.cardOf(c.itemId, 'browser')
    if (!b || c.state !== 'waiting') continue
    browser.itemId = c.itemId
    if (b.block) hub.patchCard(c.itemId!, 'browser', { status: 'blocked', block: { ...b.block, sending: undefined, ...(b.block.auto ? { auto: { state: 'ask', from: b.block.auto.from } } : {}) } })
    else resolve(c, `浏览器重启过，登录状态还在。要接着做，就重新打开 ${b.url}`)
  }
  for (const i of hub.db.items.last(300)) if (i.card?.type === 'browser' && i.id !== browser.itemId && !['done', 'stopped'].includes(i.card.status)) hub.patchCard(i.id, 'browser', { status: 'stopped', step: undefined, block: undefined })
  if (card() && !card()!.block) leave('stopped')
})

// ---------- 要你点头的 ----------
/** 你同意过在这些网站上填写内容 */
const trusted = new Set<string>()
/** 在每个网站上一共写了什么。拆成几次写，合起来也要看 */
const wrote = new Map<string, string>()
/** 在这个网站上填写内容，同意过一次就都算 */
const fillKey = (site: string) => 'fill:' + wholeSite(site)
const named = (site: string) => {
  const name = site.split('.').slice(-2)[0] ?? site
  const said = hub.db.messages.all().flatMap((m) => (m.msg.role === 'user' && !m.msg.hidden && !m.tainted ? [m.msg.content.toLowerCase()] : [])).join('\n')
  return trusted.has(site) || hub.allowed(fillKey(site)) || said.includes(site) || (name.length > 3 && said.includes(name))
}
const isEnter = (s: Step) => s.do === 'press' && /^(enter|return)$/i.test(s.text ?? 'Enter')
const oneKey = (s: Step) => s.do === 'press' && s.text?.length === 1
/** 会按到东西的一步，看清楚真正按到的是什么 */
const presses = (s: Step) => s.do === 'click' || (s.do === 'type' && s.enter) || isEnter(s) || (s.do === 'press' && /^( |space)$/i.test(s.text ?? ''))
interface Keep extends Record<string, unknown> {
  /** 做到第几步 */
  i: number
  /** 当时是哪一页、按钮和写好的内容是什么样 */
  place: string
  print: string
  /** 写好了还没发的那个输入框 */
  draft?: string
  fill?: boolean
  /** 到了一个新网站，问能不能看 */
  site?: boolean
  /** 按钮只写着「确定」，是看旁边的话才问的：旁边的话也不能变 */
  near?: boolean
}
const printOf = (a?: Target, near = false) => JSON.stringify([a?.name, a?.draft?.value, a?.filled, ...(near ? [a?.around] : [])])
const total = async () => {
  const sum = (await browser.read('合计 总计 总价 应付 实付 total amount ยอดรวม').catch(() => '')).split('\n').find((l) => /\d/.test(l) && /合计|总计|总价|应付|实付|total|amount|ยอดรวม/i.test(l))
  return sum ? oneLine(sum.replace(/\[\w+ ([^\]]*)\]/g, '$1'), 120) : ''
}

/** 只有图标、没写字的按钮，代码里叫这些的 */
const HEAVY = /pay(?!load)|buy|purchase|checkout|delete|trash/i
/** 这一步要不要先问你。每一步都在做之前看，看的是网页上现在真正会按到的东西 */
async function judge(s: Step, rest: Step[], c: Ctx): Promise<{ hands: string } | { ask: Approval; print: string; draft?: string; fill?: boolean; near?: boolean } | undefined> {
  const site = siteOf(browser.url)
  const where = { label: L('网站', 'Site'), value: site }
  if (s.do === 'type' || oneKey(s)) {
    const text = (wrote.get(site) ?? '') + (s.do === 'type' ? '\n' : '') + (s.text ?? '')
    if (c.outside && s.text && personal(text) && !named(site) && !(s.do === 'type' && given(s.text))) {
      const all = await Promise.all(rest.filter((x) => x.do === 'type' && x.text).map(async (x) => ({ label: oneLine((await browser.info1(x.ref ?? '').catch(() => undefined))?.name || L('内容', 'Text'), room(12)), value: oneLine(x.text!, 200) })))
      return { ask: { title: L(`在 ${site} 填写这些？`, `Fill this in on ${site}?`), rows: [where, ...(s.do === 'type' ? all : [{ label: L('内容', 'Text'), value: oneLine(text, 200) }])], confirm: L('可以', 'Approve'), done: L(`在 ${site} 填好了`, `Filled in on ${site}`), grant: { key: fillKey(site), label: L(`在 ${wholeSite(site)} 填写内容`, `Fill in forms on ${wholeSite(site)}`) } }, print: '', fill: true }
    }
  }
  if (!presses(s)) return
  let a: Target | undefined
  let lost = false
  try {
    a = await browser.aim(s.do === 'press' ? undefined : s.ref, s.do === 'type' || isEnter(s))
  } catch (e) {
    // 编号不对、网页卡住：做的时候会说清楚。其他看不出来的，问一声
    if (e instanceof Friendly) return
    lost = true
  }
  if (!a && !lost && !s.ok) return
  const n = a?.name.trim() ?? ''
  if (ownCard(n, `${site} ${browser.title}`, a?.around ?? '')) throw forbidden(OWN_CARD())
  const own = a && a.kind !== 'field' && hands(n, a.around, a.real)
  if (own && !isOpen()) return { hands: own }
  const text = s.do === 'type' && a?.chat ? s.text : a?.draft?.value
  let press = ''
  let body: string | undefined
  let asks = ''
  if (a?.kind === 'field' && a.chat) text && ((press = SEND()), (body = text))
  else if (!a || a.kind !== 'field' || n || a.hint) {
    const r = n ? risky(n, a!.around, a!.real, !!a!.draft) : undefined
    if (r) (press = n), (asks = r.asks)
    else if (a && ACTION.test(a.hint)) press = n || L('提交', 'Submit')
    else if (!n && a?.kind === 'button' && (a.draft || HINT.test(a.hint))) press = a.draft ? SEND() : L('没写名字的按钮', 'a button with no name')
    else if (s.ok || lost) press = n || (s.ok ? L('确定', 'OK') : HERE())
    if (press && text && !MONEY.test(press) && !GONE.test(press + asks)) body = text
  }
  // 选了 No rejection：本来要你自己点的，它来点，点之前问你一次
  if (own && !press) press = n || HERE()
  if (!press) return
  const sum = MONEY.test(press + asks) ? await total() : ''
  const rows = [where, ...(a?.filled ?? []).map((f) => ({ label: f.label, value: f.value })), ...(body === undefined && a?.draft ? [{ label: a.draft.label, value: oneLine(a.draft.value, 200) }] : []), ...(s.do === 'type' && s.text && body === undefined ? [{ label: L('填写', 'Fill in'), value: oneLine(s.text, 200) }] : []), ...(asks ? [{ label: L('网页在问', 'The page asks'), value: oneLine(asks, 160) }] : []), ...(sum ? [{ label: L('网页上写的', 'On the page'), value: sum }] : []), ...(own ? [...(asks || !a?.around ? [] : [{ label: L('网页上写着', 'The page says'), value: oneLine(a.around, 200) }]), { label: L('注意', 'Note'), value: own }] : [])]
  const short = oneLine(press, room(16))
  const send = body !== undefined
  return {
    ask: { title: send ? L('发出去？', 'Send this?') : L(`点「${short}」？`, `Click “${short}”?`), rows, ...(send ? { body, editable: true } : {}), confirm: short.length <= L(6, 16) ? short : L('可以点', 'Click it'), done: send ? L('发出去了', 'Sent') : L(`点了「${short}」`, `Clicked “${short}”`), ...(send ? {} : { danger: true }), ...(own || weighty(press, a?.around ?? '', asks) || (a && (ACTION.test(a.hint) || (!n && HEAVY.test(a.hint)))) ? { grave: true } : {}) },
    print: printOf(a, !!asks || !!own) + sum,
    ...(asks || own ? { near: true } : {}),
    ...(send && a?.draft && s.do !== 'type' ? { draft: a.draft.ref } : {}),
  }
}
const SEND = () => L('发送', 'Send')
const HERE = () => L('这里', 'this spot')
/** 你点头的时候，还是当时那一页、那个按钮吗。中间可能去过别的网页，编号会指到别的东西上 */
async function same(k: Keep, s: Step): Promise<boolean> {
  if (!browser.running || browser.place !== k.place) return false
  if (k.fill) return true
  const a = await browser.aim(s.do === 'press' ? undefined : s.ref, s.do === 'type' || isEnter(s)).catch(() => undefined)
  const print = printOf(a, k.near)
  return k.print.startsWith(print) && (k.print === print || k.print === print + (await total()))
}
const live = (c: Ctx) => {
  if (c.signal.aborted) throw new Error('stopped')
}
/** 按了停止就不等了，那一步自己会很快停下 */
function or<T>(signal: AbortSignal, p: Promise<T>): Promise<T> {
  p.catch(() => {})
  return Promise.race([p, new Promise<never>((_, no) => (signal.aborted ? no(signal.reason) : signal.addEventListener('abort', () => no(signal.reason), { once: true })))])
}

// ---------- 工具 ----------
/** 每次动手之前：没有卡片就弹一张；你正在操作就等着；旧的事还在等你，就不等了 */
function ready(c: Ctx, title = TASK()): Hold | undefined {
  const old = waiter()
  if (old && old.id !== c.call.id) {
    leave('stopped')
    // 它已经换了别的事，说一声就行，不用再问一次 AI
    old.state = 'done'
    old.result = '还没弄好就去做别的了，这件事放下了。'
    if (old.told) hub.db.calls.delete(old.id)
    else hub.db.calls.put(old)
  }
  if (!card() || ['done', 'stopped'].includes(card()!.status)) begin(title)
  if (browser.control !== 'user') return
  patch({ status: 'user', step: undefined })
  return { hold: browser.itemId! }
}
/** 停在 Google 的登录页上 */
export const noGoogle = (url = browser.url) => /^https:\/\/accounts\.google\.com\/(v\d+\/|signin|servicelogin|interactivelogin|accountchooser|o\/oauth2|gsi\/)/i.test(url)
const NO_GOOGLE = () => `Google 不让在你自己的浏览器里登录，只会说「此浏览器或应用可能不安全」，再试也一样。不要请用户在这里登录。
网站还有别的登录方式（邮箱、手机号）就用别的。一定要用 Google 账号的，改用 pc_open 在用户电脑平常用的浏览器里做，那里多半已经登录着。
用户说过要在云端做、不要动电脑的，先用一句话说明为什么这里不行，再给两个建议回答：${L('「那就用我电脑的」「给我网址，我自己弄」', '「Use my PC then」「Give me the link」')}。`
async function after(c: Ctx): Promise<string | Hold> {
  if (browser.control === 'user') return stop('user')
  const g = await browser.gate()
  live(c)
  if (g && !g.early && g.kind !== 'login') return stop(g.kind, '', g)
  // 先看内容再拍：页面上有刚建好的密钥就不拍
  const text = stash(await browser.look())
  await photo()
  const tip = noGoogle() ? `\n\n（${NO_GOOGLE()}）` : g?.kind === 'login' ? '\n\n（这一页要登录。必须登录才能继续时，用 browser_ask，kind 填 login。）' : g ? '\n\n（验证码由用户填。先填好前面的，再点获取验证码，就会自动去问用户。）' : ''
  return text + tip
}
/** 你按了停止就马上停，不用等网页 */
const stoppable =
  (run: (a: Args, c: Ctx) => Promise<string | Hold | Ask>): ToolDef['run'] =>
  (a, c) =>
    hub.demo ? DEMO : or(c.signal, run(a, c))
const DEMO = '演示模式没有真的浏览器。告诉用户：退出演示模式就能用。'
const label = async (s: Step) => {
  const i = s.ref ? await browser.info1(s.ref).catch(() => undefined) : undefined
  const n = i?.name ? L(`「${oneLine(i.name, 16)}」`, ` “${oneLine(i.name, 32)}”`) : ''
  return {
    i,
    text: L(
      { click: `点${n || '一下'}`, type: `填${n || '写'}`, select: `选「${s.text ?? ''}」`, press: `按 ${s.text ?? 'Enter'}`, scroll: '往下看', back: '退回上一页', wait: '等网页', tab: '换标签页', close_tab: '关标签页' },
      { click: `Click${n || ' the page'}`, type: `Fill in${n || ' a field'}`, select: `Choose “${s.text ?? ''}”`, press: `Press ${s.text ?? 'Enter'}`, scroll: 'Scroll the page', back: 'Go back a page', wait: 'Wait for the page', tab: 'Switch tabs', close_tab: 'Close the tab' },
    )[s.do],
  }
}

export const browserTools: ToolDef[] = [
  {
    name: 'browser_open',
    description:
      '在你自己的浏览器里打开网页，像人一样点击、填表、查要登录才看得到的内容。没有接口的服务（网页版 Telegram、订票、购物、政府网站……）都能这样办。只是读一篇文章或搜资料，用 web_read、web_search，更快。登录过的网站会一直记住。返回页面内容：方括号里开头的是编号，[12 登录] 的编号是 12。',
    parameters: t.obj({ url: t.str('网址'), goal: t.str('在办什么，10 个字以内，给用户看，例如「查去清迈的火车」'), new_tab: t.bool('在新标签页打开，默认不用'), where: t.str('服务器和用户的电脑不是同一台时，开在哪里：cloud 云端（默认）；pc 用户的电脑，适合只认用户所在地网络的网站。用户自己选定了地方时按用户选的', { enum: ['cloud', 'pc'] }) }, ['url', 'goal']),
    kind: 'write',
    outside: true,
    approve: (a, c) => (hub.demo ? undefined : openCheck(a.url, c)),
    looks: true,
    run: stoppable(async (a, c) => {
      const wait = ready(c, a.goal)
      if (wait) return wait
      patch({ title: a.goal })
      patch({ site: siteOf(a.url), url: a.url })
      doing(L('打开网页', 'Open the page'))
      await browser.open(a.url, !!a.new_tab, a.where)
      if (!c.side) opened.add(a.url)
      return after(c)
    }),
  },
  {
    name: 'browser_act',
    stops: true,
    description:
      '在打开的网页上动手。能一次想好的几步放在一起（填完几个框再点搜索），返回之后的页面，变化不大时只说变化。密码、验证码、银行卡号不用你填：碰到时会自动请用户填，填完自动接着做。付款、下单、发送、删除会先弹卡片问用户，你直接做就行。',
    parameters: t.obj(
      {
        steps: t.list(
          t.obj(
            {
              do: t.str('click 点；type 填写（会先清空）；select 选下拉框；press 按键；scroll 往下翻，text 填 up 就往上；back 后退；wait 等几秒或等某段文字出现；tab 换到第几个标签页；close_tab 关标签页', { enum: ['click', 'type', 'select', 'press', 'scroll', 'back', 'wait', 'tab', 'close_tab'] }),
              ref: t.str('编号'),
              text: t.str('要填的文字、要选的那一项、按键名（Enter、Escape、ArrowDown……）、秒数或等的文字'),
              enter: t.bool('填完按回车'),
              ok: t.bool('点了以后网页会弹出「确定吗」，替用户点确定'),
            },
            ['do'],
          ),
          '1 到 10 步，按顺序做。换页以后的编号还不知道，等看到新页面再做下一步',
        ),
      },
      ['steps'],
    ),
    kind: 'write',
    free: '每一步动手前都看着网页判断，见 judge',
    /** 选了「每次都问」：动手前把这几步都列出来。里面有付款、发送的，到那一步还会再问 */
    async approve(a) {
      if (hub.demo || hub.prefs.mode !== 'ask' || !browser.running || covered(browser.url)) return
      const steps = (a.steps as Step[]).slice(0, 10)
      const list = await Promise.all(steps.map(async (s) => (await label(s)).text + (s.do === 'type' ? `${L('：', ': ')}${s.text ?? ''}${s.enter ? L('，再按回车', ', then press Enter') : ''}` : '')))
      if (steps.every((s) => ['scroll', 'wait', 'tab', 'back', 'close_tab'].includes(s.do))) return
      return { title: L(`在 ${siteOf(browser.url)} 上操作？`, `Do this on ${siteOf(browser.url)}?`), rows: [], body: list.map((x, i) => `${i + 1}. ${x}`).join('\n'), confirm: L('可以', 'Approve'), done: L(`在 ${siteOf(browser.url)} 上操作了`, `Done on ${siteOf(browser.url)}`) }
    },
    looks: true,
    outside: true,
    can() {
      if (browser.control === 'user') throw new Friendly(L('你正在操作浏览器。先交还给它，再点同意。', 'You’re using the browser right now. Hand it back first, then approve.'), 'control', 409)
    },
    run: stoppable(async (a, c) => {
      const steps = (a.steps as Step[]).slice(0, 10)
      const keep = c.call.gate === 'approve' ? (c.call.keep as Keep | undefined) : undefined
      if (keep) {
        const busy = waiter()
        if (browser.control === 'user' || (busy && busy.id !== c.call.id)) throw new Friendly(L('浏览器正在忙别的，没有点。', 'The browser is busy with something else, so nothing was clicked.'), 'busy')
        if (!keep.site && !(await same(keep, steps[keep.i]!))) throw new Friendly(L('页面已经变了，没有点。要做就重新来一次。', 'The page has changed, so nothing was clicked. Start over if you still want it.'), 'changed')
        if (keep.fill) trusted.add(siteOf(browser.url))
      }
      const wait = ready(c, oneLine(browser.title || siteOf(browser.url) || TASK(), room(24)))
      if (wait) return wait
      browser.hold = false
      for (let i = keep?.i ?? 0; i < steps.length; i++) {
        const s = steps[i]!
        /** 你刚点过头的就是这一步 */
        const yes = keep?.i === i && !keep.fill && !keep.site
        live(c)
        if (browser.control === 'user') return stop('user')
        const { i: info, text } = await label(s)
        const secret = s.do === 'type' ? info?.secret : oneKey(s) ? (await browser.aim(undefined, false).catch(() => undefined))?.secret : ''
        live(c)
        if (secret) return stop(secret === 'password' ? 'login' : secret === 'code' ? 'code' : 'other', secret === 'card' ? L('填一下银行卡信息', 'Fill in your card details') : '', secret === 'card' ? undefined : await browser.gate())
        if (current() && s.do !== 'type' && TERMS.test(info?.name ?? '')) return stop('other', L('看一下条款，同意就勾上', 'Read the terms and tick the box if you agree'))
        let q = yes ? undefined : await judge(s, steps.slice(i), c)
        // 「能不能在这里填」不用问你，也只是这一问不用：按下去的是什么还要再看
        if (q && 'ask' in q && q.fill && (eased(q.ask) || covered(browser.url, q.ask))) {
          trusted.add(siteOf(browser.url))
          q = await judge(s, steps.slice(i), c)
        }
        if (q && 'hands' in q) return stop('other', q.hands)
        if (q && !eased(q.ask) && !covered(browser.url, q.ask, q.ask.body)) {
          await photo()
          live(c)
          patch({ step: YOUR_OK() })
          // 填好的表单还在这一页上，等你点头的时候不能关
          browser.hold = true
          return { ask: q.ask, keep: { i, place: browser.place, print: q.print, draft: q.draft, fill: q.fill, near: q.near } satisfies Keep }
        }
        doing(text)
        // 你在卡片里改过的正文
        const mine = yes ? c.body : undefined
        try {
          if (mine !== undefined && keep!.draft) await browser.step({ do: 'type', ref: keep!.draft, text: mine })
          await browser.step(mine !== undefined && s.do === 'type' ? { ...s, text: mine } : s, c.signal)
          if (s.do === 'type' || oneKey(s)) wrote.set(siteOf(browser.url), `${wrote.get(siteOf(browser.url)) ?? ''}${s.do === 'type' ? '\n' : ''}${s.text ?? ''}`.slice(-2000))
        } catch (e) {
          if (!(e instanceof Friendly)) throw e
          if (yes) c.failed = e.message
          await photo()
          return `${i ? `前 ${i} 步做了，` : ''}第 ${i + 1} 步没做成：${e.message}\n\n${await browser.look()}`
        }
        // 选了「每次都问」：点一下到了别的网站，先问能不能看
        const to = hub.prefs.mode === 'ask' && /^https?:/.test(browser.url) ? openCheck(browser.url, c) : undefined
        if (to) {
          live(c)
          patch({ step: YOUR_OK() })
          return { ask: to, keep: { i: i + 1, place: browser.place, print: '', site: true } satisfies Keep }
        }
        // 半路跳出验证码，后面的步骤就不对了
        if (i < steps.length - 1) {
          const g = await browser.gate()
          live(c)
          if (g && !g.early && g.kind !== 'login' && g.kind !== 'code') return stop(g.kind, '', g)
        }
      }
      return after(c)
    }),
  },
  {
    name: 'browser_read',
    description: '看打开的网页上更多的内容：不填 find 就是整页文字，填了就只要含有这些词的地方（省得多）。要给用户能点开的链接，links 填 true，会列出名字和网址。',
    parameters: t.obj({ find: t.str('要找的词，几个词用空格隔开'), links: t.bool('只要链接') }),
    kind: 'write',
    free: '只看，不动网页',
    looks: true,
    outside: true,
    run: stoppable(async (a) => (a.links ? browser.links(a.find) : browser.read(a.find))),
  },
  {
    name: 'browser_ask',
    description: '网页上有一步只有用户能做时用：登录、在手机上点确认、扫码、过人机验证。会停下来请用户做，做完自动接着，结果里有新的页面。调用前不用先说话。',
    parameters: t.obj({ kind: t.str('login 登录；confirm 在别的设备上确认或扫码；captcha 人机验证；other 其他', { enum: ['login', 'confirm', 'captcha', 'other'] }), what: t.str('要用户做什么，12 个字以内，例如「登录 Telegram」「扫码登录」') }, ['kind', 'what']),
    kind: 'write',
    free: '只是请你来做',
    looks: true,
    outside: true,
    run: stoppable(async (a, c) => {
      if (!browser.running) throw new Friendly('浏览器还没打开。先用 browser_open 打开网页。')
      const what = L(clip(a.what, 24), oneLine(a.what, 48))
      const wait = ready(c, what)
      if (wait) return wait
      if (noGoogle()) return NO_GOOGLE()
      const g = a.kind === 'other' || a.kind === 'confirm' ? undefined : await browser.gate()
      live(c)
      return stop(g && !g.early ? (g.kind as Kind) : a.kind, what, g)
    }),
  },
]
