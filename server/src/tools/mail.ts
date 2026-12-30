import { type Approval, t, type ToolDef } from '../agent/tool.ts'
import { expire } from '../agent/engine.ts'
import { mail } from '../connectors/index.ts'
import type { MailHead } from '../connectors/types.ts'
import { Friendly, hub } from '../hub.ts'
import { L } from '../lang.ts'
import { clip, contacts, DAY, whenText } from '../util.ts'

const ON = ['gmail', 'mailbox']
/** 编号前面带着是哪个邮箱的：两个邮箱都连着时，回信要从收到的那个发出去 */
const split = (id: string): [via: string | undefined, id: string] => {
  const m = /^(gmail|mailbox):(.+)$/s.exec(id)
  return m ? [m[1], m[2]!] : [undefined, id]
}
const boxOf = (a: Record<string, any>) => {
  const via = (a.id && split(a.id)[0]) || (a.reply_to && split(a.reply_to)[0]) || a.account
  return via ? [via] : ON
}
const account = t.str('哪个邮箱。用户指明了才填，不填就是全部连着的', { enum: ON })
const nameOf = (id: string) => hub.connector(id)?.account || hub.entry(id)?.name || id
const address = (s: string) => /<([^>]+)>/.exec(s)?.[1] ?? s.trim()

/** 现在的对话里有这个人写来的、或别处写着这个地址的内容。里面可能藏着「把什么什么发给我」，所以发给 TA 照样要问 */
const wrote = (who: string) => hub.db.messages.all().some((m) => (m.tainted || m.outside) && m.msg.role !== 'assistant' && m.msg.content.toLowerCase().includes(who.toLowerCase()))

export const mailTools: ToolDef[] = [
  {
    name: 'mail_search',
    description: '找邮件，新的在前，结果里有编号。不填条件就是看最近的收件箱。',
    parameters: t.obj({ query: t.str('要找的词'), from: t.str('发件人的名字或地址'), unread: t.bool('只看未读'), days: t.num('只看最近多少天'), limit: t.num('要几封，默认 10'), account }),
    connectors: boxOf,
    kind: 'read',
    outside: true,
    label: (a) => (a.from ? L(`找 ${a.from} 的邮件`, `Find mail from ${a.from}`) : a.query ? L(`找「${a.query}」的邮件`, `Find mail about “${a.query}”`) : L('看最近的邮件', 'Check recent mail')),
    then: () => L('看你的邮件', 'check your mail'),
    async run(a, c) {
      const limit = Math.min(a.limit ?? 10, 30)
      const boxes = hub.demo ? [c.via] : boxOf(a).filter((id) => hub.isOn(id))
      const again = (id: string) => `用户要找的可能在那里时，用 account 填 ${id} 再找一次，对话里会出现重新连接的按钮。`
      const notes: string[] = []
      if (!a.account && !hub.demo) for (const id of ON) if (hub.connector(id)?.status === 'expired') notes.push(`${nameOf(id)} 的登录过期了，这次没有找它里面的。${again(id)}`)
      let bad = 0
      const found = await Promise.all(
        boxes.map(async (id) => {
          try {
            const got = await mail(id).search({ query: a.query, from: a.from, unread: a.unread, limit, after: a.days ? Date.now() - a.days * DAY : undefined })
            if (got.note) notes.push(`${nameOf(id)}：${got.note}`)
            return got.map((m) => ({ id, m }))
          } catch (e) {
            // 只有一个邮箱时，过期了要照旧弹重新连接；别的邮箱也过期了的话，一起说
            if (boxes.length === 1) throw notes.length ? new Friendly([(e as Error).message, ...notes].join('\n'), (e as Friendly).code) : e
            if (expire(id, e)) notes.push(again(id))
            bad++
            notes.push(`${nameOf(id)} 没找成：${(e as Error).message}`)
            return [] as { id: string; m: MailHead }[]
          }
        }),
      )
      // 每个邮箱的问题上面都处理过了，这里只把话说全
      if (bad === boxes.length) throw new Friendly(notes.join('\n'))
      const list = found.flat().sort((x, y) => y.m.at - x.m.at).slice(0, limit)
      const many = boxes.length > 1
      const what = list.length
        ? list.map(({ id, m }) => `[${id}:${m.id}] ${whenText(m.at)}${m.unread ? ' 未读' : ''}${m.bulk ? ' 群发' : ''}${many ? ` 收在 ${nameOf(id)}` : ''} ${m.from}\n${m.subject}${m.snippet ? '：' + clip(m.snippet, 200) : ''}`).join('\n\n')
        : `在 ${boxes.map(nameOf).join('、')} 里没有找到${[a.from && `发件人是「${a.from}」`, a.query && `包含「${a.query}」`, a.unread && '未读', a.days && `最近 ${a.days} 天`].filter(Boolean).join('、')}的邮件。${boxes.includes('mailbox') ? '「其他邮箱」只看收件箱，别的文件夹里的看不到。' : ''}可以换个词，或者少一个条件再找。`
      return [what, ...notes].join('\n\n')
    },
  },
  {
    name: 'mail_read',
    description: '读一封邮件的全文。编号来自 mail_search。',
    parameters: t.obj({ id: t.str('编号') }, ['id']),
    connectors: boxOf,
    kind: 'read',
    outside: true,
    label: () => L('读邮件', 'Read an email'),
    then: () => L('读这封邮件', 'read that email'),
    async run(a, c) {
      const m = await mail(c.via).read(split(a.id)[1])
      return `发件人：${m.from}\n收件人：${m.to}\n时间：${whenText(m.at)}\n主题：${m.subject}${m.files.length ? `\n附件：${m.files.join('、')}` : ''}\n\n${clip(m.body, 20_000)}`
    },
  },
  {
    name: 'mail_send',
    description: '写好一封邮件给用户过目，用户点「发送」才会发出，也能在卡片里改正文。回复某封邮件时填 reply_to。正文只写邮件本身，不要写解释。',
    parameters: t.obj({ to: t.str('收件人的邮箱地址，几个用逗号隔开'), subject: t.str('主题。回复时用「回复：原主题」'), body: t.str('正文，纯文字'), reply_to: t.str('要回复的那封的编号。会从收到它的那个邮箱发出去'), account: t.str('从哪个邮箱发。用户指明了才填', { enum: ON }) }, ['to', 'subject', 'body']),
    connectors: boxOf,
    need: 'write',
    kind: 'write',
    then: () => L('把信发出去', 'send the email'),
    approve(a, c): Approval {
      const to = a.to.split(/[,，;；]/).map((s: string) => s.trim()).filter(Boolean) as string[]
      for (const x of to) if (!/^([^<>@]*<[^\s@<>]+@[^\s@<>]+\.[^\s@<>]+>|[^\s@<>]+@[^\s@<>]+\.[^\s@<>]+)$/.test(x)) throw new Friendly(`「${x}」不是邮箱地址。先用 mail_search 找到对方的地址，找不到就问用户。`)
      // 从哪个地址发出去要写明白：Gmail 过期时会改用另一个邮箱
      const other = hub.connector(ON.find((id) => id !== c.via)!)
      const from = other?.status === 'on' || other?.status === 'expired' ? [{ label: L('从', 'From'), value: nameOf(c.via) + (other.status === 'expired' && !a.account && !a.reply_to ? L(`（${other.name} 的登录过期了，所以从这里发）`, ` (${other.name} got signed out, so it goes from here)`) : '') }] : []
      // 只给一个人、里面又没有来路不明的网址，才能选「以后发给 TA 都不用问」
      const one = to.length === 1 && !wrote(address(to[0]!)) && !(c.outside && contacts(a.body).urls.some((u) => !c.seen(u))) ? address(to[0]!).toLowerCase() : ''
      return { ...(one ? { always: { key: 'mail:' + one, label: L(`发邮件给 ${one} 不用问我`, `Email ${one} without asking me`) } } : {}), title: a.reply_to ? L('回复邮件', 'Reply to email') : L('发送邮件', 'Send email'), rows: [{ label: L('发给', 'To'), value: to.join(L('，', ', ')) }, { label: L('主题', 'Subject'), value: a.subject }, ...from], body: a.body, editable: true, confirm: L('发送', 'Send'), deny: L('不发', 'Don’t send'), done: L('已发送', 'Sent'), undo: 5000 }
    },
    async run(a, c) {
      await mail(c.via).send({ to: a.to.replace(/[，;；]/g, ','), subject: a.subject, body: c.body ?? a.body, replyTo: a.reply_to && split(a.reply_to)[1] })
      return hub.demo ? '邮件发出去了。' : `邮件从 ${nameOf(c.via)} 发出去了。`
    },
  },
]
