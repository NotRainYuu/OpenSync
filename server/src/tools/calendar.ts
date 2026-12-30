import { type Approval, t, type ToolDef } from '../agent/tool.ts'
import { calendar } from '../connectors/index.ts'
import { ownChange } from '../connectors/seen.ts'
import type { CalendarEvent, EventInput } from '../connectors/types.ts'
import { low } from '../agent/wording.ts'
import { Friendly, hub } from '../hub.ts'
import { L } from '../lang.ts'
import { clock, DAY, dayStart, dayText, HOUR, isDateOnly, isoDay, isoLocal } from '../util.ts'
import { timeOf } from './reminders.ts'

const ON = ['googlecalendar']
const grant = () => ({ key: 'calendar.write', label: L('以后改日程不用问我', 'Change my calendar without asking me') })
const DAYS = (e: Pick<CalendarEvent, 'start' | 'end'>) => Math.max(1, Math.round((e.end - e.start) / DAY))
/** 全天日程的结束是第二天零点，显示时退回最后一天 */
const last = (e: Pick<CalendarEvent, 'start' | 'end'>) => dayStart(e.start, DAYS(e) - 1)
const span = (e: Pick<CalendarEvent, 'start' | 'end' | 'allDay'>) =>
  e.allDay ? L(`${dayText(e.start)}${DAYS(e) > 1 ? `到${dayText(last(e))}` : ''} 全天`, `${dayText(e.start)}${DAYS(e) > 1 ? ` – ${dayText(last(e))}` : ''}, all day`) : `${dayText(e.start)} ${clock(e.start)}–${isoDay(e.end) === isoDay(e.start) ? '' : dayText(e.end) + ' '}${clock(e.end)}`
const line = (e: CalendarEvent) =>
  `[${e.id}] ${e.allDay ? isoDay(e.start) + (DAYS(e) > 1 ? ` 到 ${isoDay(last(e))}` : '') + ' 全天' : `${isoLocal(e.start)} 到 ${isoLocal(e.end)}`} ${e.title}${e.location ? `，地点 ${e.location}` : ''}${e.people?.length ? `，和 ${e.people.join('、')}` : ''}${e.calendar ? `，日历「${e.calendar}」` : ''}${e.note ? `，备注：${e.note.slice(0, 200)}` : ''}`

function input(a: Record<string, any>): EventInput {
  const start = timeOf(a.start)
  const allDay = isDateOnly(a.start)
  const end = a.end ? (allDay && isDateOnly(a.end) ? dayStart(timeOf(a.end), 1) : timeOf(a.end)) : allDay ? dayStart(start, 1) : start + HOUR
  if (end <= start) throw new Friendly(BACKWARDS())
  return { title: a.title, start, end, allDay, location: a.location, note: a.note }
}

const BACKWARDS = () => L('结束时间要晚于开始时间。', 'The end has to be after the start.')

/** 标出时间重叠的 */
export function clashes(list: CalendarEvent[]): Set<string> {
  const timed = list.filter((e) => !e.allDay).sort((a, b) => a.start - b.start)
  const out = new Set<string>()
  for (const [i, a] of timed.entries()) for (const b of timed.slice(i + 1)) if (b.start < a.end) (out.add(a.id), out.add(b.id))
  return out
}

/** 删掉的日程，用旧编号还查得到，改它不会报错，但日历上看不见 */
async function existing(id: string, say = L('这个日程已经被删掉了，要的话可以新建一个。', 'That event was already deleted. A new one can be created instead.')) {
  const e = await calendar().get(id)
  if (e.gone === 'cancelled') throw new Friendly(say)
  return e
}

/** 不说的话，它可能再查一遍，或者把卡片上的又念一遍 */
export const SHOWN = '\n\n（日程卡片已经显示给用户了，不用再查，也不用逐条重复。）'

export const calendarTools: ToolDef[] = [
  {
    name: 'calendar_list',
    description: '看用户日历里某段时间的日程，结果里有编号。用户想看安排时把 show 设为 true，对话里会显示日程表，你就不用再抄一遍；自己查空闲时间时不用。',
    parameters: t.obj({ from: t.str('从哪天或什么时候开始，例如 2026-12-27'), to: t.str('到哪天（包含这一天）。不填就是同一天'), query: t.str('只找包含这个词的'), show: t.bool('在对话里显示日程表') }, ['from']),
    connectors: ON,
    kind: 'read',
    outside: true,
    label: (a) => L(`看${rangeText(a)}的日程`, `Check the calendar${rangeText(a) && ` for ${low(rangeText(a))}`}`),
    then: (a) => L(`看你${rangeText(a)}的安排`, `check your calendar${rangeText(a) && ` for ${low(rangeText(a))}`}`),
    async run(a, c) {
      const from = timeOf(a.from)
      const until = a.to || isoDay(from)
      const to = isDateOnly(until) ? dayStart(timeOf(until), 1) : timeOf(until)
      if (to <= from) throw new Friendly('结束要晚于开始。')
      if (to - from > 370 * DAY) throw new Friendly('时间太长了，一次最多看一年。')
      const { events: list, failed } = await calendar().list(from, to, a.query)
      const miss = failed.map((f) => `\n（日历「${f.name}」这次没读到，里面可能还有日程。）`).join('')
      const clash = clashes(list)
      const card = a.show && list.length > 0 && !c.side
      // 有的模型会把刚查过的再查一遍，同一张卡片不用出现两次
      const items = hub.db.items.last(8)
      const dup = items.slice(items.findLastIndex((i) => i.kind === 'user') + 1).some((i) => i.card?.type === 'agenda' && i.card.title === rangeText(a) && i.card.items.map((x) => x.id + x.start + x.end).join() === list.slice(0, 40).map((x) => x.id + x.start + x.end).join())
      if (card && !dup) c.show({ type: 'agenda', title: rangeText(a), items: list.slice(0, 40).map((e) => ({ id: e.id, start: e.start, end: e.end, ...(e.allDay ? { allDay: true } : {}), title: e.title, ...(e.location ? { note: e.location } : {}), ...(clash.has(e.id) ? { clash: true } : {}) })) })
      return (list.length ? list.map(line).join('\n') + (clash.size ? `\n\n时间重叠的：${list.filter((e) => clash.has(e.id)).map((e) => e.title).join('、')}` : '') : '这段时间没有日程。') + miss + (card ? SHOWN : '')
    },
  },
  {
    name: 'calendar_create',
    description: '在用户的日历里新建日程。',
    parameters: t.obj({ title: t.str('标题'), start: t.str('开始，例如 2026-12-27T15:30；全天的只写日期'), end: t.str('结束。不填就是一小时'), location: t.str('地点'), note: t.str('备注') }, ['title', 'start']),
    connectors: ON,
    need: 'write',
    kind: 'write',
    then: () => L('把它加进日历', 'add it to your calendar'),
    approve: (a): Approval => {
      const e = input(a)
      return { title: L('新建日程', 'New event'), rows: [{ label: L('日程', 'Event'), value: e.title }, { label: L('时间', 'Time'), value: span(e) }, ...(e.location ? [{ label: L('地点', 'Place'), value: e.location }] : []), ...(e.note ? [{ label: L('备注', 'Notes'), value: e.note }] : [])], confirm: L('加进日历', 'Add to calendar'), deny: L('不加', 'Don’t add'), done: `${L('已加进日历：', 'Added to calendar: ')}${dayText(e.start)}${e.allDay ? '' : ' ' + clock(e.start)}`, always: grant() }
    },
    async run(a) {
      const e = await calendar().create(input(a))
      ownChange(e.id, e)
      return `建好了：${line(e)}`
    },
  },
  {
    name: 'calendar_update',
    description: '改一个日程的时间、标题、地点或备注。编号来自 calendar_list。只改开始时间时，时长不变。',
    parameters: t.obj({ id: t.str('编号'), title: t.str('新标题'), start: t.str('新的开始时间'), end: t.str('新的结束时间'), location: t.str('新地点'), note: t.str('新备注') }, ['id']),
    connectors: ON,
    need: 'write',
    kind: 'write',
    then: () => L('改日程', 'change the event'),
    async approve(a): Promise<Approval> {
      const old = await existing(a.id)
      const n = change(a, old)
      const rows = [{ label: L('日程', 'Event') as string, value: old.title }]
      if (n.title && n.title !== old.title) rows[0] = { label: L('标题', 'Title'), value: n.title, was: old.title } as (typeof rows)[0]
      if (n.start !== undefined) rows.push({ label: L('时间', 'Time'), value: span({ start: n.start, end: n.end!, allDay: n.allDay }), was: span(old) } as (typeof rows)[0])
      if (n.location) rows.push({ label: L('地点', 'Place'), value: n.location, ...(old.location ? { was: old.location } : {}) } as (typeof rows)[0])
      if (n.note) rows.push({ label: L('备注', 'Notes'), value: n.note })
      if (rows.length === 1 && !('was' in rows[0]!)) throw new Friendly('没有要改的内容。')
      const to = n.start !== undefined ? `${dayText(n.start)}${n.allDay ? '' : ' ' + clock(n.start)}` : ''
      // 还在同一天的，按钮上只写几点
      const when = n.start !== undefined && isoDay(n.start) === isoDay(old.start) && !n.allDay ? clock(n.start) : to
      return {
        title: L('修改日程', 'Change event'),
        rows,
        confirm: to ? L(`改到${/^\d/.test(when) ? ' ' : ''}${when}`, `Move to ${low(when)}`) : L('改', 'Change'),
        deny: L('不改', 'Don’t change'),
        done: to ? L(`已改到${/^\d/.test(to) ? ' ' : ''}${to}`, `Moved to ${low(to)}`) : L('已修改', 'Changed'),
        always: grant(),
      }
    },
    async run(a) {
      const e = await calendar().update(a.id, change(a, await existing(a.id)))
      if (e.gone === 'cancelled') throw new Friendly(L('这个日程已经被删掉了，没有改成。要的话可以新建一个。', 'That event was already deleted, so nothing changed. A new one can be created instead.'))
      ownChange(a.id, e)
      return `改好了：${line(e)}`
    },
  },
  {
    name: 'calendar_delete',
    description: '删掉一个日程。编号来自 calendar_list。',
    parameters: t.obj({ id: t.str('编号') }, ['id']),
    connectors: ON,
    need: 'write',
    kind: 'write',
    then: () => L('删掉这个日程', 'delete the event'),
    async approve(a): Promise<Approval> {
      const e = await existing(a.id, L('这个日程已经删掉了。', 'That event is already deleted.'))
      return { title: L('删除日程', 'Delete event'), rows: [{ label: L('日程', 'Event'), value: e.title }, { label: L('时间', 'Time'), value: span(e) }], confirm: L('删除', 'Delete'), deny: L('不删', 'Keep it'), done: L('已删除', 'Deleted'), danger: true }
    },
    async run(a) {
      await calendar().remove(a.id)
      ownChange(a.id)
      return '删掉了。'
    },
  },
]

function change(a: Record<string, any>, old: CalendarEvent): Partial<EventInput> {
  const out: Partial<EventInput> = {}
  for (const k of ['title', 'location', 'note'] as const) if (a[k]) out[k] = a[k]
  if (a.start || a.end) {
    out.allDay = a.start ? isDateOnly(a.start) : !!old.allDay
    out.start = a.start ? timeOf(a.start) : old.start
    // 只改开始时，时长不变：连着三天的，改完还是三天
    if (a.end) out.end = out.allDay ? dayStart(timeOf(a.end), 1) : timeOf(a.end)
    else out.end = out.allDay ? dayStart(out.start, old.allDay ? DAYS(old) : 1) : out.start + (old.allDay ? HOUR : old.end - old.start)
    if (out.end <= out.start) throw new Friendly(BACKWARDS())
  }
  return out
}

function rangeText(a: Record<string, any>): string {
  try {
    const from = timeOf(a.from)
    const to = a.to ? timeOf(a.to) : from
    return isoDay(from) === isoDay(to) ? dayText(from) : L(`${dayText(from)}到${dayText(to)}`, `${dayText(from)} – ${dayText(to)}`)
  } catch {
    return ''
  }
}
