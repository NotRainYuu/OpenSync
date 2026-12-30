import { hub } from './hub.ts'
import { onCard, onSaid } from './agent/hooks.ts'
import { telegramSend } from './connectors/telegram.ts'
import { oneLine, wall } from './util.ts'
import { L } from './lang.ts'

const plain = (s: string) => s.replace(/\*\*|`|^#{1,6}\s+/gm, '').replace(/\[([^\]]+)\]\([^)]+\)/g, '$1')

export function isQuiet(ms = Date.now()): boolean {
  const { quiet, quietFrom, quietTo } = hub.prefs
  if (!quiet) return false
  const min = (s: string) => {
    const [h, m] = s.split(':').map(Number) as [number, number]
    return h * 60 + (m || 0)
  }
  const w = wall(ms)
  const now = w.h * 60 + w.mi
  const [a, b] = [min(quietFrom), min(quietTo)]
  return a === b ? false : a < b ? now >= a && now < b : now >= a || now < b
}

/** 推到你的手机和电脑。asked 是你自己定的提醒，安静时段也照样响 */
export async function push(title: string, text: string, itemId?: string, asked = false) {
  if (!asked && isQuiet()) return
  const body = oneLine(plain(text), 180)
  hub.emit({ type: 'notify', title, body, ...(itemId ? { itemId } : {}) })
  if (hub.demo) return
  await Promise.allSettled([telegramSend(text), bark(title, body)])
}

export function barkTarget(s: string): { url: string; key: string } | undefined {
  const v = s.trim()
  if (!v) return
  if (!/^https?:\/\//.test(v)) return { url: 'https://api.day.app/push', key: v.replace(/\//g, '') }
  const u = new URL(v)
  const key = u.pathname.split('/').filter(Boolean)[0]
  return key ? { url: u.origin + '/push', key } : undefined
}
async function bark(title: string, body: string) {
  const t = barkTarget(hub.prefs.bark)
  if (!t) return
  const r = await fetch(t.url, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ device_key: t.key, title, body, group: 'OpenSync' }), signal: AbortSignal.timeout(15_000) })
  if (!r.ok) console.error('[Bark]', r.status, (await r.text()).slice(0, 200))
}

const me = () => hub.persona.name || L('你的助理', 'Your assistant')
onSaid.push((item, run) => {
  if (run.telegram) return
  // 它主动找你的，推到手机；你问它答的，只在电脑窗口不在前面时提示。
  // 不能只看 item.event：它先说一句「我看看」再去查的，标签在那一句上，结果在后面
  if (run.event) void push(me(), item.text ?? '', item.id, run.asked)
  else hub.emit({ type: 'notify', title: me(), body: oneLine(plain(item.text ?? ''), 180), itemId: item.id })
})
onCard.push((item, run) => {
  const c = item.card
  if (run.telegram || !c) return
  const text = c.type === 'approval' && !c.auto ? L(`等你点头：${c.title}`, `Needs your approval: ${c.title}`) : c.type === 'connect' ? L(`要连一下 ${hub.entry(c.connectorId)?.name}`, `Needs ${hub.entry(c.connectorId)?.name} connected`) : c.type === 'choices' ? c.title : c.type === 'plan' && hub.db.goals.get(c.goalId)?.state === 'draft' ? L(`计划列好了，等你点开始：${hub.db.goals.get(c.goalId)!.title}`, `The plan is ready to start: ${hub.db.goals.get(c.goalId)!.title}`) : c.type === 'browser' && c.block ? L(`停下来等你：${c.block.title}${c.site ? `（${c.site}）` : ''}`, `Waiting for you: ${c.block.title}${c.site ? ` (${c.site})` : ''}`) : ''
  if (!text) return
  // 半夜的定时任务要你点头时，也得让手机知道
  if (run.event) void push(me(), text, item.id, run.asked)
  else hub.emit({ type: 'notify', title: me(), body: text, itemId: item.id })
})
