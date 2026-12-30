import { ImapFlow, type SearchObject } from 'imapflow'
import { simpleParser } from 'mailparser'
import nodemailer from 'nodemailer'
import { VERSION } from '../config.ts'
import { getSecret } from '../db.ts'
import { Friendly } from '../hub.ts'
import { DAY, htmlToText, noAnswer } from '../util.ts'
import { tokenKey } from './oauth.ts'
import { guardMail, type Mail, type MailApi, type MailHead, type RawBox, type RawMail } from './types.ts'
import { L } from '../lang.ts'

export interface Mailbox {
  email: string
  password: string
  imap: string
  smtp: string
}

/** 常见邮箱的服务器：IMAP，SMTP */
const KNOWN: Record<string, [string, string]> = {
  'qq.com': ['imap.qq.com', 'smtp.qq.com'],
  'foxmail.com': ['imap.qq.com', 'smtp.qq.com'],
  '163.com': ['imap.163.com', 'smtp.163.com'],
  '126.com': ['imap.126.com', 'smtp.126.com'],
  'yeah.net': ['imap.yeah.net', 'smtp.yeah.net'],
  'sina.com': ['imap.sina.com', 'smtp.sina.com'],
  'aliyun.com': ['imap.aliyun.com', 'smtp.aliyun.com'],
  'gmail.com': ['imap.gmail.com', 'smtp.gmail.com'],
  'icloud.com': ['imap.mail.me.com', 'smtp.mail.me.com:587'],
  'me.com': ['imap.mail.me.com', 'smtp.mail.me.com:587'],
  'yahoo.com': ['imap.mail.yahoo.com', 'smtp.mail.yahoo.com'],
}

export function guess(email: string, imap = '', smtp = ''): { imap: string; smtp: string } {
  const domain = email.split('@')[1]?.toLowerCase() ?? ''
  if (/^(outlook|hotmail|live|msn)\./.test(domain)) throw new Friendly(L('Outlook 邮箱不再接受密码登录，暂时连不了。', 'Outlook no longer accepts passwords from other apps, so it cannot be connected for now.'), 'email')
  const k = KNOWN[domain]
  return { imap: imap || k?.[0] || 'imap.' + domain, smtp: smtp || k?.[1] || 'smtp.' + domain }
}

const host = (s: string, port: number) => {
  const [h, p] = s.replace(/^\w+:\/\//, '').split(':')
  return { host: h!, port: Number(p) || port }
}
/** 只有测试用的本机服务器才允许不加密 */
const plain = (h: string) => h === '127.0.0.1' || h === 'localhost'

/** 填的是哪个连接器的授权码：Gmail 用应用专用密码连时，走的也是这里 */
type Saved = Mailbox & { saved?: string }
const refused = new Map<string, number>()
async function dial(box: Saved): Promise<ImapFlow> {
  const s = host(box.imap, 993)
  const c = new ImapFlow({
    ...s,
    secure: s.port === 993,
    ...(plain(s.host) ? {} : { doSTARTTLS: s.port === 993 ? undefined : true }),
    auth: { user: box.email, pass: box.password },
    // 163、126 要求客户端报名字，否则会拒绝
    clientInfo: { name: 'OpenSync', version: VERSION },
    logger: false,
    connectionTimeout: 15_000,
    socketTimeout: 40_000,
  })
  c.on('error', () => {})
  try {
    await c.connect()
  } catch (e) {
    const x = e as { authenticationFailed?: boolean; serverResponseCode?: string; message: string }
    if (x.authenticationFailed) {
      // 已经连上的，「连得太多」也会这样拒绝，所以没有明说密码不对时，连着三次才算失效
      const n = (refused.get(box.email) ?? 0) + 1
      refused.set(box.email, n)
      const dead = n >= 3 || x.serverResponseCode === 'AUTHENTICATIONFAILED'
      if (box.saved) throw dead ? new Friendly(L('邮箱的授权码失效了。', 'The app password for this mailbox no longer works.'), 'expired') : new Friendly(L('邮箱服务器暂时没有让登录，过一会儿再试。', 'The mail server is not letting it sign in right now. Try again in a moment.'), 'busy')
      throw new Friendly(isGmail(box) ? L('Gmail 没有接受。要填 16 个字母的「应用专用密码」，不是 Google 的登录密码；没有的话先打开两步验证再创建。', 'Gmail did not accept it. It has to be a 16-letter app password, not your Google password. If you have none, turn on 2-Step Verification first, then create one.') : L('邮箱没有接受这个授权码。确认已经打开 IMAP，而且填的是授权码，不是登录密码。', 'The mailbox did not accept this app password. Check that IMAP is on, and that this is an app password, not the one you sign in with.'), 'password')
    }
    throw new Friendly(L(`连不上邮箱服务器 ${s.host}。`, `The mail server ${s.host} cannot be reached.`), 'imap')
  }
  refused.delete(box.email)
  return c
}
const isGmail = (box: Mailbox) => host(box.imap, 993).host === 'imap.gmail.com'
async function withImap<T>(box: Saved, f: (c: ImapFlow) => Promise<T>): Promise<T> {
  const c = await dial(box)
  try {
    await c.mailboxOpen('INBOX', { readOnly: true })
    return await f(c)
  } finally {
    await c.logout().catch(() => c.close())
  }
}

const smtp = (box: Mailbox) => {
  const s = host(box.smtp, 465)
  return nodemailer.createTransport({ ...s, secure: s.port === 465, requireTLS: s.port !== 465 && !plain(s.host), auth: { user: box.email, pass: box.password }, connectionTimeout: 15_000 })
}

/** 真的登录一次收件和发件，都通过才算连上 */
export async function checkMailbox(box: Mailbox, send: boolean) {
  await withImap(box, async () => {})
  if (send)
    await smtp(box)
      .verify()
      .catch(() => {
        throw new Friendly(L(`收件没问题，但连不上发件服务器 ${host(box.smtp, 465).host}。`, `Receiving works, but the outgoing mail server ${host(box.smtp, 465).host} cannot be reached.`), 'smtp')
      })
}

const savedAs = (id: string) => (): Saved => {
  const b = getSecret<Mailbox>(tokenKey(id))
  if (!b?.password) throw new Friendly(L('还没连接。', 'Not connected yet.'), 'expired')
  return { ...b, saved: id }
}
/** Gmail 是用应用专用密码连的，不是登录授权 */
export const byPassword = (id: string) => !!getSecret<Partial<Mailbox>>(tokenKey(id))?.password
const addr = (a?: { name?: string; address?: string }[]) => (a ?? []).map((x) => (x.name ? `${x.name} <${x.address}>` : x.address)).join(', ')

const imapMail = (saved: () => Saved): MailApi => ({
  search: ({ query, unread, from, after, limit = 10 }) =>
    withImap(saved(), async (c) => {
      const s: SearchObject = { ...(unread ? { seen: false } : {}), ...(from ? { from } : {}), ...(after ? { since: new Date(after - DAY) } : {}) }
      if (query) s.or = [{ subject: query }, { from: query }, { body: query }]
      if (!Object.keys(s).length) s.all = true
      let ids = await c.search(s, { uid: true })
      let near: ((m: MailHead) => boolean) | undefined
      if (!ids) {
        // 有的服务器不认中文搜索，会直接拒绝。退一步：取最近的，在这边比主题和发件人
        ids = (await c.search(unread ? { seen: false } : { since: new Date((after ?? Date.now() - 90 * DAY) - DAY) }, { uid: true })) || []
        const has = (m: MailHead, w?: string) => !w || (m.from + ' ' + m.subject).toLowerCase().includes(w.toLowerCase())
        near = (m) => has(m, query) && has(m, from)
      }
      const out: MailHead[] = []
      const note = near && `这个邮箱服务器不支持搜中文，只比对了${unread ? '未读邮件' : after ? '这段时间' : '最近 90 天'}里最新 300 封的发件人和主题，正文和更早的都没有看。要告诉用户没有找全。`
      const last = ids.slice(near ? -300 : -Math.min(limit * (after ? 3 : 1), 300))
      if (!last.length) return Object.assign(out, { note })
      for await (const m of c.fetch(last, { envelope: true, flags: true, internalDate: true, headers: ['list-unsubscribe'] }, { uid: true })) {
        const at = new Date(m.internalDate ?? m.envelope?.date ?? 0).getTime()
        if (after && at < after) continue
        const h: MailHead = { id: String(m.uid), from: addr(m.envelope?.from), to: addr(m.envelope?.to), subject: m.envelope?.subject || L('（没有主题）', '(no subject)'), at, unread: !m.flags?.has('\\Seen'), snippet: '', bulk: !!m.headers?.length && /list-unsubscribe/i.test(m.headers.toString()) }
        if (!near || near(h)) out.push(guardMail(h))
      }
      return Object.assign(out.sort((a, b) => b.at - a.at).slice(0, limit), { note })
    }),
  read: (id) =>
    withImap(saved(), async (c) => {
      const m = await c.fetchOne(id, { source: true, flags: true, internalDate: true }, { uid: true })
      if (!m || !m.source) throw new Friendly(L('没有找到这封邮件，可能已经删掉了。', 'This email was not found. It may have been deleted.'), 'gone')
      const p = await simpleParser(m.source)
      const text = (x?: typeof p.to) => (Array.isArray(x) ? x : x ? [x] : []).map((a) => a.text).join(', ')
      const body = (p.text || htmlToText(p.html || '').text).trim()
      return guardMail<Mail>({ id, from: p.from?.text ?? '', to: text(p.to), subject: p.subject || L('（没有主题）', '(no subject)'), at: (p.date ?? new Date()).getTime(), unread: !m.flags?.has('\\Seen'), snippet: body.slice(0, 200), body, files: p.attachments.filter((a) => a.filename).map((a) => a.filename!) })
    }),
  async send({ to, subject, body, replyTo }) {
    const box = saved()
    let thread = {}
    if (replyTo)
      thread = await withImap(box, async (c) => {
        const m = await c.fetchOne(replyTo, { envelope: true, headers: ['references'] }, { uid: true })
        if (!m || !m.envelope?.messageId) return {}
        const refs = m.headers?.toString().replace(/^references:/i, '').replace(/\s+/g, ' ').trim()
        return { inReplyTo: m.envelope.messageId, references: `${refs ?? ''} ${m.envelope.messageId}`.trim() }
      })
    try {
      await smtp(box).sendMail({ from: box.email, to, subject, text: body, ...thread })
    } catch (e) {
      const x = e as { code?: string; responseCode?: number; command?: string; response?: string; message: string }
      if (x.code === 'EAUTH' || x.responseCode === 535) {
        // 可能是授权码失效，也可能只是发得太多被限制。收件那边登录一次就知道了
        await withImap(box, async () => {})
        throw new Friendly(L('发件服务器没有让登录，过一会儿再试，或在邮箱设置里确认打开了 SMTP。', 'The outgoing mail server did not let it sign in. Try again in a moment, or check in your mailbox settings that SMTP is on.'))
      }
      // 还没打上招呼的，肯定没发；后面才断的，对方可能已经收下了
      if (['ETIMEDOUT', 'ESOCKET', 'ECONNECTION', 'EDNS', 'ETLS'].includes(x.code ?? '')) throw /connection timeout|greeting/i.test(x.message) || ['EDNS', 'ETLS'].includes(x.code!) ? new Friendly(L(`连不上发件服务器 ${host(box.smtp, 465).host}。`, `The outgoing mail server ${host(box.smtp, 465).host} cannot be reached.`), 'network') : noAnswer(e, L(`发件服务器 ${host(box.smtp, 465).host}`, `The outgoing mail server ${host(box.smtp, 465).host}`))
      throw new Friendly(L(`发件服务器没有接受：${(x.response ?? x.message).slice(0, 200)}`, `The outgoing mail server did not accept it: ${(x.response ?? x.message).slice(0, 200)}`))
    }
  },
  async raw(since): Promise<RawBox> {
    const c = await dial(saved())
    const seen = new Set<number>()
    try {
      await c.mailboxOpen('INBOX', { readOnly: true })
    } catch (e) {
      c.close()
      throw e
    }
    return {
      async next() {
        await c.noop()
        // 服务器只认日期，时间在这边比
        const ids = ((await c.search({ since: new Date(since - DAY) }, { uid: true })) || []).slice(-15).filter((id) => !seen.has(id))
        if (!ids.length) return []
        const when = new Map<number, number>()
        for await (const m of c.fetch(ids, { internalDate: true }, { uid: true })) when.set(m.uid, new Date(m.internalDate ?? 0).getTime())
        const out: RawMail[] = []
        for (const [id, at] of when) {
          seen.add(id)
          if (at < since) continue
          const m = await c.fetchOne(String(id), { source: { maxLength: 200_000 } }, { uid: true })
          if (!m || !m.source) continue
          const p = await simpleParser(m.source)
          out.push({ id: String(id), from: p.from?.text ?? '', subject: p.subject ?? '', text: (p.text || htmlToText(p.html || '').text).trim(), at })
        }
        return out
      },
      close: () => c.logout().catch(() => c.close()),
    }
  },
})
export const mailbox = imapMail(savedAs('mailbox'))
/** Gmail 用应用专用密码连的时候 */
export const gmailBox = imapMail(savedAs('gmail'))
