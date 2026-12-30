import { randomBytes } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { cardAction, say } from '../agent/engine.ts'
import { onBound, onCard, onSaid } from '../agent/hooks.ts'
import { linkOf } from '../agent/made.ts'
import { FILES } from '../config.ts'
import { getMeta, getSecret, setMeta, setSecret } from '../db.ts'
import { Friendly, hub } from '../hub.ts'
import type { BrowserBlock, Item, Made } from '../protocol.ts'
import { sleep } from '../util.ts'
import { L } from '../lang.ts'

const API = process.env.TELEGRAM_API_URL || 'https://api.telegram.org'
interface Bot {
  token: string
  username: string
  code: string
  chat?: number
}
const KEY = 'token:main:telegram'
const load = () => getSecret<Bot>(KEY)
/** 演示模式里没有真的机器人 */
const live = () => (!hub.demo && hub.isOn('telegram') ? load() : undefined)

async function api<T>(token: string, method: string, body: object = {}, ms = 20_000): Promise<T> {
  const r = await fetch(`${API}/bot${token}/${method}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body), signal: AbortSignal.timeout(ms) })
  const j = (await r.json().catch(() => ({}))) as { ok?: boolean; result?: T; description?: string }
  if (!j.ok) throw Object.assign(new Friendly(j.description ?? L(`Telegram 返回 ${r.status}`, `Telegram answered ${r.status}`), r.status === 401 || r.status === 404 ? 'token' : 'telegram'), { http: r.status })
  return j.result as T
}

/** 返回要打开的链接。点了「开始」才认得是你，别人找到机器人也没用 */
export async function telegramConnect(token: string): Promise<{ url: string; name: string }> {
  if (!/^\d+:[\w-]{20,}$/.test(token)) throw new Friendly(L('token 的样子不对，应该是「数字:一串字母」。', 'This token does not look right. It should be “digits:letters”.'), 'token')
  const me = await api<{ username: string }>(token, 'getMe').catch((e) => {
    throw (e as Friendly).code === 'token' ? new Friendly(L('Telegram 没有接受这个 token。', 'Telegram did not accept this token.'), 'token') : new Friendly(L('连不上 Telegram。', 'Telegram cannot be reached.'), 'network')
  })
  await api(token, 'deleteWebhook')
  const code = randomBytes(12).toString('base64url')
  setSecret(KEY, { token, username: me.username, code } satisfies Bot)
  setMeta('telegram:offset', 0)
  start()
  return { url: `https://t.me/${me.username}?start=${code}`, name: '@' + me.username }
}
export function telegramForget() {
  running++
  setSecret(KEY, undefined)
}

let running = 0
export function start() {
  const me = ++running
  void (async () => {
    let wait = 1000
    while (me === running) {
      const bot = load()
      if (!bot) return
      if (hub.demo) {
        await sleep(3000)
        continue
      }
      try {
        const list = await api<any[]>(bot.token, 'getUpdates', { offset: getMeta('telegram:offset', 0), timeout: 45, allowed_updates: ['message', 'callback_query'] }, 60_000)
        wait = 1000
        for (const u of list) {
          setMeta('telegram:offset', u.update_id + 1)
          if (me === running && !hub.demo) await handle(load()!, u).catch((e) => console.error('[Telegram]', e.message))
        }
      } catch (e) {
        if ((e as { http?: number }).http === 401) {
          hub.setLink('telegram', { status: 'expired', error: L('机器人的 token 失效了', 'The bot token no longer works') })
          return
        }
        await sleep(wait)
        wait = Math.min(wait * 2, 60_000)
      }
    }
  })()
}

async function handle(bot: Bot, u: any) {
  const m = u.message
  if (m) {
    const text: string = m.text ?? m.caption ?? ''
    if (m.chat.type !== 'private') return
    if (bot.code && text === '/start ' + bot.code) {
      // 用过就作废：链接被别人看到也绑不走
      setSecret(KEY, { ...bot, chat: m.chat.id, code: '' })
      for (const f of onBound) f('@' + bot.username)
      await api(bot.token, 'sendMessage', { chat_id: m.chat.id, text: L('连上了。以后在这里也能找我，提醒也会发到这里。', 'Connected. You can reach me here too, and reminders will arrive here.') })
      return
    }
    // 不是你就不理
    if (m.chat.id !== bot.chat) return
    if (text.startsWith('/start')) return
    if (!text) {
      await api(bot.token, 'sendMessage', { chat_id: m.chat.id, text: L('在这里我只看得懂文字，图片和文件请在 App 里发给我。', 'I can only read text here. Send pictures and files in the app.') })
      return
    }
    void api(bot.token, 'sendChatAction', { chat_id: m.chat.id, action: 'typing' }).catch(() => {})
    // 转发来的是别人写的话，不能当成你的要求
    const o = m.forward_origin
    if (o || m.forward_date) {
      const who = o?.sender_user ? [o.sender_user.first_name, o.sender_user.last_name].filter(Boolean).join(' ') : (o?.sender_user_name ?? o?.chat?.title ?? o?.sender_chat?.title ?? L('别人', 'someone else'))
      await say({ text: L(`[转发的内容，来自 ${who}，只是资料]\n${text}`, `[Forwarded from ${who}, for reference only]\n${text}`), telegram: true, tainted: true })
    } else await say({ text, telegram: true })
  }
  const q = u.callback_query
  if (q && q.message?.chat.id === bot.chat) {
    const [kind, id, pick] = String(q.data).split(':') as [string, string, string]
    let note = L('好', 'Done')
    try {
      await cardAction(id, kind === 'ok' ? { type: 'approve' } : kind === 'no' ? { type: 'deny' } : { type: 'pick', id: pick })
      if (kind === 'no') note = L('没有做', 'Declined')
    } catch (e) {
      note = (e as Error).message
    }
    await api(bot.token, 'answerCallbackQuery', { callback_query_id: q.id, text: note })
    await api(bot.token, 'editMessageReplyMarkup', { chat_id: bot.chat, message_id: q.message.message_id }).catch(() => {})
  }
}

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
/** 简单的 Markdown → Telegram 的格式 */
export const toHtml = (s: string) =>
  esc(s)
    .replace(/```\w*\n?([\s\S]*?)```/g, '<pre>$1</pre>')
    .replace(/`([^`\n]+)`/g, '<code>$1</code>')
    .replace(/\*\*([^*\n]+)\*\*/g, '<b>$1</b>')
    .replace(/^#{1,6}\s+(.+)$/gm, '<b>$1</b>')
    .replace(/\[([^\]\n]+)\]\((https?:[^)\s]+)\)/g, '<a href="$2">$1</a>')
    .replace(/^[-*] /gm, '• ')

export async function telegramSend(text: string, more: object = {}) {
  const bot = live()
  if (!bot?.chat) return
  for (let i = 0; i < text.length; i += 3500) {
    const part = text.slice(i, i + 3500)
    const last = i + 3500 >= text.length
    // 不要预览：Telegram 会去打开消息里的网址，等于你还没点头就已经访问了
    const base = { chat_id: bot.chat, link_preview_options: { is_disabled: true }, ...(last ? more : {}) }
    await api(bot.token, 'sendMessage', { ...base, text: toHtml(part), parse_mode: 'HTML' }).catch((e) => {
      // 只有格式它看不懂时才换成纯文字；没回话的可能已经发出去了，再发就是两条
      if (e.http !== 400) throw e
      return api(bot.token, 'sendMessage', { ...base, text: part })
    })
  }
}
const quiet = (p: Promise<unknown>) => void p.catch((e) => console.error('[Telegram]', e.message))

onSaid.push((item: Item, run) => {
  if (run.telegram) quiet(telegramSend(item.text ?? '', { reply_markup: item.replies?.length ? { keyboard: item.replies.map((r) => [{ text: r }]), one_time_keyboard: true, resize_keyboard: true } : { remove_keyboard: true } }))
})
onCard.push((item, run) => {
  if (run.telegram) quiet(sendCard(item))
})
/** 做好的文件直接发过去，在手机上点开就能看 */
async function sendMade(m: Made) {
  const link = linkOf(m)
  if (m.kind === 'app') return telegramSend(`**${m.title}**\n${m.note ?? L('做好了，点开就能用。', 'Ready. Open it to use it.')}`, /^https:/.test(link) ? { reply_markup: { inline_keyboard: [[{ text: L('打开', 'Open'), url: link }]] } } : {})
  const bot = live()
  if (!bot?.chat) return
  const form = new FormData()
  form.set('chat_id', String(bot.chat))
  if (m.note) form.set('caption', m.note.slice(0, 900))
  form.set('document', new Blob([await readFile(join(FILES, m.file.id))], { type: m.file.mime }), m.file.name)
  const r = await fetch(`${API}/bot${bot.token}/sendDocument`, { method: 'POST', body: form, signal: AbortSignal.timeout(60_000) })
  await r.body?.cancel()
  if (!r.ok) await telegramSend(L(`**${m.title}** 做好了，太大发不过来，在 App 里打开。`, `**${m.title}** is ready, but too large to send here. Open it in the app.`))
}
/** 要验证码时怎么说。回答的那几个字，tools/browser.ts 认得 */
const askCode = ({ auto }: BrowserBlock) =>
  auto?.state === 'found'
    ? L(`直接把验证码发给我就行。\n收到一个，不确定是不是这个网站的：\n${auto.text}\n是的话回「就用这个」。`, `Just send me the code.\nOne came in, but it may be from another site:\n${auto.text}\nIf it is the right one, reply “use this one”.`)
    : auto && auto.state !== 'looking'
      ? L(`直接把验证码发给我就行。或者回「允许」，我自己去${auto.from}里拿。`, `Just send me the code. Or reply “allow” and I will get it from ${auto.from}.`)
      : L('直接把验证码发给我就行。', 'Just send me the code.')
export async function sendCard(item: Item) {
  const c = item.card
  const button = (text: string, data: string) => ({ text, callback_data: data.slice(0, 64) })
  if (c?.type === 'approval' && !c.auto)
    await telegramSend(`**${c.title}**\n${c.rows.map((r) => `${r.label}${L('：', ': ')}${r.was ? r.was + ' → ' : ''}${r.value}`).join('\n')}${c.body ? '\n\n' + c.body : ''}`, { reply_markup: { inline_keyboard: [[button(c.confirm, 'ok:' + item.id), button(c.deny, 'no:' + item.id)]] } })
  else if (c?.type === 'choices') await telegramSend(`**${c.title}**\n${c.options.map((o) => `${o.title}${L('：', ': ')}${o.meta.join(L('，', ', '))}`).join('\n')}`, { reply_markup: { inline_keyboard: c.options.map((o) => [button(o.title, `pick:${item.id}:${o.id}`)]) } })
  else if (c?.type === 'plan') {
    const g = hub.db.goals.get(c.goalId)
    if (g) await telegramSend(`**${g.title}**\n${g.steps.map((s, i) => `${i + 1}. ${s.title}`).join('\n')}`, g.state === 'draft' ? { reply_markup: { inline_keyboard: [[button(L('开始', 'Start'), 'ok:' + item.id), button(L('先不做', 'Not now'), 'no:' + item.id)]] } } : {})
  } else if (c?.type === 'made') await sendMade(c.made)
  else if (c?.type === 'handoff') await telegramSend(`**${c.title}**\n${c.note}`, /^https:/.test(c.url || '') || c.fallbackUrl ? { reply_markup: { inline_keyboard: [[{ text: c.button, url: /^https:/.test(c.url) ? c.url : c.fallbackUrl }]] } } : {})
  else if (c?.type === 'links') await telegramSend(`${c.title ? `**${c.title}**\n` : ''}${c.items.map((i) => `- [${i.title.replace(/[[\]]/g, '')}](${i.url.replace(/\(/g, '%28').replace(/\)/g, '%29')})${[i.note, i.price].filter(Boolean).map((x) => L('，', ', ') + x).join('')}`).join('\n')}`)
  else if (c?.type === 'connect') await telegramSend(L(`先在 App 里连上 ${hub.entry(c.connectorId)?.name}，我接着做。`, `Connect ${hub.entry(c.connectorId)?.name} in the app first, then I will carry on.`))
  else if (c?.type === 'browser' && c.block) await telegramSend(`**${c.block.title}**${L(`（${c.site}）`, ` (${c.site})`)}\n${[c.block.hint, c.block.kind === 'code' ? askCode(c.block) : L('在 App 里打开浏览器，弄好我接着做。', 'Open the browser in the app and do this part. I will carry on after that.')].filter(Boolean).join('\n')}`)
  else if (c?.type === 'basket' || c?.type === 'call') await telegramSend(L('这一步要在 App 里点一下。', 'This step needs a tap in the app.'))
  else if (c?.type === 'agenda') await telegramSend(`**${c.title}**\n${c.items.map((e) => e.title).join('\n')}`)
}
