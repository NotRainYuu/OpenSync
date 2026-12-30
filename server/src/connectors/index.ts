import { getSecret, setSecret } from '../db.ts'
import { linked, linkState, tell } from '../agent/engine.ts'
import { ai } from '../ai/index.ts'
import { onBound, onLinked, onSms } from '../agent/hooks.ts'
import type { Entry } from '../catalog.ts'
import { PUBLIC_URL } from '../config.ts'
import { Friendly, hub, uid } from '../hub.ts'
import type { Connector, ConnectRequest, ConnectResult } from '../protocol.ts'
import { demoCalendar, demoMail } from './demo.ts'
import { host, offline, pc } from '../pc.ts'
import { appKind, gmail, googleApp, googleCalendar, googleLogin, googleLogout } from './google.ts'
import { type Home, homeFetch } from './home.ts'
import { byPassword, checkMailbox, gmailBox, guess, mailbox, type Mailbox } from './mailbox.ts'
import { forgetNotices } from '../notices.ts'
import * as mcp from './mcp.ts'
import * as oauth from './oauth.ts'
import { checkTwilio, type Twilio } from './phone.ts'
import { forgetSeen } from './seen.ts'
import { forgetSms, smsGuide } from './sms.ts'
import { spotifyApp, spotifyLogin } from './spotify.ts'
import { autoDone, autoSays, startAuto } from './auto.ts'
import { checkEleven } from '../voice/voices.ts'
import * as telegram from './telegram.ts'
import type { CalendarApi, MailApi } from './types.ts'
import { L, n } from '../lang.ts'

export const calendar = (): CalendarApi => (hub.demo ? demoCalendar : googleCalendar)
export const mail = (via: string): MailApi => (hub.demo ? demoMail : via === 'mailbox' ? mailbox : byPassword('gmail') ? gmailBox : gmail)

/** 应用信息填对过一次（登录成功过）就不再问；填错了、还没试成的，下次还能改 */
hub.setupFor = (e: Entry): Connector['setup'] => {
  const s = setup(e)
  const auto = s && autoSays(e.id)
  return auto ? { ...s, auto } : s
}
const setup = (e: Entry): Connector['setup'] => {
  if (hub.demo) return undefined
  if (e.app === 'google') {
    const a = googleApp()
    if (a?.ok === appKind()) return undefined
    // 没有登记过 Google 应用的，Gmail 用应用专用密码连，三步就好
    if (e.id === 'gmail' && !a) {
      const m = getSecret<Partial<Mailbox>>(oauth.tokenKey(e.id))
      const by = gmailSetup()
      return m?.email ? { ...by, fields: by.fields.map((f) => (f.id === 'email' ? { ...f, value: m.email! } : f)) } : by
    }
    const steps = e.setup!.steps.map((x) => (PUBLIC_URL ? x.replace(L('「桌面应用」', '“Desktop app”'), L(`「Web 应用」，已获授权的重定向 URI 填 ${PUBLIC_URL}/oauth/callback`, `“Web application”, add ${PUBLIC_URL}/oauth/callback under “Authorized redirect URIs”`)) : x))
    return { ...e.setup!, steps, fields: e.setup!.fields.map((f) => (!a ? f : f.secret ? { ...f, optional: true, placeholder: L('已经存着，不改就留空', 'Already saved. Leave empty to keep it') } : { ...f, value: a.clientId })) }
  }
  if (e.app === 'spotify') {
    const a = spotifyApp()
    if (a?.ok === appKind()) return undefined
    return { ...e.setup!, steps: e.setup!.steps.map((s) => (PUBLIC_URL ? s.replace('http://127.0.0.1:8787/oauth/callback', PUBLIC_URL + '/oauth/callback') : s)), fields: e.setup!.fields.map((f) => (a ? { ...f, value: a.clientId } : f)) }
  }
  if (e.id === 'mailbox') {
    const m = getSecret<Mailbox>(oauth.tokenKey(e.id))
    return m ? { ...e.setup!, fields: e.setup!.fields.map((f) => (f.secret ? f : { ...f, value: m[f.id as keyof Mailbox] })) } : e.setup
  }
  // 自己加的服务，令牌失效以后要有地方填新的
  if (e.mcp?.token && !e.setup) {
    const saved = !!getSecret<{ token?: string }>(oauth.tokenKey(e.id))?.token && hub.link(e.id).status !== 'expired'
    return { steps: [L('把这个服务给你的令牌填到下面', 'Enter the token this service gave you below')], fields: [{ id: 'token', label: L('令牌', 'Token'), secret: true, ...(saved ? { optional: true, placeholder: L('已经存着，不改就留空', 'Already saved. Leave empty to keep it') } : {}) }] }
  }
  return e.setup
}

const gmailSetup = (): NonNullable<Connector['setup']> => ({
  steps: L(
    [
      '点下面的按钮打开 Google 的「应用专用密码」页。打不开的话，先在 Google 账号的「安全性」里打开两步验证',
      '名字随便写一个，点「创建」，复制它给的 16 个字母',
      '和你的 Gmail 地址一起填到下面。不要填 Google 的登录密码',
    ],
    [
      'Use the button below to open Google’s “App passwords” page. If it does not open, first turn on “2-Step Verification” under Security in your Google Account',
      'Type any name, choose “Create” and copy the 16 letters it gives you',
      'Enter them below together with your Gmail address. Do not use your Google password',
    ],
  ),
  link: { label: L('打开应用专用密码页', 'Open App passwords'), url: 'https://myaccount.google.com/apppasswords' },
  fields: [
    { id: 'email', label: L('Gmail 地址', 'Gmail address'), placeholder: 'name@gmail.com' },
    { id: 'password', label: L('应用专用密码', 'App password'), secret: true, placeholder: 'xxxx xxxx xxxx xxxx' },
  ],
})

/** 每次登录编一个号，过期的那次不能动后来的 */
const attempts = new Map<string, number>()
const attempt = (id: string) => {
  const n = (attempts.get(id) ?? 0) + 1
  attempts.set(id, n)
  return n
}

/** 从哪里访问的服务器，用来拼演示登录页的地址 */
export interface From {
  origin: string
  /** 客户端和服务器是同一台机器 */
  local: boolean
  /** 它自己去连时：你停掉了，正在试的这一次也不算数 */
  off?: () => boolean
}

export async function connect(id: string, req: ConnectRequest, from: From): Promise<ConnectResult> {
  const e = hub.entry(id)
  if (!e) throw new Friendly(L('没有这个服务。', 'There is no such service.'), 'gone', 404)
  if (e.route === 'handoff') return { ok: true, status: 'on' }
  // 必需的权限一定在里面，不认识的去掉
  const granted = e.scopes.filter((s) => s.required || !req.granted || req.granted.includes(s.id)).map((s) => s.id)
  const f = Object.fromEntries(Object.entries(req.fields ?? {}).map(([k, v]) => [k, String(v).trim()])) as Record<string, string>
  const app = !!req.redirectBase
  if (req.redirectBase && !/^http:\/\/127\.0\.0\.1:\d{1,5}$/.test(req.redirectBase)) throw new Friendly(L('回调地址不对。', 'The callback address is not valid.'))
  const redirect = oauth.redirectFor(req.redirectBase)
  const waiting = (authUrl: string, account?: string): ConnectResult => {
    hub.setLink(id, { status: hub.connector(id)?.status === 'on' ? 'on' : 'connecting', error: undefined, ...(account ? { account } : {}) })
    linkState(id, { status: 'connecting', connectorId: id, error: undefined })
    // 登录到一半关掉 App 的，不能一直停在「正在连」
    const n = attempt(id)
    const { space } = hub
    setTimeout(() => attempts.get(id) === n && hub.space === space && cancel(id), oauth.LOGIN_TIME).unref()
    return { ok: true, status: 'connecting', authUrl }
  }

  const wanted = () => {
    if (from.off?.()) throw new Friendly(L('已经取消了，没有连。', 'It was canceled, so nothing was connected.'), 'off')
  }
  try {
    if (req.auto && !hub.demo) return startAuto(id, granted)
    if (hub.demo) {
      const back = req.redirectBase ? req.redirectBase + '/oauth/callback' : from.origin + '/oauth/callback'
      if (e.auth !== 'oauth') {
        await done(id, granted, L('演示账号', 'Demo account'))
        return { ok: true, status: 'on' }
      }
      const state = oauth.begin({ id, redirect: back, granted, app, complete: async () => L('演示账号', 'Demo account') })
      return waiting(`${from.origin}/demo/authorize?` + new URLSearchParams({ service: id, state, redirect: back, scopes: granted.join(',') }))
    }
    if (e.auth === 'oauth' && !(id === 'gmail' && f.password) && !PUBLIC_URL && !req.redirectBase && !from.local) throw new Friendly(L('服务器在另一台机器上，登录完跳不回来。给服务器配一个 https 地址，或者用 iPhone 来连。', 'The server is on another machine, so signing in cannot lead back to it. Give the server an https address, or connect from the iPhone.'), 'redirect')

    if (id === 'gmail' && (f.password || (!f.clientId && !googleApp()))) {
      if (!f.email) throw new Friendly(L('还没填 Gmail 地址。', 'The Gmail address is still empty.'), 'email')
      if (!f.password) throw new Friendly(L('还没填应用专用密码。', 'The app password is still empty.'), 'password')
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(f.email)) throw new Friendly(L('Gmail 地址写得不对。', 'This Gmail address does not look right.'), 'email')
      const box: Mailbox = { email: f.email, password: f.password.replace(/\s/g, ''), ...guess('x@gmail.com', process.env.GMAIL_IMAP, process.env.GMAIL_SMTP) }
      await checkMailbox(box, granted.includes('write'))
      wanted()
      setSecret(oauth.tokenKey(id), box)
      await done(id, granted, f.email)
      return { ok: true, status: 'on' }
    }
    if (e.app === 'google') {
      if (f.clientId) {
        if (!/\.apps\.googleusercontent\.com$/.test(f.clientId)) throw new Friendly(L('客户端 ID 应该以 .apps.googleusercontent.com 结尾。', 'The client ID should end with .apps.googleusercontent.com.'), 'clientId')
        const had = googleApp()
        const clientSecret = f.clientSecret || (had?.clientId === f.clientId ? had.clientSecret : '')
        if (!clientSecret) throw new Friendly(L('还没填客户端密钥。', 'The client secret is still empty.'), 'clientSecret')
        if (had?.clientId !== f.clientId || had.clientSecret !== clientSecret) setSecret('app:google', { clientId: f.clientId, clientSecret })
      }
      if (!googleApp()) throw new Friendly(L('先填客户端 ID 和密钥。', 'Enter the client ID and client secret first.'), 'clientId')
      return waiting(googleLogin(e, granted, redirect, app))
    }
    if (e.app === 'spotify') {
      if (f.clientId) {
        if (!/^[0-9a-f]{32}$/i.test(f.clientId)) throw new Friendly(L('Client ID 应该是 32 位的字母和数字。', 'The Client ID should be 32 letters and digits.'), 'clientId')
        if (spotifyApp()?.clientId !== f.clientId) setSecret('app:spotify', { clientId: f.clientId })
      }
      if (!spotifyApp()) throw new Friendly(L('先填 Client ID。', 'Enter the Client ID first.'), 'clientId')
      return waiting(spotifyLogin(granted, redirect, app))
    }
    if (e.mcp) {
      if (e.mcp.token && !f.token && !getSecret<{ token?: string }>(oauth.tokenKey(id))?.token) throw new Friendly(L('还没填令牌。', 'The token is still empty.'), 'token')
      const had = getSecret(oauth.tokenKey(id))
      const url = await mcp.mcpLogin(e, granted, redirect, app, f.token || getSecret<{ token?: string }>(oauth.tokenKey(id))?.token)
      if (from.off?.()) setSecret(oauth.tokenKey(id), had)
      wanted()
      if (url) return waiting(url)
      await done(id, granted)
      return { ok: true, status: 'on' }
    }
    const need = (k: string) => {
      const v = f[k]
      if (!v) throw new Friendly(L(`还没填${e.setup?.fields.find((x) => x.id === k)?.label ?? k}。`, `“${e.setup?.fields.find((x) => x.id === k)?.label ?? k}” is still empty.`), k)
      return v
    }
    let account: string | undefined
    if (id === 'mailbox') {
      const email = need('email')
      if (!/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(email)) throw new Friendly(L('邮箱地址写得不对。', 'This email address does not look right.'), 'email')
      const box: Mailbox = { email, password: need('password').replace(/\s/g, ''), ...guess(email, f.imap, f.smtp) }
      await checkMailbox(box, granted.includes('write'))
      setSecret(oauth.tokenKey(id), box)
      account = email
    } else if (id === 'homeassistant') {
      const h: Home = { url: need('url').replace(/\/+$/, ''), token: need('token') }
      if (!/^https?:\/\//.test(h.url)) h.url = 'http://' + h.url
      await homeFetch(h, '/api/')
      setSecret(oauth.tokenKey(id), h)
      account = new URL(h.url).host
    } else if (id === 'phone') {
      const t: Twilio = { accountSid: need('accountSid'), authToken: need('authToken'), from: need('from').replace(/[\s()-]/g, '') }
      await checkTwilio(t)
      setSecret(oauth.tokenKey(id), t)
      account = t.from
    } else if (id === 'pc') {
      if (!host()) throw offline()
      // 坐在电脑前的人点了同意才行。只有手机、没有电脑的人打不开
      if (!(await pc<{ allowed: boolean }>('allow', {}, { ms: 65_000 })).allowed) throw new Friendly(L('电脑上点了「不允许」。', 'It was not allowed on the PC.'))
      account = host()?.name
    } else if (id === 'notices') {
      if (!host()) throw offline()
      if (!(await pc<{ allowed: boolean }>('notices', {}, { ms: 60_000 })).allowed) throw new Friendly(L('Windows 没有让它看通知。在 Windows 设置的「隐私和安全性 → 通知」里打开，再连一次。', 'Windows did not let it see notifications. Turn it on in Windows Settings, under Privacy & security, Notifications, then connect again.'), 'denied')
      account = host()?.name
    } else if (id === 'sms') {
      return waiting(from.origin + smsGuide())
    } else if (id === 'mycall') {
      if (!host()) throw offline()
      if (!ai.deepseekKey()) throw new Friendly(L('听和说要用 DeepSeek 的语音。先在设置的 AI 里填好 DeepSeek 密钥。', 'Listening and speaking use DeepSeek’s voice service. Add a DeepSeek API key in Settings, under AI, first.'))
      const r = await pc<{ cable?: string }>('call_check')
      if (!r.cable) throw new Friendly(L('电脑上还没有虚拟声卡，它的声音送不进电话里。在电脑上点「连接」，会一步步带你装。', 'This PC has no virtual audio cable yet, so its voice cannot get into the call. Choose Connect on the PC and it takes you through the setup.'), 'no_cable')
      account = host()?.name
    } else if (id === 'elevenlabs') {
      const key = need('key').trim()
      const count = await checkEleven(key)
      account = L(`${count} 个声音`, n(count, 'voice'))
      wanted()
      setSecret(oauth.tokenKey(id), { key })
    } else if (id === 'telegram') {
      const r = await telegram.telegramConnect(need('token'))
      if (from.off?.()) {
        telegram.telegramForget()
        if (hub.isOn(id)) hub.setLink(id, { status: 'expired' })
      }
      wanted()
      return waiting(r.url, r.name)
    }
    await done(id, granted, account)
    return { ok: true, status: 'on' }
  } catch (err) {
    if (!(err instanceof Friendly)) console.error(`[连接 ${id}]`, err)
    const message = err instanceof Friendly ? err.message : L(`没连上：${String((err as Error)?.message ?? err).slice(0, 120)}`, `It did not connect: ${String((err as Error)?.message ?? err).slice(0, 120)}`)
    const field = err instanceof Friendly ? err.code : undefined
    if (!from.off?.()) linkState(id, { status: 'failed', error: message })
    return { ok: false, error: message, ...(field && (hub.setupFor(e) ?? e.setup)?.fields.some((x) => x.id === field) ? { field } : {}) }
  }
}

async function done(id: string, granted: string[], account?: string) {
  attempt(id)
  const was = hub.link(id).account
  if (!hub.demo && account && was && account !== was) forgetSeen(id)
  const name = hub.setLink(id, { status: 'on', granted, since: Date.now(), error: undefined, ...(account ? { account } : {}) }).name
  autoDone(id)
  hub.log({ kind: 'perm', title: L(`连接了${/^[A-Za-z]/.test(name) ? ' ' : ''}${name}`, `Connected ${name}`), connectorId: id, ...(account ? { detail: account } : {}) })
  hub.appChanged(id)
  for (const f of onLinked) f(id)
  // 对话接着往下做，不让授权页等着：等着它的那一步可能要跑一分钟
  void linked(id).catch((e) => console.error('[接着做]', e))
}
onBound.push((name) => void done('telegram', ['write'], name))
onSms.push(() => {
  if (!hub.demo && !hub.isOn('sms')) void done('sms', ['read'], 'iPhone')
})

/** 登录页跳回来了 */
export async function callback(q: URLSearchParams): Promise<{ ok: boolean; name: string; message?: string; app: boolean }> {
  const p = oauth.take(q.get('state') ?? '')
  if (!p) return { ok: false, name: '', message: L('这个登录链接已经过期了，回到 App 里再点一次「连接」。', 'This sign-in link has expired. Go back to the app and choose Connect again.'), app: false }
  const e = hub.entry(p.id)
  const name = e?.name ?? ''
  const bad = (message: string) => {
    attempt(p.id)
    const had = hub.connector(p.id)?.since
    if (hub.connector(p.id)?.status === 'connecting') hub.setLink(p.id, { status: had ? 'expired' : 'off', error: message })
    linkState(p.id, { status: 'failed', error: message })
    autoDone(p.id, true)
    return { ok: false, name, message, app: p.app }
  }
  if (q.get('error')) return bad(q.get('error') === 'access_denied' ? L('你在登录页点了拒绝。', 'You declined on the sign-in page.') : L(`对方返回：${q.get('error_description') ?? q.get('error')}`, `The service answered: ${q.get('error_description') ?? q.get('error')}`))
  const code = q.get('code')
  if (!code) return bad(L('登录页没有返回授权码，再试一次。', 'The sign-in page did not send back a code. Try again.'))
  try {
    const account = await p.complete(code)
    await done(p.id, p.granted, account)
    return { ok: true, name, app: p.app }
  } catch (err) {
    console.error(`[登录 ${p.id}]`, err)
    // 应用信息填错了，清掉让你重新填
    if ((err as Friendly).code === 'client' && e?.app) {
      setSecret('app:' + e.app, undefined)
      hub.setLink(p.id, {})
      hub.appChanged(p.id)
    }
    return bad(err instanceof Friendly ? err.message : L('没连上，再试一次。', 'It did not connect. Try again.'))
  }
}

export function cancel(id: string) {
  if (hub.linking === id) {
    autoDone(id, true)
    tell('刚才那次连接取消了。不要接着连了，也不用回答，回复 <silent/>。', { quiet: true })
  }
  oauth.forget(id)
  attempt(id)
  const c = hub.connector(id)
  if (c?.status === 'connecting') {
    if (id === 'telegram') telegram.telegramForget()
    hub.setLink(id, { status: c.since ? 'expired' : 'off' })
  }
  // 本来就连着、只是不想加权限的，不能说成过期
  linkState(id, { status: c?.status !== 'on' && c?.since ? 'expired' : 'idle', error: undefined })
}

export async function disconnect(id: string) {
  const e = hub.entry(id)
  if (!e || e.route === 'handoff') throw new Friendly(L('这个服务不用断开。', 'This service does not need disconnecting.'))
  if (!hub.demo) {
    if (e.app === 'google' && !byPassword(id)) await googleLogout(id)
    if (e.mcp) mcp.mcpForget(id)
    if (id === 'telegram') telegram.telegramForget()
    if (id === 'sms') forgetSms()
    if (id === 'notices') forgetNotices()
    setSecret(oauth.tokenKey(id), undefined)
    forgetSeen(id)
    // 同一份应用信息没有别的服务在用了：下次连接时再给你看一眼，能改
    const app = e.app && getSecret<{ ok?: string }>('app:' + e.app)
    if (app && !hub.connectors().some((c) => c.id !== id && hub.entry(c.id)?.app === e.app && c.status === 'on')) setSecret('app:' + e.app, { ...app, ok: undefined })
  }
  hub.setLink(id, { status: 'off', granted: [], account: undefined, since: undefined, error: undefined })
  hub.appChanged(id)
  for (const g of hub.grants()) if (g.connectorId === id) hub.revoke(g.key)
  hub.log({ kind: 'perm', title: L(`断开了${/^[A-Za-z]/.test(e.name) ? ' ' : ''}${e.name}`, `Disconnected ${e.name}`), connectorId: id })
}

export function change(id: string, p: { granted?: unknown; ask?: unknown; events?: unknown }): Connector {
  const c = hub.connector(id)
  if (!c) throw new Friendly(L('没有这个服务。', 'There is no such service.'), 'gone', 404)
  const next: Parameters<typeof hub.setLink>[1] = {}
  if (Array.isArray(p.granted)) {
    // 在这里只能收回权限；要增加的话，对方那边也得重新同意
    const more = p.granted.some((s) => !c.granted.includes(String(s)))
    if (more && c.auth === 'oauth' && c.route === 'direct' && !hub.demo) throw new Friendly(L('要增加权限，得先断开再重新连接。', 'To add permissions, disconnect and connect again.'), 'reconnect')
    next.granted = c.scopes.filter((s) => s.required || (p.granted as unknown[]).includes(s.id)).map((s) => s.id)
  }
  if (p.ask === 'some' || p.ask === 'always') next.ask = p.ask
  if (typeof p.events === 'boolean') next.events = p.events
  return hub.setLink(id, next)
}

/** 加你自己的 MCP 服务 */
export function addCustom(name: string, url: string, token?: string): Connector {
  let u: URL
  try {
    u = new URL(url.trim())
  } catch {
    throw new Friendly(L('地址写得不对，要以 https:// 开头。', 'This address does not look right. It has to start with https://.'), 'url')
  }
  if (!/^https?:$/.test(u.protocol)) throw new Friendly(L('地址要以 https:// 开头。', 'The address has to start with https://.'), 'url')
  if (!name.trim()) throw new Friendly(L('给它起个名字。', 'Give it a name.'), 'name')
  const id = uid('x')
  hub.db.customs.put({ id, name: name.trim().slice(0, 40), url: u.href, token: !!token })
  if (token) setSecret(oauth.tokenKey(id), { token })
  return hub.setLink(id, {})
}
export function removeCustom(id: string) {
  if (!hub.db.customs.get(id)) throw new Friendly(L('这个服务不能删除。', 'This service cannot be removed.'))
  attempt(id)
  mcp.mcpForget(id)
  setSecret(oauth.tokenKey(id), undefined)
  for (const g of hub.grants()) if (g.connectorId === id) hub.revoke(g.key)
  hub.db.links.delete(id)
  hub.db.customs.delete(id)
  hub.emit({ type: 'connectorRemoved', id })
}

/** 重启以后，没走完的登录都作废 */
export function recoverLinks() {
  for (const l of hub.db.links.all()) if (l.status === 'connecting') hub.setLink(l.id, { status: l.since ? 'expired' : 'off' })
}
