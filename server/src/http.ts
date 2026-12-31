import { randomInt, timingSafeEqual, createHash, randomBytes } from 'node:crypto'
import { createReadStream } from 'node:fs'
import { stat, writeFile } from 'node:fs/promises'
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http'
import { networkInterfaces } from 'node:os'
import { join } from 'node:path'
import type { Duplex } from 'node:stream'
import QRCode from 'qrcode'
import { WebSocketServer } from 'ws'
import { clearAvatar, setAvatar } from './agent/avatar.ts'
import { cardAction, halt, recover, retry, say, stop } from './agent/engine.ts'
import { ai, type AiInput } from './ai/index.ts'
import { browser, type LiveEvent } from './browser/index.ts'
import { FILES, PORT, PUBLIC_URL, TOKEN, VERSION } from './config.ts'
import * as connectors from './connectors/index.ts'
import { lent } from './ai/lend.ts'
import { tools as lentTools } from './ai/account.ts'
import { farUpgrade } from './browser/far.ts'
import { finished, jobs, piped, result } from './pc.ts'
import { takeNotices } from './notices.ts'
import { smsAddress, smsTake } from './connectors/sms.ts'
import { drop, learn, save, type Draft } from './agent/library.ts'
import { allMade, appAt, drop as dropMade, inner, INNER_CSP, outer, saveData, textOf } from './agent/made.ts'
import { forget, ideas, more, use } from './ideas.ts'
import { phoneStatus, phoneUpgrade } from './connectors/phone.ts'
import { getMeta, setMeta } from './db.ts'
import { Friendly, hub, publicGoal, publicReminder, uid, type StoredReminder } from './hub.ts'
import { MODES } from './agent/guard.ts'
import type { CardAction, ConnectRequest, Device, FileRef, Mode } from './protocol.ts'
import { rouse } from './tools/browser.ts'
import { find } from './agent/history.ts'
import { dropShots } from './agent/shots.ts'
import { edit, remove } from './agent/goals.ts'
import { editMemory, memoryText, selfFiles, setSoul } from './agent/self.ts'
import { changeReminder, moveZone } from './tools/reminders.ts'
import { pickPrefs, sample, voices } from './voice/voices.ts'
import { voiceUpgrade } from './voice/index.ts'
import { dateText, isPicture, sniff, wall } from './util.ts'
import { L, lang } from './lang.ts'

// ---------- 身份 ----------
const hash = (s: string) => createHash('sha256').update(s).digest('hex')
interface Paired {
  hash: string
  name: string
  at: number
}
/** 只存令牌的指纹，数据库泄露了也不能直接拿来用 */
const devices = () => getMeta<Paired[]>('devices', [])
const MAIN = hash(TOKEN)
const whose = (req: IncomingMessage) => {
  const t = /^Bearer (.+)$/.exec(req.headers.authorization ?? '')?.[1]
  return t && hash(t)
}
function authed(req: IncomingMessage): boolean {
  const mine = whose(req)
  if (!mine) return false
  const h = Buffer.from(mine)
  return [MAIN, ...devices().map((d) => d.hash)].map((x) => timingSafeEqual(h, Buffer.from(x))).some(Boolean)
}

/** 配对码：10 分钟有效，只能用一次，输错 5 次作废 */
let pair: { code: string; until: number; tries: number } | undefined
export function pairCode(): string {
  if (!pair || pair.until < Date.now() + 60_000) pair = { code: String(randomInt(0, 1_000_000)).padStart(6, '0'), until: Date.now() + 10 * 60_000, tries: 0 }
  return pair.code
}
function tryPair(code: unknown, device: unknown): string {
  if (!pair || pair.until < Date.now()) throw new Friendly(L('配对码过期了。在电脑上刷新配对页，用新的码。', 'This pairing code has expired. Refresh the pairing page on the PC and use the new one.'), 'code', 403)
  if (String(code ?? '').replace(/\D/g, '') !== pair.code) {
    if (++pair.tries >= 5) pair = undefined
    throw new Friendly(L('配对码不对。', 'This pairing code is not right.'), 'code', 403)
  }
  pair = undefined
  const token = randomBytes(32).toString('base64url')
  setMeta('devices', [...devices(), { hash: hash(token), name: String(device ?? L('手机', 'Phone')).slice(0, 60), at: Date.now() }].slice(-20))
  return token
}

/** 取消配对：令牌马上失效，开着的连接也断开 */
const streams = new Set<{ who?: string; res: { destroy(): unknown } }>()
/** 取消配对时要一起断开的 */
function track(req: IncomingMessage, res: { destroy(): unknown; on(e: 'close', f: () => void): unknown }) {
  const s = { who: whose(req), res }
  streams.add(s)
  res.on('close', () => streams.delete(s))
}
function pairing() {
  const code = pairCode()
  const url = lanUrl()
  return { url, code, link: `agent://pair?${new URLSearchParams({ url, code })}` }
}
function unpair(id: string) {
  const d = devices().find((d) => d.hash.startsWith(id))
  if (!d || id.length < 12) throw new Friendly(L('这台设备已经取消了。', 'This device was already removed.'), 'gone', 404)
  setMeta('devices', devices().filter((x) => x !== d && x.hash !== d.hash))
  for (const s of streams) if (s.who === d.hash) s.res.destroy()
}

// ---------- 读请求 ----------
async function body(req: IncomingMessage, max = 1_000_000): Promise<Buffer> {
  const parts: Buffer[] = []
  let n = 0
  for await (const c of req as AsyncIterable<Buffer>) {
    n += c.length
    // 超了也先读完再回答，不然手机那边只会看到「网络断开」，不知道是文件太大
    if (n <= max) parts.push(c)
    else if (n > 200_000_000) req.destroy()
  }
  if (n > max) throw new Friendly(L(`太大了，最多 ${Math.round(max / 1_000_000)} MB。`, `Too large. The limit is ${Math.round(max / 1_000_000)} MB.`), 'too_big', 413)
  return Buffer.concat(parts)
}
async function json<T = Record<string, any>>(req: IncomingMessage): Promise<T> {
  const b = await body(req)
  if (!b.length) return {} as T
  try {
    const v = JSON.parse(b.toString('utf8'))
    if (v && typeof v === 'object' && !Array.isArray(v)) return v as T
  } catch {}
  throw new Friendly(L('请求的格式不对。', 'The request has the wrong format.'))
}
const text = (v: unknown, name: string, max = 20_000): string => {
  if (typeof v !== 'string' || !v.trim()) throw new Friendly(L(`少了${name}。`, `The ${name} is missing.`))
  if (v.length > max) throw new Friendly(L(`${name}太长了。`, `The ${name} is too long.`))
  return v
}

const loopback = (req: IncomingMessage) => /^(::1|::ffff:127\.|127\.)/.test(req.socket.remoteAddress ?? '')
/** 不是经过反向代理来的。Nginx 默认什么头都不加，所以配了公网地址时一律不信「本机」 */
const direct = (req: IncomingMessage) => loopback(req) && !PUBLIC_URL && !['x-forwarded-for', 'x-real-ip', 'x-forwarded-host', 'x-forwarded-proto', 'forwarded', 'via'].some((h) => req.headers[h])
/** 真的是坐在服务器这台电脑前打开的，也不是被别的网页引过来的 */
const atHome = (req: IncomingMessage) => direct(req) && /^(localhost|127\.0\.0\.1|\[::1\])(:\d+)?$/.test(req.headers.host ?? '')
const origin = (req: IncomingMessage) => PUBLIC_URL || `http://${/^[\w.\-[\]:]+$/.test(req.headers.host ?? '') ? req.headers.host : `127.0.0.1:${PORT}`}`

export function lanUrl(): string {
  if (PUBLIC_URL) return PUBLIC_URL
  const list = Object.entries(networkInterfaces()).flatMap(([name, l]) => (l ?? []).filter((a) => a.family === 'IPv4' && !a.internal).map((a) => ({ name, ip: a.address })))
  // 虚拟网卡的地址手机连不上，往后排
  const virtual = (n: string) => /vethernet|virtual|vmware|wsl|docker|hyper-v|loopback|tailscale|zerotier|br-|veth/i.test(n)
  const score = (a: { name: string; ip: string }) => (virtual(a.name) ? 0 : 2) + (/^192\.168\./.test(a.ip) ? 1 : 0)
  const best = list.sort((a, b) => score(b) - score(a))[0]
  return `http://${best?.ip ?? '127.0.0.1'}:${PORT}`
}

// ---------- 接口 ----------
type Handler = (req: IncomingMessage, id: string, url: URL) => Promise<unknown> | unknown
const draft = (b: any): Draft => ({
  ...(b.title !== undefined ? { title: text(b.title, L('标题', 'title'), 60) } : {}),
  ...(b.text !== undefined ? { text: text(b.text, L('内容', 'text'), 8000) } : {}),
  ...(b.kind !== undefined ? { kind: String(b.kind) } : {}),
  ...(Array.isArray(b.keys) ? { keys: b.keys.map(String) } : {}),
})
const OK = { ok: true }
const routes: [method: string, path: RegExp, run: Handler][] = [
  ['GET', /^\/v1\/state$/, () => hub.state()],
  // 已经配对的设备可以再要一个配对码，给下一台设备用
  // 二维码按行给，1 是黑的：连着云上服务器的电脑自己画，不用打开网页
  ['POST', /^\/v1\/pair\/code$/, () => {
    const { url, code, link } = pairing()
    const { size, data } = QRCode.create(link).modules
    return { code, url, qr: Array.from({ length: size }, (_, y) => Array.from(data.subarray(y * size, (y + 1) * size), (v) => (v ? '1' : '0')).join('')) }
  }],
  ['GET', /^\/v1\/devices$/, (req) => ({ devices: devices().map((d): Device => ({ id: d.hash.slice(0, 16), name: d.name, at: d.at, ...(d.hash === whose(req) ? { current: true } : {}) })) })],
  ['DELETE', /^\/v1\/devices\/([0-9a-f]+)$/, (_r, id) => (unpair(id), OK)],
  ['GET', /^\/v1\/items\/search$/, (_r, _i, url) => ({ found: find((url.searchParams.get('q') ?? '').slice(0, 200)) })],
  ['GET', /^\/v1\/items$/, (_r, _i, url) => {
    const items = hub.db.items.before(url.searchParams.get('before') ?? '', 101)
    return { items: items.slice(-100), hasMore: items.length > 100 }
  }],
  ['POST', /^\/v1\/messages$/, async (req) => {
    const b = await json(req)
    const ids: unknown[] = Array.isArray(b.files) ? b.files : []
    if (ids.length > 10) throw new Friendly(L('一次最多发 10 个附件，分两次发。', 'You can send up to 10 files at once. Send them in two goes.'), 'too_many')
    const files = ids.map((x) => {
      const f = getMeta<FileRef | null>('file:' + x, null)
      if (!f) throw new Friendly(L('附件没有传上来，再发一次。', 'The file did not arrive. Send it again.'), 'file')
      return f
    })
    if (typeof b.text !== 'string' || (!b.text.trim() && !files.length)) throw new Friendly(L('写点什么再发。', 'Write something first.'))
    if (b.text.length > 100_000) throw new Friendly(L('太长了，分几次发，或者存成文件发过来。', 'This is too long. Send it in parts, or as a file.'))
    if (b.id !== undefined && !/^[\w-]{4,64}$/.test(String(b.id))) throw new Friendly(L('消息编号不对。', 'The message ID is not valid.'))
    return { item: await say({ id: b.id, text: b.text, files }) }
  }],
  ['POST', /^\/v1\/files$/, async (req, _i, url) => {
    const data = await body(req, 20_000_000)
    if (!data.length) throw new Friendly(L('文件是空的。', 'The file is empty.'))
    const id = uid('f')
    const said = (url.searchParams.get('mime') || '').toLowerCase()
    // 图片以文件开头为准：标错格式的图片，有的 AI 会拒绝整次请求
    const mime = sniff(data) ?? (isPicture(said) || !/^[\w.+-]+\/[\w.+-]+$/.test(said) ? 'application/octet-stream' : said)
    const f: FileRef = { id, name: (url.searchParams.get('name') || L('文件', 'File')).slice(0, 200), mime, size: data.length, url: '/v1/files/' + id }
    await writeFile(join(FILES, id), data)
    setMeta('file:' + id, f)
    return f
  }],
  ['POST', /^\/v1\/items\/([\w-]+)\/action$/, async (req, id) => (await cardAction(id, await json<CardAction>(req)), OK)],
  ['POST', /^\/v1\/items\/([\w-]+)\/retry$/, (_r, id) => (retry(id), OK)],
  ['POST', /^\/v1\/run\/stop$/, async (req) => (stop((await json(req).catch(() => ({ by: '' }))).by === 'esc'), OK)],

  ['POST', /^\/v1\/connectors\/([\w-]+)\/connect$/, async (req, id) => connectors.connect(id, await json<ConnectRequest>(req), { origin: origin(req), local: direct(req) })],
  ['POST', /^\/v1\/connectors\/([\w-]+)\/cancel$/, (_r, id) => (connectors.cancel(id), OK)],
  ['POST', /^\/v1\/connectors\/([\w-]+)\/disconnect$/, async (_r, id) => (await connectors.disconnect(id), OK)],
  ['PATCH', /^\/v1\/connectors\/([\w-]+)$/, async (req, id) => connectors.change(id, await json(req))],
  ['POST', /^\/v1\/connectors$/, async (req) => {
    const b = await json(req)
    return connectors.addCustom(text(b.name, L('名字', 'name'), 60), text(b.url, L('地址', 'address'), 500), b.token ? String(b.token) : undefined)
  }],
  ['DELETE', /^\/v1\/connectors\/([\w-]+)$/, (_r, id) => (connectors.removeCustom(id), OK)],
  ['POST', /^\/v1\/oauth\/complete$/, async (req) => {
    const r = await connectors.callback(new URLSearchParams(text((await json(req)).query, L('登录结果', 'sign-in result'))))
    if (!r.ok) throw new Friendly(r.message ?? L('没连上。', 'It did not connect.'), 'oauth')
    return OK
  }],

  ['POST', /^\/v1\/reminders$/, async (req) => {
    const b = await json(req)
    if (typeof b.at !== 'number' || !Number.isFinite(b.at)) throw new Friendly(L('选个时间。', 'Pick a time.'), 'at')
    const r: StoredReminder = { id: uid('r'), text: text(b.text, L('内容', 'text'), 500).trim(), kind: 'time', at: b.at, day: wall(b.at).d }
    if (['daily', 'weekdays', 'weekly', 'monthly'].includes(b.repeat)) r.repeat = b.repeat
    else if (b.at < Date.now() - 60_000) throw new Friendly(L('这个时间已经过去了。', 'This time has already passed.'), 'at')
    hub.db.reminders.put(r)
    return publicReminder(changeReminder(r.id, {}))
  }],
  ['PATCH', /^\/v1\/reminders\/([\w-]+)$/, async (req, id) => publicReminder(changeReminder(id, await json(req)))],
  ['DELETE', /^\/v1\/reminders\/([\w-]+)$/, (_r, id) => (hub.deleteReminder(id), OK)],

  ['PATCH', /^\/v1\/goals\/([\w-]+)$/, async (req, id) => publicGoal(edit(id, await json(req)))],
  ['DELETE', /^\/v1\/goals\/([\w-]+)$/, (_r, id) => (remove(id), OK)],

  ['POST', /^\/v1\/memories$/, async (req) => hub.putMemory({ id: uid('n'), text: text((await json(req)).text, L('内容', 'text'), 1000).trim(), from: L(`你在 ${dateText(Date.now())}写的`, `Written by you on ${dateText(Date.now())}`), at: Date.now() })],
  ['PATCH', /^\/v1\/memories\/([\w-]+)$/, async (req, id) => {
    const m = hub.db.memories.get(id)
    if (!m) throw new Friendly(L('这条已经不在了。', 'This one is no longer there.'), 'gone', 404)
    return hub.putMemory({ ...m, text: text((await json(req)).text, L('内容', 'text'), 1000).trim(), from: L(`你在 ${dateText(Date.now())}改的`, `Edited by you on ${dateText(Date.now())}`), at: Date.now() })
  }],
  ['DELETE', /^\/v1\/memories\/([\w-]+)$/, (_r, id) => (hub.deleteMemory(id), OK)],
  /** 它自己的两个文件 */
  ['GET', /^\/v1\/self$/, () => selfFiles()],
  ['PUT', /^\/v1\/self\/soul$/, async (req) => {
    const { text: t } = await json(req)
    if (typeof t !== 'string') throw new Friendly(L('少了内容。', 'The text is missing.'))
    selfFiles()
    setSoul(t, 'you')
    return selfFiles()
  }],
  /** was 是你打开时的样子：你改的时候它又记了新的，也留着 */
  ['PUT', /^\/v1\/self\/memory$/, async (req) => {
    const b = await json(req)
    if (typeof b.text !== 'string' || b.text.length > 200_000) throw new Friendly(L('少了内容，或者太长了。', 'The text is missing or too long.'))
    selfFiles()
    editMemory(typeof b.was === 'string' ? b.was : memoryText(), b.text)
    return selfFiles()
  }],
  ['GET', /^\/v1\/made$/, () => ({ made: allMade() })],
  ['DELETE', /^\/v1\/made\/([\w-]+)$/, (_r, id) => (dropMade(id!), OK)],
  ['GET', /^\/v1\/ideas$/, () => ideas()],
  ['POST', /^\/v1\/ideas$/, () => more()],
  ['POST', /^\/v1\/ideas\/([\w-]+)\/use$/, async (_r, id) => ({ item: await use(id!) })],
  ['DELETE', /^\/v1\/ideas\/([\w-]+)$/, (_r, id) => (forget(id!), OK)],
  ['GET', /^\/v1\/library$/, () => ({ pages: hub.db.pages.all().sort((a, b) => b.at - a.at) })],
  ['POST', /^\/v1\/library$/, async (req) => save(draft(await json(req)), L(`你在 ${dateText(Date.now())}写的`, `Written by you on ${dateText(Date.now())}`), { outside: false })],
  /** 把还没整理的对话现在就整理一遍 */
  ['POST', /^\/v1\/library\/learn$/, async () => ({ changed: await learn(true) })],
  ['PATCH', /^\/v1\/library\/([\w-]+)$/, async (req, id) => save({ ...draft(await json(req)), id }, L(`你在 ${dateText(Date.now())}改的`, `Edited by you on ${dateText(Date.now())}`), { outside: false })],
  ['DELETE', /^\/v1\/library\/([\w-]+)$/, (_r, id) => (drop(id!), OK)],
  ['DELETE', /^\/v1\/grants\/(.+)$/, (_r, id) => (hub.revoke(id), OK)],

  ['PATCH', /^\/v1\/persona$/, async (req) => {
    const b = await json(req)
    const s = (v: unknown, n: number) => (typeof v === 'string' ? v.trim().slice(0, n) : undefined)
    const p = { name: s(b.name, 20), tone: s(b.tone, 500), callMe: s(b.callMe, 30) }
    hub.setPersona(Object.fromEntries(Object.entries(p).filter(([, v]) => v !== undefined)))
    return hub.persona
  }],
  ['POST', /^\/v1\/persona\/avatar$/, async (req) => {
    await setAvatar(await body(req, 8_000_000))
    return hub.persona
  }],
  ['DELETE', /^\/v1\/persona\/avatar$/, async () => {
    await clearAvatar()
    return hub.persona
  }],
  ['GET', /^\/v1\/voices$/, () => voices()],
  ['POST', /^\/v1\/voice\/sample$/, async (req) => (real(), sample(await json(req)))],
  ['GET', /^\/v1\/prefs$/, () => hub.prefs],
  ['PATCH', /^\/v1\/prefs$/, async (req) => {
    const b = await json(req)
    const p: Record<string, unknown> = {}
    if (['off', 'important', 'all'].includes(b.proactive)) p.proactive = b.proactive
    Object.assign(p, pickPrefs(b))
    if (typeof b.quiet === 'boolean') p.quiet = b.quiet
    if (b.morning === '' || /^([01]\d|2[0-3]):[0-5]\d$/.test(b.morning)) p.morning = b.morning
    if (Array.isArray(b.mute)) p.mute = [...new Set(b.mute.map((m: unknown) => String(m).trim().slice(0, 80)).filter(Boolean))].slice(0, 50)
    if (['auto', 'cloud', 'pc'].includes(b.place)) p.place = b.place
    if (['zh', 'en'].includes(b.lang)) p.lang = b.lang
    if (['ask', 'auto', 'full', 'open'].includes(b.mode) && b.mode !== hub.prefs.mode) {
      p.mode = b.mode
      hub.log({ kind: 'write', title: L(`权限改成了 ${MODES[b.mode as Mode]}`, `Permissions set to ${MODES[b.mode as Mode]}`) })
    }
    for (const k of ['quietFrom', 'quietTo']) if (/^([01]\d|2[0-3]):[0-5]\d$/.test(b[k])) p[k] = b[k]
    if (typeof b.bark === 'string') p.bark = b.bark.trim().slice(0, 300)
    if (typeof b.timezone === 'string') {
      try {
        new Intl.DateTimeFormat('en', { timeZone: b.timezone })
      } catch {
        throw new Friendly(L('没有这个时区。', 'There is no such time zone.'), 'timezone')
      }
      if (b.timezone !== hub.prefs.timezone) moveZone(b.timezone)
    }
    hub.setPrefs(p)
    return hub.prefs
  }],

  ['POST', /^\/v1\/pc\/notices$/, async (req) => (takeNotices(await json(req)), OK)],
  ['POST', /^\/v1\/pc\/done$/, async (req) => (finished(JSON.parse((await body(req, 1_000_000)).toString('utf8'))), OK)],
  ['POST', /^\/v1\/pc\/result$/, async (req) => (result(JSON.parse((await body(req, 26_000_000)).toString('utf8'))), OK)],

  // 官方 AI 程序说的话，一批一批交上来
  ['POST', /^\/v1\/pc\/pipe$/, async (req) => piped(JSON.parse((await body(req, 8_000_000)).toString('utf8')))],

  // ---------- 它自己的浏览器 ----------
  ['POST', /^\/v1\/browser\/open$/, async (req) => {
    real()
    const b = await json(req)
    await rouse()
    await browser.take(size(b))
    if (b.url) await browser.open(text(b.url, L('网址', 'web address'), 2000), browser.hold)
    return browser.state()
  }],
  ['POST', /^\/v1\/browser\/control$/, async (req) => {
    real()
    const b = await json(req)
    if (b.to === 'agent') await browser.give()
    else {
      await rouse()
      await browser.take(size(b))
    }
    return browser.state()
  }],
  ['POST', /^\/v1\/browser\/input$/, async (req) => {
    real()
    const b = await json<{ events?: LiveEvent[] }>(req)
    if (!Array.isArray(b.events)) throw new Friendly(L('请求的格式不对。', 'The request has the wrong format.'))
    const copied = await browser.input(b.events)
    return copied ? { copied } : OK
  }],
  ['POST', /^\/v1\/browser\/close$/, async () => (real(), await browser.give(false), await browser.close(true), OK)],
  ['POST', /^\/v1\/browser\/forget$/, async () => (real(), await browser.forget(), OK)],

  ['PUT', /^\/v1\/ai$/, async (req) => {
    const b = await json<AiInput>(req)
    const { demo } = hub
    let halted = false
    try {
      return await ai.save(b, async () => {
        if (demo) await halt()
        halted = demo
      })
    } finally {
      // 换到演示之前没做完的，接着做
      if (halted) recover()
    }
  }],
  ['POST', /^\/v1\/ai\/test$/, async (req) => {
    const b = await json<AiInput>(req)
    return ai.test(Object.keys(b).length ? b : undefined)
  }],
  ['POST', /^\/v1\/ai\/accounts$/, async () => ai.look()],
  ['PUT', /^\/v1\/ai\/account$/, async (req) => ai.use(await json(req))],
  ['POST', /^\/v1\/ai\/login$/, async (req) => ai.login((await json(req)).id)],
  ['POST', /^\/v1\/ai\/models$/, async (req) => ({ models: await ai.models(await json<AiInput>(req)) })],
  ['POST', /^\/v1\/demo$/, async (req) => {
    const { on } = await json(req)
    if (!!on !== hub.demo) {
      await halt()
      hub.setDemo(!!on)
      recover()
    }
    return OK
  }],
  ['POST', /^\/v1\/reset$/, async () => {
    await halt()
    if (!hub.demo) dropShots()
    hub.clearChat()
    for (const k of ['summary:', 'system:', 'tokens:', 'mem:', 'own:', 'cut:', 'gone:']) setMeta(k + hub.space, undefined)
    return OK
  }],
]
const real = () => {
  if (hub.demo) throw new Friendly(L('演示模式没有真的浏览器。退出演示模式就能用。', 'Demo mode has no real browser. Leave demo mode to use it.'), 'demo')
}
const size = (b: Record<string, unknown>) => {
  const n = (v: unknown, or: number, max: number) => Math.min(Math.max(Number(v) || or, 0), max)
  return { w: n(b.w, 0, 4000), h: n(b.h, 0, 4000), dpr: Math.max(1, n(b.dpr, 1, 4)), phone: b.phone === true || b.phone === '1' }
}
/** 实时画面：一段接一段，每段前面 4 个字节是长度，1 个字节是种类。1 是画面（宽、高各 2 字节，后面是 JPEG），2 是状态（JSON），0 是空的 */
async function live(req: IncomingMessage, res: ServerResponse, url: URL) {
  real()
  await rouse()
  const v = size(Object.fromEntries(url.searchParams))
  const me = { who: whose(req), res }
  streams.add(me)
  res.on('close', () => streams.delete(me))
  req.socket.setNoDelay(true)
  await browser.view(res, { w: v.w || 1280, h: v.h || 800, dpr: v.dpr })
}

const wss = new WebSocketServer({ noServer: true, maxPayload: 1024 * 1024, perMessageDeflate: false })
/** 同一个地址用 WebSocket 连，看和操作就在一条线上 */
function liveUpgrade(req: IncomingMessage, socket: Duplex, head: Buffer): boolean {
  const url = new URL(req.url ?? '/', 'http://x')
  if (url.pathname !== '/v1/browser/live') return false
  const no = (status: number, code: string, message: string) => {
    const b = Buffer.from(JSON.stringify({ error: { code, message } }))
    socket.end(Buffer.concat([Buffer.from(`HTTP/1.1 ${status} No\r\nContent-Type: application/json\r\nContent-Length: ${b.length}\r\nConnection: close\r\n\r\n`), b]))
  }
  if (!authed(req)) return no(401, 'auth', L('这台设备还没配对，或者已经被取消了。', 'This device is not paired, or it was removed.')), true
  void (async () => {
    real()
    await rouse()
    await browser.awake()
    if (socket.destroyed) return
    const v = size(Object.fromEntries(url.searchParams))
    req.socket.setNoDelay(true)
    wss.handleUpgrade(req, socket, head, (ws) => {
      ws.on('error', () => {})
      browser.watch(ws, { w: v.w || 1280, h: v.h || 800, dpr: v.dpr }).catch((e) => (console.error('[画面]', e), ws.close()))
    })
  })().catch((e) => {
    if (e instanceof Friendly) return no(e.status, e.code, e.message)
    console.error('[画面]', e)
    no(500, 'server', L('服务器出了点问题，再试一次。', 'Something went wrong on the server. Try again.'))
  })
  return true
}

function events(req: IncomingMessage, res: ServerResponse, since: number) {
  res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store', connection: 'keep-alive', 'x-accel-buffering': 'no' })
  res.write(': ok\n\n')
  const off = hub.subscribe(since, (e) => {
    // 客户端太久没收，就断开让它重连，不无限堆着
    if (res.writableLength > 8_000_000) return res.destroy()
    res.write(`data: ${JSON.stringify(e)}\n\n`)
  })
  const ping = setInterval(() => res.write(': ping\n\n'), 15_000)
  const me = { who: whose(req), res }
  streams.add(me)
  const end = () => (clearInterval(ping), off(), streams.delete(me))
  req.on('close', end)
  res.on('error', end)
}

async function file(res: ServerResponse, id: string) {
  const f = getMeta<FileRef | null>('file:' + id, null)
  const s = f && (await stat(join(FILES, id)).catch(() => undefined))
  if (!f || !s) throw new Friendly(L('文件不在了。', 'This file is no longer there.'), 'gone', 404)
  res.writeHead(200, { 'content-type': f.mime, 'content-length': s.size, 'cache-control': 'private, max-age=31536000, immutable', 'x-content-type-options': 'nosniff', 'content-disposition': `${/^image\/(png|jpeg|webp|gif)$/.test(f.mime) ? 'inline' : 'attachment'}; filename*=UTF-8''${encodeURIComponent(f.name)}` })
  createReadStream(join(FILES, id)).on('error', () => res.destroy()).pipe(res)
}

// ---------- 几个简单的网页 ----------
const esc = (s: string) => s.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`)
function page(res: ServerResponse, title: string, inner: string, status = 200, script = '') {
  const nonce = randomBytes(12).toString('base64')
  res.writeHead(status, { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store', 'referrer-policy': 'no-referrer', 'x-frame-options': 'DENY', 'content-security-policy': `default-src 'none'; img-src data:; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}'; form-action 'self' http://127.0.0.1:* agent:; frame-ancestors 'none'` })
  res.end(`<!doctype html><html lang="${lang()}"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${esc(title)}</title>
<style nonce="${nonce}">
:root{color-scheme:dark light;--bg:#000;--card:#1f1f1f;--text:#fff;--dim:#a0a0a0;--accent:#8f3a2e}
@media(prefers-color-scheme:light){:root{--bg:#fff;--card:#f1f1f1;--text:#111;--dim:#5f6266}}
*{box-sizing:border-box}body{margin:0;min-height:100vh;display:grid;place-items:center;background:var(--bg);color:var(--text);font:17px/1.5 system-ui,-apple-system,"PingFang SC","Microsoft YaHei",sans-serif}
main{width:min(400px,100vw - 32px);padding:28px 24px;background:var(--card);border-radius:28px;text-align:center}
h1{font-size:22px;margin:0 0 8px}p{margin:8px 0;color:var(--dim)}ul,ol{text-align:left;padding-left:22px}ol li{margin:10px 0}
.code{font-size:40px;letter-spacing:8px;font-weight:600;color:var(--text);font-variant-numeric:tabular-nums;margin:14px 0 14px 8px}
img{width:220px;border-radius:16px;background:#fff;padding:10px;margin-top:8px}.badge{display:inline-block;font-size:13px;padding:3px 10px;border-radius:99px;border:1px solid var(--dim);color:var(--dim);margin-bottom:12px}
button{font:inherit;width:100%;min-height:48px;border:0;border-radius:24px;margin-top:10px;cursor:pointer;background:var(--accent);color:#fff}button.no{background:transparent;color:var(--text);border:1px solid var(--dim)}
button:focus-visible{outline:3px solid #6aa8ff;outline-offset:2px}
</style><main>${inner}</main>${script ? `<script nonce="${nonce}">${script}</script>` : ''}</html>`)
}

/** 它做的小工具。外面一层是自己写的，负责存东西；它写的网页关在里面那层 */
async function madePage(req: IncomingMessage, res: ServerResponse, id: string, key: string, part = '') {
  const m = appAt(id, key)
  const head = { 'cache-control': 'no-store', 'referrer-policy': 'no-referrer', 'x-content-type-options': 'nosniff', 'x-robots-tag': 'noindex', 'x-dns-prefetch-control': 'off' }
  if (part === '/data') {
    const send = (code: number, v: object) => void res.writeHead(code, { ...head, 'content-type': 'application/json' }).end(JSON.stringify(v))
    if (!m) return send(404, {})
    if (req.method !== 'POST') return send(200, { turn: m.turn ?? 0 })
    // 别的网站开着的网页不能往这里写
    if (req.headers['sec-fetch-site'] && req.headers['sec-fetch-site'] !== 'same-origin') return send(403, {})
    const b = await json(req)
    // 等内容传完的时候可能又存了一次，用最新的那份
    const now = appAt(id, key)
    return now ? send(200, { turn: saveData(now, b) }) : send(404, {})
  }
  if (!m || req.method !== 'GET') return page(res, L('打不开', 'Not available'), L('<h1>这个小工具不在了</h1><p>可能已经删掉了，或者链接没有复制全。</p>', '<h1>This mini app is gone</h1><p>It may have been deleted, or part of the link is missing.</p>'), 404)
  if (part) return void res.writeHead(200, { ...head, 'content-type': 'text/html; charset=utf-8', 'content-security-policy': INNER_CSP }).end(inner(m, await textOf(m)))
  const nonce = randomBytes(12).toString('base64')
  res.writeHead(200, { ...head, 'content-type': 'text/html; charset=utf-8', 'x-frame-options': 'DENY', 'content-security-policy': `default-src 'none'; frame-src 'self'; connect-src 'self'; style-src 'nonce-${nonce}'; script-src 'nonce-${nonce}'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'` })
  res.end(`<!doctype html><html lang="${lang()}"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover"><meta name="apple-mobile-web-app-capable" content="yes"><title>${esc(m.title)}</title>
<style nonce="${nonce}">:root{color-scheme:light dark}html,body{margin:0;height:100%}iframe{display:block;border:0;width:100%;height:100dvh}#n{position:fixed;left:50%;bottom:20px;transform:translateX(-50%);padding:10px 16px;border-radius:99px;background:#222;color:#fff;font:14px system-ui,"Microsoft YaHei",sans-serif}#n[hidden]{display:none}</style>
<iframe title="${esc(m.title)}" sandbox="allow-scripts allow-forms allow-modals allow-downloads" allow="clipboard-write" src="${esc(`/a/${id}/${key}/page`)}"></iframe><div id="n" role="status" hidden></div><script nonce="${nonce}">${outer(m.turn ?? 0)}</script></html>`)
}

/** 教你在 iPhone 上加那个自动化。电脑上显示二维码，手机上能直接复制地址 */
async function smsPage(req: IncomingMessage, res: ServerResponse, url: URL, code: string) {
  const path = smsAddress(code)
  if (!path) return page(res, L('链接过期了', 'Link expired'), L('<h1>这个链接过期了</h1><p>回到 App 里再点一次「连接」。</p>', '<h1>This link has expired</h1><p>Go back to the app and choose Connect again.</p>'), 404)
  const base = PUBLIC_URL || lanUrl()
  const address = base + path
  if (!/iPhone|iPad/i.test(req.headers['user-agent'] ?? '') && !url.searchParams.has('phone'))
    return page(res, L('iPhone 短信验证码', 'iPhone text codes'), `<h1>${L('用 iPhone 扫这个码', 'Scan this with your iPhone')}</h1><p>${L('打开相机对准它，在手机上照着做，大约两分钟', 'Point the camera at it and follow the steps on the phone. It takes about two minutes')}</p><img alt="${L('二维码', 'QR code')}" src="${await QRCode.toDataURL(base + url.pathname, { width: 440, margin: 1 })}"><p>${L('一小时内有效。做完以后，收到第一条验证码短信就算连上了。', 'The link works for one hour. When it is set up, the first text with a code connects it.')}</p>`)
  // 按钮的名字照 iPhone 上那种语言写的抄
  const steps = L(
    [
      '点上面的「复制地址」',
      '打开「快捷指令」App → 底部「自动化」→ 右上角 <b>+</b> → 选「信息」',
      '「信息包含」里填 <b>验证码</b>，选「<b>立即运行</b>」，点「下一步」',
      '选「新建空白自动化」，搜索并加入「<b>获取 URL 内容</b>」',
      '网址那里粘贴刚才的地址；点开箭头，方法选 <b>POST</b>，请求体选 <b>JSON</b>',
      '「添加新字段」→「文本」：键填 <b>text</b>，值选变量「<b>快捷指令输入</b>」，点「完成」',
      '英文、泰文的短信也想收，照样再加两个，「信息包含」分别填 <b>code</b> 和 <b>OTP</b>',
    ],
    [
      'Tap “Copy address” above',
      'Open the <b>Shortcuts</b> app, tap <b>Automation</b> at the bottom, then <b>+</b> at the top right, and choose <b>Message</b>',
      'Under <b>Message Contains</b> type <b>code</b>, choose <b>Run Immediately</b> and tap <b>Next</b>',
      'Choose <b>New Blank Automation</b>, then search for <b>Get Contents of URL</b> and add it',
      'Paste the address as the URL. Tap the arrow, set Method to <b>POST</b> and Request Body to <b>JSON</b>',
      'Tap <b>Add new field</b>, then <b>Text</b>. Type <b>text</b> as the key, pick the variable <b>Shortcut Input</b> as the value, and tap <b>Done</b>',
      'Add one more in the same way with <b>OTP</b>, and one for each other language, with the word its texts use for a code',
    ],
  )
  page(res, L('iPhone 短信验证码', 'iPhone text codes'), `<h1>${L('短信验证码自动填', 'Fill in codes from texts')}</h1><p>${L('只转发带这几个字的短信，别的短信不会发出来', 'Only texts with the words you set are forwarded. Other texts stay on your phone')}</p><button id="c" data-a="${esc(address)}">${L('复制地址', 'Copy address')}</button><ol>${steps.map((s) => `<li>${s}</li>`).join('')}</ol><p>${L('这个地址像钥匙一样，不要发给别人。不想用了，在 App 里断开就失效。', 'This address works like a key, so do not share it. Disconnect in the app and it stops working.')}</p>`, 200, `const b=document.getElementById('c');b.onclick=async()=>{const a=b.dataset.a;try{await navigator.clipboard.writeText(a)}catch{const t=document.createElement('textarea');t.value=a;document.body.append(t);t.select();document.execCommand('copy');t.remove()}b.textContent='${L('复制好了', 'Copied')}'}`)
}

async function web(req: IncomingMessage, res: ServerResponse, url: URL): Promise<boolean> {
  if (url.pathname === '/pair' && req.method === 'GET') {
    if (!atHome(req)) return page(res, L('配对', 'Pair'), L('<h1>只能在服务器那台电脑上打开</h1><p>放在云上时，配对码会写在服务器的日志里，也可以在服务器上运行 npm run pair。</p>', '<h1>This page opens only on the computer that runs the server</h1><p>If the server is in the cloud, the pairing code is in its log. You can also run npm run pair on the server.</p>'), 403), true
    const { url, code, link } = pairing()
    page(res, L('在手机上打开', 'Open on your phone'), `<h1>${L(L('在手机上打开', 'Open on your phone'), 'Open on your phone')}</h1><p>${L('打开 iPhone 上的 App，扫这个码', 'Open the app on your iPhone and scan this code')}</p><img alt="${L('配对二维码', 'Pairing QR code')}" src="${await QRCode.toDataURL(link, { width: 440, margin: 1 })}"><p>${L('或者手动输入', 'Or type it in')}</p><p>${esc(url)}</p><div class="code">${code}</div><p>${L('10 分钟内有效，只能用一次。手机和电脑要在同一个 Wi-Fi。', 'It works once, within 10 minutes. The phone and the PC have to be on the same Wi-Fi.')}</p>`)
    return true
  }
  if (url.pathname === '/oauth/callback' && req.method === 'GET') {
    const r = await connectors.callback(url.searchParams)
    page(res, r.ok ? L('连上了', 'Connected') : L('没连上', 'Not connected'), r.ok ? L(`<h1>${esc(r.name)} 连上了</h1><p>可以关掉这个页面，回到对话里了。</p>`, `<h1>${esc(r.name)} is connected</h1><p>You can close this page and go back to the chat.</p>`) : `<h1>${L(L('没连上', 'Not connected'), 'Not connected')}</h1><p>${esc(r.message ?? '')}</p>`, r.ok ? 200 : 400, r.app ? 'location.href="agent://done"' : '')
    return true
  }
  if (url.pathname === '/demo/authorize' && req.method === 'GET' && hub.demo) {
    const c = hub.connector(url.searchParams.get('service') ?? '')
    const redirect = url.searchParams.get('redirect') ?? ''
    const ok = c && (redirect === origin(req) + '/oauth/callback' || /^http:\/\/127\.0\.0\.1:\d+\/oauth\/callback$/.test(redirect))
    if (!ok) return page(res, L('链接不对', 'Wrong link'), L('<h1>这个链接不对</h1>', '<h1>This link is not right</h1>'), 400), true
    const scopes = (url.searchParams.get('scopes') ?? '').split(',')
    const hidden = `<input type="hidden" name="state" value="${esc(url.searchParams.get('state') ?? '')}">`
    page(res, L('演示授权页', 'Demo permission page'), `<div class="badge">${L(`演示授权页，不是真的 ${esc(c.name)}`, `Demo page, not the real ${esc(c.name)}`)}</div><h1>${L(`允许访问 ${esc(c.name)}？`, `Allow access to ${esc(c.name)}?`)}</h1><p>${L('真的使用时，这里会是对方官方的登录页。', 'In real use, this is the official sign-in page of the service.')}</p><ul>${c.scopes.filter((s) => scopes.includes(s.id)).map((s) => `<li>${esc(s.label)}</li>`).join('')}</ul>
<form action="${esc(redirect)}" method="get">${hidden}<input type="hidden" name="code" value="demo"><button>${L('允许', 'Allow')}</button></form><form action="${esc(redirect)}" method="get">${hidden}<input type="hidden" name="error" value="access_denied"><button class="no">${L('拒绝', 'Decline')}</button></form>`)
    return true
  }
  const status = /^\/phone\/status\/([\w-]{20,})$/.exec(url.pathname)?.[1]
  if (status && req.method === 'POST') {
    const ok = phoneStatus(status, new URLSearchParams((await body(req, 50_000)).toString('utf8')))
    res.writeHead(ok ? 204 : 404).end()
    return true
  }
  const guide = /^\/sms\/how\/([\w-]{16})$/.exec(url.pathname)?.[1]
  if (guide && req.method === 'GET') return await smsPage(req, res, url, guide), true
  const sms = /^\/sms\/([\w-]{32})$/.exec(url.pathname)?.[1]
  if (sms && req.method === 'POST') {
    const ok = smsTake(sms, (await body(req, 20_000)).toString('utf8'), req.headers['content-type'] ?? '')
    res.writeHead(ok ? 200 : 404, { 'content-type': 'application/json' }).end(ok ? '{"ok":true}' : '{"ok":false}')
    return true
  }
  const app = /^\/a\/(m\w{16})\/([\w-]{32})(\/page|\/data)?$/.exec(url.pathname)
  if (app) return await madePage(req, res, app[1]!, app[2]!, app[3]), true
  if (url.pathname === '/' && req.method === 'GET') return page(res, 'OpenSync', `<h1>${L('服务器在运行', 'The server is running')}</h1><p>${L('用 iPhone 或 Windows 上的 App 打开。', 'Open it from the app on Windows or iPhone.')}</p>${atHome(req) ? `<p>${L('要连手机，打开 /pair', 'To connect a phone, open /pair')}</p>` : ''}`), true
  return false
}

export function makeServer(): Server {
  const server = createServer(async (req, res) => {
    const send = (status: number, v: unknown) => {
      if (res.headersSent) return res.destroy()
      if (!req.complete) res.setHeader('connection', 'close')
      res.writeHead(status, { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store', 'x-content-type-options': 'nosniff' }).end(JSON.stringify(v))
    }
    try {
      const url = new URL(req.url ?? '/', 'http://x')
      const p = url.pathname
      if (p === '/v1/health') return send(200, { ok: true, version: VERSION, name: hub.persona.name })
      if (p === '/v1/pair' && req.method === 'POST') {
        const b = await json(req)
        return send(200, { token: tryPair(b.code, b.device) })
      }
      if (!p.startsWith('/v1/')) return (await web(req, res, url)) || send(404, { error: { code: 'not_found', message: L('没有这个页面。', 'There is no such page.') } })
      if (p === '/v1/ai/lent/chat/completions' && req.method === 'POST') return await lent(req, res, () => body(req, 12_000_000))
      if (p === '/v1/ai/tools') return await lentTools(req, res, () => body(req, 4_000_000))
      if (!authed(req)) return send(401, { error: { code: 'auth', message: L('这台设备还没配对，或者已经被取消了。', 'This device is not paired, or it was removed.') } })
      if (p === '/v1/events' && req.method === 'GET') return events(req, res, Number(url.searchParams.get('since')) || 0)
      if (p === '/v1/browser/live' && req.method === 'GET') return await live(req, res, url)
      if (p === '/v1/pc/jobs' && req.method === 'GET') return track(req, res), jobs(res, (url.searchParams.get('name') || L('电脑', 'PC')).slice(0, 60), url.searchParams.get('allow') === '1')
      const f = /^\/v1\/files\/([\w-]+)$/.exec(p)?.[1]
      if (f && req.method === 'GET') return await file(res, f)
      for (const [method, re, run] of routes) {
        const m = method === req.method && re.exec(p)
        if (m) return send(200, (await run(req, decodeURIComponent(m[1] ?? ''), url)) ?? OK)
      }
      send(404, { error: { code: 'not_found', message: L('没有这个接口。App 和服务器的版本可能不一样。', 'The server does not know this request. The app and the server may be different versions.') } })
    } catch (e) {
      if (e instanceof Friendly) return send(e.status, { error: { code: e.code, message: e.message } })
      if (e instanceof URIError) return send(400, { error: { code: 'bad', message: L('请求的地址不对。', 'The address of the request is not valid.') } })
      console.error(`[${req.method} ${req.url?.split('?')[0]}]`, e)
      send(500, { error: { code: 'server', message: L('服务器出了点问题，再试一次。', 'Something went wrong on the server. Try again.') } })
    }
  })
  server.on('upgrade', (req, socket, head) => {
    // 对方中途断开也会报错。没人听着的话，整个服务器就停了
    socket.on('error', () => socket.destroy())
    if (authed(req)) track(req, socket)
    if (!phoneUpgrade(req, socket, head) && !voiceUpgrade(req, socket, head, authed) && !farUpgrade(req, socket, head, authed) && !liveUpgrade(req, socket, head)) socket.end('HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n')
  })
  server.requestTimeout = 120_000
  return server
}
