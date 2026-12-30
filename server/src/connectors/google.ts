import { ENABLE } from '../catalog.ts'
import MailComposer from 'nodemailer/lib/mail-composer/index.js'
import type { Entry } from '../catalog.ts'
import { PUBLIC_URL } from '../config.ts'
import { getSecret, setSecret } from '../db.ts'
import { Friendly, hub } from '../hub.ts'
import { decodeHtml, fromWall, htmlToText, inBatches, isoDay, isoLocal, noAnswer } from '../util.ts'
import { access, begin, LIMITS, pkce, requestToken, tokenKey, type Token } from './oauth.ts'
import { type CalendarApi, type CalendarEvent, guardMail, type Mail, type MailApi, type MailHead, type RawMail } from './types.ts'
import { L } from '../lang.ts'

const TOKEN_URL = process.env.GOOGLE_TOKEN_URL || 'https://oauth2.googleapis.com/token'
const AUTH_URL = process.env.GOOGLE_AUTH_URL || 'https://accounts.google.com/o/oauth2/v2/auth'
/** 测试时换成假的服务 */
const API = process.env.GOOGLE_API_URL || 'https://www.googleapis.com'
const GMAIL = process.env.GOOGLE_API_URL || 'https://gmail.googleapis.com'

export interface GoogleApp {
  clientId: string
  clientSecret: string
}
/** 登录成功过一次才算填对了。换了回调方式（家里 → 公网）要用另一种客户端，得重新填 */
export const appKind = () => PUBLIC_URL || 'local'
export const googleApp = (): (GoogleApp & { ok?: string }) | undefined =>
  getSecret<GoogleApp & { ok?: string }>('app:google') ??
  (process.env.GOOGLE_CLIENT_ID ? { clientId: process.env.GOOGLE_CLIENT_ID, clientSecret: process.env.GOOGLE_CLIENT_SECRET ?? '', ok: appKind() } : undefined)

export function googleLogin(e: Entry, granted: string[], redirect: string, app: boolean): string {
  const a = googleApp()!
  const { verifier, challenge } = pkce()
  const scopes = ['openid', 'email', ...e.google!.read, ...(granted.includes('write') ? (e.google!.write ?? []) : [])]
  const state = begin({
    id: e.id,
    redirect,
    granted,
    app,
    async complete(code) {
      const t = await requestToken(TOKEN_URL, { grant_type: 'authorization_code', code, client_id: a.clientId, client_secret: a.clientSecret, redirect_uri: redirect, code_verifier: verifier })
      if (a.ok !== appKind()) setSecret('app:google', { clientId: a.clientId, clientSecret: a.clientSecret, ok: appKind() })
      const got = new Set(t.scope?.split(' ') ?? scopes)
      // Google 的同意页上每一项都能单独取消勾选
      if (e.google!.read.some((s) => !got.has(s))) throw new Friendly(L('Google 的页面上没有勾选查看权限，再连一次，把每一项都勾上。', 'The permission to view was not ticked on Google’s page. Connect again and tick every box.'), 'scope')
      this.granted = ['read', ...(e.google!.write?.length && e.google!.write.every((s) => got.has(s)) ? ['write'] : [])]
      setSecret(tokenKey(e.id), t)
      const me = await fetch(API + '/oauth2/v3/userinfo', { headers: { authorization: `Bearer ${t.access}` } }).then((r) => (r.ok ? (r.json() as Promise<{ email?: string }>) : { email: undefined }))
      return me.email
    },
  })
  const u = new URL(AUTH_URL)
  u.search = new URLSearchParams({ client_id: a.clientId, redirect_uri: redirect, response_type: 'code', scope: scopes.join(' '), access_type: 'offline', prompt: 'consent', state, code_challenge: challenge, code_challenge_method: 'S256' }).toString()
  return u.href
}

/** 收回授权。Google 会把同一个应用的授权一起收回，所以还有别的 Google 服务连着时只删本地的 */
export async function googleLogout(id: string) {
  const t = getSecret<Token>(tokenKey(id))
  const others = ['googlecalendar', 'gmail', 'googledrive'].some((x) => x !== id && hub.isOn(x))
  if (t && !others) await fetch(process.env.GOOGLE_REVOKE_URL || 'https://oauth2.googleapis.com/revoke', { method: 'POST', body: new URLSearchParams({ token: t.refresh ?? t.access }), signal: AbortSignal.timeout(8000) }).catch(() => {})
}

async function call<T>(id: string, url: string, init: RequestInit = {}, raw = false): Promise<T> {
  const token = await access(id, (refresh) => {
    const a = googleApp()
    if (!a) throw new Friendly(L('Google 的客户端信息不见了，重新填一次。', 'The Google client details are gone. Enter them again.'), 'expired')
    return requestToken(TOKEN_URL, { grant_type: 'refresh_token', refresh_token: refresh, client_id: a.clientId, client_secret: a.clientSecret }).catch((e: Friendly) => {
      if (e.code !== 'client') throw e
      // 在 Google 那边删掉或换过密钥：重新连接时要能重新填
      setSecret('app:google', { clientId: a.clientId, clientSecret: a.clientSecret })
      hub.appChanged(id)
      throw new Friendly(L('Google 的客户端 ID 或密钥失效了。', 'The Google client ID or client secret no longer works.'), 'expired')
    })
  })
  const writes = !!init.method
  const failed = (e: unknown) => {
    throw writes ? noAnswer(e, 'Google') : new Friendly(L('连不上 Google，过一会儿再试。', 'Google cannot be reached. Try again in a moment.'), 'network')
  }
  const r = await fetch(url, { ...init, headers: { authorization: `Bearer ${token}`, ...(init.body ? { 'content-type': 'application/json' } : {}) }, signal: AbortSignal.timeout(LIMITS.google) }).catch(failed)
  if (r.status === 401) throw new Friendly(L('登录过期了。', 'The sign-in has expired.'), 'expired')
  if (!r.ok) {
    const m = ((await r.json().catch(() => ({}))) as any)?.error?.message ?? r.statusText
    if (/has not been used in project|is disabled/.test(m)) throw new Friendly(L('这个 Google 项目还没启用对应的接口，或者刚启用还没生效（要等几分钟）。没启用的话，打开这里点启用：', 'This Google project has not enabled the API it needs, or it was just enabled and needs a few minutes. If it is not enabled, open this page and choose Enable: ') + ENABLE)
    if (r.status === 403 && /scope|permission/i.test(m)) throw new Friendly(L('没有这项权限，断开后重新连接，把权限都勾上。', 'This permission is missing. Disconnect, connect again and tick every box.'))
    if (r.status === 404 || r.status === 410) throw new Friendly(L('没有找到这一项，可能已经删掉了。', 'This item was not found. It may have been deleted.'), 'gone')
    throw new Friendly(L(`Google 返回：${m}`, `Google answered: ${m}`))
  }
  return (raw ? Buffer.from(await r.arrayBuffer().catch(failed)) : r.status === 204 ? undefined : await r.json().catch(failed)) as T
}

// ---------- 日历 ----------
interface GEvent {
  id: string
  status: string
  summary?: string
  location?: string
  description?: string
  created?: string
  start?: { dateTime?: string; date?: string }
  end?: { dateTime?: string; date?: string }
  attendees?: { email: string; displayName?: string; responseStatus?: string; self?: boolean }[]
}
const CAL = API + '/calendar/v3'
const split = (id: string) => {
  const i = id.indexOf('@@')
  return i < 0 ? { cal: 'primary', ev: id } : { cal: id.slice(i + 2), ev: id.slice(0, i) }
}
const path = (id: string) => `${CAL}/calendars/${encodeURIComponent(split(id).cal)}/events/${encodeURIComponent(split(id).ev)}`
const day = (s: string) => {
  const [y, m, d] = s.split('-').map(Number) as [number, number, number]
  return { y, m, d }
}
function toEvent(e: GEvent, cal: string, name?: string): CalendarEvent {
  const allDay = !!e.start?.date
  // 取消了的重复日程可能连时间都不给
  const ms = (x: GEvent['start']) => (x?.dateTime ? Date.parse(x.dateTime) : x?.date ? ((d) => fromWall(d.y, d.m, d.d))(day(x.date)) : 0)
  return {
    id: cal === 'primary' ? e.id : `${e.id}@@${cal}`,
    title: e.summary || L('（没有标题）', '(no title)'),
    start: ms(e.start),
    end: ms(e.end),
    allDay,
    location: e.location,
    note: e.description && htmlToText(e.description).text.slice(0, 500),
    calendar: name,
    people: e.attendees?.filter((a) => !a.self).map((a) => a.displayName || a.email).slice(0, 10),
    ...(e.status === 'cancelled' ? { gone: 'cancelled' as const } : e.attendees?.some((a) => a.self && a.responseStatus === 'declined') ? { gone: 'declined' as const } : {}),
    ...(e.created ? { created: Date.parse(e.created) } : {}),
  }
}
const when = (ms: number, allDay?: boolean) => (allDay ? { date: isoDay(ms), dateTime: null } : { dateTime: isoLocal(ms) + ':00', timeZone: hub.prefs.timezone, date: null })

export const googleCalendar: CalendarApi = {
  async list(from, to, query) {
    const cals = await call<{ items: { id: string; summary: string; primary?: boolean; selected?: boolean }[] }>('googlecalendar', CAL + '/users/me/calendarList?maxResults=50')
    const use = cals.items.filter((c) => c.primary || c.selected).sort((a, b) => Number(!!b.primary) - Number(!!a.primary)).slice(0, 12)
    const failed: { id: string; name: string }[] = []
    const lists = await Promise.all(
      use.map(async (c) => {
        const u = new URL(`${CAL}/calendars/${encodeURIComponent(c.primary ? 'primary' : c.id)}/events`)
        const items: GEvent[] = []
        try {
          for (let page: string | undefined = ''; page !== undefined; ) {
            u.search = new URLSearchParams({ timeMin: new Date(from).toISOString(), timeMax: new Date(to).toISOString(), singleEvents: 'true', orderBy: 'startTime', maxResults: '2500', ...(query ? { q: query } : {}), ...(page ? { pageToken: page } : {}) }).toString()
            const r: { items?: GEvent[]; nextPageToken?: string } = await call('googlecalendar', u.href)
            items.push(...(r.items ?? []))
            page = r.nextPageToken || undefined
          }
        } catch (e) {
          // 一个订阅的日历打不开，不影响其他的，但要说出来，不能当成没有日程
          if (c.primary || (e as Friendly).code === 'expired') throw e
          failed.push({ id: c.id, name: c.summary })
          return []
        }
        return items.map((e) => toEvent(e, c.primary ? 'primary' : c.id, c.primary ? undefined : c.summary)).filter((e) => !e.gone)
      }),
    )
    return { events: lists.flat().sort((a, b) => a.start - b.start), failed, read: use.filter((c) => !failed.some((f) => f.id === c.id)).map((c) => (c.primary ? 'primary' : c.id)) }
  },
  get: async (id) => toEvent(await call<GEvent>('googlecalendar', path(id)), split(id).cal),
  async create(e) {
    const r = await call<GEvent>('googlecalendar', CAL + '/calendars/primary/events', { method: 'POST', body: JSON.stringify({ summary: e.title, location: e.location, description: e.note, start: when(e.start, e.allDay), end: when(e.end, e.allDay) }) })
    return toEvent(r, 'primary')
  },
  async update(id, e) {
    const body = {
      ...(e.title !== undefined ? { summary: e.title } : {}),
      ...(e.location !== undefined ? { location: e.location } : {}),
      ...(e.note !== undefined ? { description: e.note } : {}),
      ...(e.start !== undefined ? { start: when(e.start, e.allDay) } : {}),
      ...(e.end !== undefined ? { end: when(e.end, e.allDay) } : {}),
    }
    return toEvent(await call<GEvent>('googlecalendar', path(id), { method: 'PATCH', body: JSON.stringify(body) }), split(id).cal)
  },
  remove: (id) => call('googlecalendar', path(id), { method: 'DELETE' }),
}

// ---------- 邮件 ----------
interface GMessage {
  id: string
  threadId: string
  snippet: string
  internalDate: string
  labelIds?: string[]
  payload: GPart & { headers: { name: string; value: string }[] }
}
interface GPart {
  mimeType: string
  filename?: string
  body?: { data?: string; size?: number }
  parts?: GPart[]
}
const G = GMAIL + '/gmail/v1/users/me'
const head = (m: GMessage, n: string) => m.payload.headers.find((h) => h.name.toLowerCase() === n)?.value ?? ''
const toHead = (m: GMessage): MailHead =>
  guardMail({ id: m.id, from: head(m, 'from'), to: head(m, 'to'), subject: head(m, 'subject') || L('（没有主题）', '(no subject)'), at: Number(m.internalDate), unread: !!m.labelIds?.includes('UNREAD'), snippet: decodeHtml(m.snippet), bulk: !!head(m, 'list-unsubscribe') || !!m.labelIds?.some((l) => /PROMOTIONS|SOCIAL|FORUMS/.test(l)) })

function textOf(m: GMessage): { body: string; files: string[] } {
  const parts: GPart[] = []
  const walk = (p: GPart) => (parts.push(p), p.parts?.forEach(walk))
  walk(m.payload)
  const text = (t: string) => parts.filter((p) => p.mimeType === t && !p.filename && p.body?.data).map((p) => Buffer.from(p.body!.data!, 'base64url').toString('utf8')).join('\n')
  return { body: text('text/plain').trim() || htmlToText(text('text/html')).text, files: parts.filter((p) => p.filename).map((p) => p.filename!) }
}

export const gmail: MailApi = {
  async search({ query = '', unread, from, after, limit = 10 }) {
    const q = [query, unread && 'is:unread', from && `from:(${from})`, after && `after:${Math.floor(after / 1000)}`, !query && !from && 'in:inbox'].filter(Boolean).join(' ')
    const r = await call<{ messages?: { id: string }[] }>('gmail', `${G}/messages?${new URLSearchParams({ q, maxResults: String(Math.min(limit, 100)) })}`)
    const heads = ['From', 'To', 'Subject', 'List-Unsubscribe'].map((h) => '&metadataHeaders=' + h).join('')
    return inBatches(r.messages ?? [], 15, async (m) => toHead(await call<GMessage>('gmail', `${G}/messages/${m.id}?format=metadata${heads}`)))
  },
  async read(id) {
    const m = await call<GMessage>('gmail', `${G}/messages/${encodeURIComponent(id)}?format=full`)
    return guardMail<Mail>({ ...toHead(m), ...textOf(m) })
  },
  async raw(since) {
    const seen = new Set<string>()
    return {
      async next() {
        const r = await call<{ messages?: { id: string }[] }>('gmail', `${G}/messages?${new URLSearchParams({ q: `after:${Math.floor(since / 1000)}`, maxResults: '15', includeSpamTrash: 'false' })}`)
        const ids = (r.messages ?? []).filter((m) => !seen.has(m.id))
        return inBatches(ids, 5, async ({ id }): Promise<RawMail> => {
          const m = await call<GMessage>('gmail', `${G}/messages/${id}?format=full`)
          seen.add(id)
          return { id, from: head(m, 'from'), subject: head(m, 'subject'), text: textOf(m).body, at: Number(m.internalDate) }
        })
      },
      close: async () => {},
    }
  },
  async send({ to, subject, body, replyTo }) {
    let thread: { threadId?: string; inReplyTo?: string; references?: string } = {}
    if (replyTo) {
      const m = await call<GMessage>('gmail', `${G}/messages/${encodeURIComponent(replyTo)}?format=metadata&metadataHeaders=Message-ID&metadataHeaders=References`)
      const mid = head(m, 'message-id')
      thread = { threadId: m.threadId, inReplyTo: mid, references: `${head(m, 'references')} ${mid}`.trim() }
    }
    const raw = await new MailComposer({ to, subject, text: body, inReplyTo: thread.inReplyTo, references: thread.references }).compile().build()
    await call('gmail', G + '/messages/send', { method: 'POST', body: JSON.stringify({ raw: raw.toString('base64url'), threadId: thread.threadId }) })
  },
}

// ---------- 云端硬盘 ----------
interface GFile {
  id: string
  name: string
  mimeType: string
  modifiedTime: string
  size?: string
  webViewLink?: string
}
const DRIVE = API + '/drive/v3'
export const drive = {
  async search(query: string, limit = 10): Promise<GFile[]> {
    const safe = query.replace(/\\/g, '\\\\').replace(/'/g, "\\'")
    const q = `trashed = false${safe ? ` and (name contains '${safe}' or fullText contains '${safe}')` : ''}`
    const r = await call<{ files: GFile[] }>('googledrive', `${DRIVE}/files?${new URLSearchParams({ q, pageSize: String(Math.min(limit, 30)), fields: 'files(id,name,mimeType,modifiedTime,size,webViewLink)', ...(safe ? {} : { orderBy: 'modifiedTime desc' }) })}`)
    return r.files
  },
  async read(id: string): Promise<{ file: GFile; data: Buffer; mime: string }> {
    const file = await call<GFile>('googledrive', `${DRIVE}/files/${encodeURIComponent(id)}?fields=id,name,mimeType,modifiedTime,size,webViewLink`)
    const as: Record<string, string> = {
      'application/vnd.google-apps.document': 'text/plain',
      // 导出成 CSV 只有第一张工作表，要用 xlsx 才全
      'application/vnd.google-apps.spreadsheet': 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
      'application/vnd.google-apps.presentation': 'text/plain',
    }
    const mime = as[file.mimeType]
    if (!mime && file.mimeType.startsWith('application/vnd.google-apps')) throw new Friendly(L('这种 Google 文件没有文字可读。', 'This kind of Google file has no text to read.'))
    if (Number(file.size) > 20_000_000) throw new Friendly(L('文件太大了，超过 20 MB。', 'The file is too large, over 20 MB.'))
    const data = await call<Buffer>('googledrive', mime ? `${DRIVE}/files/${encodeURIComponent(id)}/export?mimeType=${encodeURIComponent(mime)}` : `${DRIVE}/files/${encodeURIComponent(id)}?alt=media`, {}, true)
    return { file, data, mime: mime ?? file.mimeType }
  },
}
