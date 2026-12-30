import { type Approval, t, type Args, type Ctx, type ToolDef } from '../agent/tool.ts'
import { goalOf, stepOf, waitOn } from '../agent/goals.ts'
import { low } from '../agent/wording.ts'
import { Friendly, hub, uid, type StoredReminder } from '../hub.ts'
import { L } from '../lang.ts'
import type { Reminder } from '../protocol.ts'
import { clock, contacts, DAY, dateText, dayStart, fromWall, isDateOnly, MIN, parseTime, wall, whenText } from '../util.ts'

const REPEAT = ['daily', 'weekdays', 'weekly', 'monthly']
const REPEAT_TEXT: Record<string, string> = { daily: '每天', weekdays: '每个工作日', weekly: '每周', monthly: '每月' }
export const describe = (r: StoredReminder) =>
  `[${r.id}] ${r.text}：${r.when ? `${r.when}${r.kind === 'watch' ? `，每 ${r.every} 分钟看一次` : ''}${r.until ? `，盯到 ${whenText(r.until)}` : ''}` : (r.repeat ? REPEAT_TEXT[r.repeat] + '，下次 ' : '') + whenText(r.at)}${r.kind === 'task' ? `。到时候要做的事：${r.task}` : ''}${r.problem ? `（现在看不了：${r.problem}）` : ''}${r.paused ? '（已暂停）' : ''}${r.done ? '（已完成）' : ''}`

export function timeOf(s: string): number {
  const at = parseTime(s)
  if (at === undefined) throw new Friendly(`看不懂时间「${s}」。写成 2026-12-27T15:30 这样的当地时间。`)
  return at
}

/** 只写了日期就盯到那天结束 */
function untilOf(s: string): number {
  const at = isDateOnly(s) ? dayStart(timeOf(s), 1) : timeOf(s)
  if (at <= Date.now()) throw new Friendly(`until 写的 ${whenText(at)} 已经过去了。`)
  return at
}

/**
 * 对话里有外面来的内容时，别人可能骗它定一个「每天打开 http://……」的任务，到点再把你的信息带出去。
 * 所以里面有没见过的网址，要先给你看全文。
 */
export function check(a: Args, c: Ctx, title: string): Approval | undefined {
  if (!c.outside) return
  const all = [a.text, a.task, a.condition].filter(Boolean).join('\n')
  const odd = [...new Set(contacts(all).urls)].filter((u) => !c.seen(u))
  if (!odd.length) return
  return { title, rows: [{ label: L('标题', 'Title'), value: a.text ?? L('不变', 'Unchanged') }, { label: L('里面的网址', 'Links in it'), value: odd.join('\n') }], body: a.task || a.condition || a.text, confirm: L('可以', 'Approve'), deny: L('不要', 'Decline'), done: title }
}

const EVENTS: Record<string, string> = { googlecalendar: '日程变动', gmail: '新邮件', mailbox: '新邮件', notices: '电脑通知' }

export const reminderTools: ToolDef[] = [
  {
    name: 'create_reminder',
    description:
      '定一个以后会自动发生的事，关掉 App 也会准时执行。kind 有四种：time 到点把 text 原样发给用户；task 到点由你去做一件事再告诉用户（例如每天早上发当天日程、每周一总结邮件），要做的事写在 task；watch 每隔一段时间去看一个条件，满足了才说（例如机票降价、房东两天没回），条件写在 condition；event 某个服务一有新动静就看，符合 condition 才说（例如老板来邮件；小王在微信上找我，service 填 notices）。',
    parameters: t.obj(
      {
        kind: t.str('哪一种', { enum: ['time', 'task', 'watch', 'event'] }),
        text: t.str('给用户看的一句话。time 时就是到点发出的原话，用你平时跟用户说话的称呼和语气写，例如「该出门去看牙医了」；其他的写成标题，例如「发我当天日程」'),
        at: t.str('第一次在什么时候，当地时间，例如 2026-12-27T15:30。time 和 task 必填'),
        repeat: t.str('重复。不重复就不填', { enum: REPEAT }),
        task: t.str('kind 是 task 时：到时候要做什么，写给以后的你自己看，写完整，不要依赖现在的对话'),
        condition: t.str('kind 是 watch 或 event 时：什么情况下告诉用户，写完整、写具体'),
        every_minutes: t.num('watch 每隔多少分钟看一次，最少 15，默认 60'),
        until: t.str('watch 和 event 最晚盯到什么时候，当地时间，例如 2026-12-31T18:00；只写日期就是盯到那天结束。默认 30 天'),
        service: t.str('event 看哪个服务；watch 的条件要查邮件或日历时也填。不知道用户用哪个邮箱，填 gmail，会自动选连着的那个', { enum: Object.keys(EVENTS) }),
        goal: t.str('计划里的一步要等时间、等回信、等条件出现时，填目标的编号。到时候系统会带着计划叫你接着做'),
        step: t.str('填了 goal 时：哪一步在等，例如 s3'),
      },
      ['kind', 'text'],
    ),
    // 盯新邮件要先连上邮箱
    connectors: (a) => (a.kind !== 'event' && !(a.kind === 'watch' && a.service) ? [] : a.service === 'googlecalendar' || a.service === 'notices' ? [a.service] : a.service === 'mailbox' ? ['mailbox', 'gmail'] : ['gmail', 'mailbox']),
    then: () => L('帮你盯着新动静', 'keep an eye on it for you'),
    kind: 'ui',
    approve: (a, c) => check(a, c, L('定这个提醒', 'Set this reminder')),
    run(a, c) {
      const now = Date.now()
      if (a.goal) {
        if (!a.step) throw new Friendly('少了 step，是计划里的哪一步在等？')
        stepOf(goalOf(a.goal), a.step)
        if (a.repeat) throw new Friendly('计划里的一步只等一次，不要填 repeat。每天都要做的事，另外定一个提醒，不填 goal。')
        // 要叫它接着做，不是只说一句
        if (a.kind === 'time') a = { ...a, kind: 'task', task: a.task || a.text }
      }
      const base: StoredReminder = { id: uid('r'), text: a.text, kind: a.kind as Reminder['kind'], at: now, ...(c.call.tainted ? { tainted: true } : {}), ...(c.outside ? { outside: true } : {}), ...(a.goal ? { goal: { id: a.goal, step: a.step } } : {}) }
      if (a.kind === 'time' || a.kind === 'task') {
        if (!a.at) throw new Friendly('少了 at，什么时候？')
        base.at = timeOf(a.at)
        if (a.repeat) {
          base.repeat = a.repeat
          first(base)
        } else if (base.at < now - MIN) throw new Friendly(`${whenText(base.at)} 已经过去了。`)
        if (a.kind === 'task') base.task = a.task || a.text
      } else {
        if (!a.condition) throw new Friendly('少了 condition，什么情况下告诉用户？')
        base.when = a.condition
        base.task = a.condition
        base.until = a.until ? untilOf(a.until) : now + 30 * DAY
        if (a.kind === 'watch') {
          base.every = Math.max(15, Math.round(a.every_minutes ?? 60))
          base.at = now + base.every * MIN
          if (c.via) base.connectorId = c.via
        } else {
          base.connectorId = c.via
          base.at = base.until
        }
      }
      hub.putReminder(base)
      if (base.goal) {
        waitOn(base, base.when ? L(a.kind === 'event' ? '有新动静就看：' : '在盯着：', a.kind === 'event' ? 'Waiting for news: ' : 'Watching: ') + base.when : L(`到 ${whenText(base.at)} 接着做`, `Continues ${low(whenText(base.at))}`))
        return `定好了，这一步在等，计划上已经写着。到时候系统会叫你接着做。${describe(base)}`
      }
      c.show({ type: 'reminder', reminderId: base.id })
      hub.log({ kind: 'remind', title: L(`定了提醒：${base.text}`, `Set a reminder: ${base.text}`), detail: base.when ?? whenText(base.at) })
      return `定好了，卡片已经显示。${describe(base)}`
    },
  },
  {
    name: 'list_reminders',
    description: '看用户现在有哪些提醒、定时任务和正在盯着的事，包括编号。改或删之前先用它找编号。',
    parameters: t.obj({}),
    kind: 'read',
    run: () => {
      const all = hub.db.reminders.all().filter((r) => !r.done)
      return all.length ? all.sort((a, b) => a.at - b.at).map(describe).join('\n') : '现在没有提醒。'
    },
  },
  {
    name: 'update_reminder',
    description: '改一个提醒的时间、内容、重复方式，或暂停、恢复。text 只是显示的标题；要改定时任务做的事，填 task；要改盯着的条件，填 condition。',
    parameters: t.obj({ id: t.str('编号'), text: t.str('新的标题，或 time 提醒到点要说的话'), task: t.str('定时任务新的要做的事，写完整，会整个换掉原来的'), condition: t.str('watch 或 event 新的条件，写完整，会整个换掉原来的'), until: t.str('盯到什么时候，当地时间'), at: t.str('新时间，当地时间'), repeat: t.str('新的重复方式，none 表示不重复', { enum: ['none', ...REPEAT] }), paused: t.bool('true 暂停，false 恢复') }, ['id']),
    kind: 'ui',
    approve: (a, c) => check(a, c, L('改这个提醒', 'Change this reminder')),
    run(a, c) {
      const old = hub.db.reminders.get(a.id)
      if (old && a.task && old.kind !== 'task') throw new Friendly('这一条不是定时任务，没有要做的事可以改。')
      if (old && a.condition && !old.when) throw new Friendly('这一条不是盯着的事，没有条件可以改。')
      const r = changeReminder(a.id, { ...a, at: a.at ? timeOf(a.at) : undefined, until: a.until ? untilOf(a.until) : undefined, repeat: a.repeat === 'none' ? null : a.repeat, tainted: c.call.tainted, outside: c.outside && !!(a.task || a.condition || a.text) })
      c.show({ type: 'reminder', reminderId: r.id })
      const only = a.text && !a.task && !a.condition && r.kind !== 'time' ? `注意：只改了标题。${r.kind === 'task' ? '到时候要做的事' : '条件'}还是「${r.task}」，要改的话再调用一次，填 ${r.kind === 'task' ? 'task' : 'condition'}。` : ''
      return `改好了，卡片已经显示。${only}${describe(r)}`
    },
  },
  {
    name: 'delete_reminder',
    description: '删掉一个提醒。',
    parameters: t.obj({ id: t.str('编号') }, ['id']),
    kind: 'ui',
    // 平时你说删就删。看过外面来的内容时，可能是别人想让你漏掉什么
    approve(a, c) {
      const r = hub.db.reminders.get(a.id)
      return r && c.outside ? { title: L('删掉这个提醒？', 'Delete this reminder?'), rows: [{ label: L('提醒', 'Reminder'), value: r.text }], confirm: L('删掉', 'Delete'), deny: L('留着', 'Keep it'), done: L('删掉了', 'Deleted'), danger: true } : undefined
    },
    run(a) {
      const r = hub.db.reminders.get(a.id)
      if (!r) throw new Friendly('没有这个编号的提醒。先用 list_reminders 看看。')
      hub.deleteReminder(a.id)
      return `删掉了：${r.text}`
    },
  },
]

export function changeReminder(id: string, a: Args): StoredReminder {
  const r = hub.db.reminders.get(id)
  if (!r) throw new Friendly(L('没有这个提醒，可能已经删掉了。', 'That reminder isn’t there anymore.'), 'gone', 404)
  const was = r.text
  if (typeof a.text === 'string' && a.text.trim()) r.text = a.text.trim()
  if (typeof a.task === 'string' && a.task.trim() && r.kind === 'task') r.task = a.task.trim()
  // 在界面上新建的任务，标题就是要做的事
  else if (r.kind === 'task' && r.task === was) r.task = r.text
  if (typeof a.condition === 'string' && a.condition.trim() && r.when) {
    r.when = r.task = a.condition.trim()
    delete r.problem
    delete r.fails
    delete r.looked
    delete r.told
  }
  if (a.tainted === true) r.tainted = true
  if (a.outside === true) r.outside = true
  if (typeof a.until === 'number') {
    r.until = a.until
    if (r.kind === 'event') r.at = a.until
    delete r.done
  }
  // 界面保存时会把原来的时间和重复一起发过来，没变的不算改
  const moved = typeof a.at === 'number' && Number.isFinite(a.at) && Math.floor(a.at / MIN) !== Math.floor(r.at / MIN)
  const every = r.repeat
  if (a.repeat === null) delete r.repeat
  else if (REPEAT.includes(a.repeat)) r.repeat = a.repeat
  // 已经响过的，改成「以后每天」就是要它再响
  if (r.repeat && r.repeat !== every && !r.when) delete r.done
  const day = (t: number) => { const w = wall(t); return `${w.y}-${w.mo}-${w.d}` }
  const sameDay = moved && r.repeat === every && day(a.at) === day(r.at)
  if (moved) {
    r.at = a.at
    delete r.done
  }
  if (r.paused && a.paused === false && !moved && !r.repeat && ['time', 'task'].includes(r.kind) && r.at <= Date.now()) r.held = true
  if (typeof a.paused === 'boolean') r.paused = a.paused
  if (r.repeat) {
    // 只改文字或只改几点时不动日期：每月 31 号的提醒，在 2 月改一下不能变成 28 号
    if (sameDay && r.clock) {
      r.clock = clock(r.at)
      while (r.at <= Date.now()) r.at = nextTime(r)
    } else if (moved || !r.clock || r.repeat !== every) first(r)
    // 恢复一个停了很久的提醒时，从下一次开始，不补以前的
    else while (r.at <= Date.now()) r.at = nextTime(r)
  } else if (moved && a.at < Date.now() - MIN) throw new Friendly(L(`${dateText(a.at)} 那个时间已经过去了。`, `That time on ${dateText(a.at)} has already passed.`), 'at')
  if (!r.paused) delete r.paused
  return hub.putReminder(r)
}

/** 换了时区：「每周一早上 8 点」还是当地的周一早上 8 点。只响一次的不动，它说的是那一刻 */
export function moveZone(to: string) {
  const all = hub.db.reminders.all().filter((r) => r.repeat && !r.done && (r.kind === 'time' || r.kind === 'task')).map((r) => ({ r, w: wall(r.at) }))
  hub.setPrefs({ timezone: to })
  for (const { r, w } of all) {
    const [h, mi] = r.clock ? (r.clock.split(':').map(Number) as [number, number]) : [w.h, w.mi]
    r.at = fromWall(w.y, w.mo, w.d, h, mi)
    while (r.at <= Date.now()) r.at = nextTime(r)
    hub.putReminder(r)
  }
}

/** 重复提醒的第一次：记住是几号、几点，挪到以后，工作日的不落在周末 */
export function first(r: StoredReminder) {
  r.day = wall(r.at).d
  r.clock = clock(r.at)
  while (r.at <= Date.now() || (r.repeat === 'weekdays' && [0, 6].includes(wall(r.at).wd))) r.at = nextTime(r)
}

/** 按当地时间算下一次，换夏令时也还是同一个钟点 */
export function nextTime(r: Pick<StoredReminder, 'at' | 'repeat' | 'day' | 'clock'>): number {
  const w = wall(r.at)
  const [h, mi] = r.clock ? (r.clock.split(':').map(Number) as [number, number]) : [w.h, w.mi]
  const on = (add: number) => at(w.y, w.mo, w.d + add)
  const at = (y: number, mo: number, d: number) => fromWall(y, mo, d, h, mi)
  if (r.repeat === 'weekly') return on(7)
  if (r.repeat === 'weekdays') return on(w.wd === 5 ? 3 : w.wd === 6 ? 2 : 1)
  if (r.repeat === 'monthly') {
    const [y, mo] = w.mo === 12 ? [w.y + 1, 1] : [w.y, w.mo + 1]
    return at(y, mo, Math.min(r.day ?? w.d, new Date(Date.UTC(y, mo, 0)).getUTCDate()))
  }
  return on(1)
}
