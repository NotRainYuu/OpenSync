import { ai } from '../ai/index.ts'
import { getMeta } from '../db.ts'
import { Friendly, hub, uid, type StoredGoal, type StoredReminder } from '../hub.ts'
import { L } from '../lang.ts'
import type { CardAction, GoalStep } from '../protocol.ts'
import { oneLine } from '../util.ts'
import { resolve, tell } from './engine.ts'
import { onEnd, onRecover, plan, talking } from './hooks.ts'

/**
 * 一件大事：先列成几步，用户点了开始，就一步步往前做。
 * 一轮做不完的，歇下来以后由程序叫它接着做；要等时间、等回信的，由提醒到时候叫它。
 * 会花钱、会发出去、会删东西的，照旧每次都问，和计划里写了什么没有关系。
 */

/** 用户不说话时，一个目标最多自己接着做几轮。防止转圈花钱 */
const MAX_AUTO = 20
const MAX_LIVE = 20
const OVER: GoalStep['state'][] = ['done', 'skipped', 'failed']
const over = (s: GoalStep) => OVER.includes(s.state)
const WORD: Record<GoalStep['state'], string> = { todo: '还没做', doing: '正在做', waiting: '在等', done: '做完了', skipped: '不做了', failed: '没做成' }

const count = (g: StoredGoal) => `${g.steps.filter((s) => s.state === 'done' || s.state === 'skipped').length}/${g.steps.length}`
const STATE = { draft: '等用户点开始', active: '在办', paused: '先停着', done: '办完了' }
/** 写给 AI 看的整个计划 */
export const planText = (g: StoredGoal) =>
  `[${g.id}]「${g.title}」${STATE[g.state]}，${count(g)}${g.aim ? `。做成的样子：${g.aim}` : ''}\n${g.steps.map((s) => `[${s.id}] ${s.title}：${s.state === 'waiting' && s.you ? '在等用户' : WORD[s.state]}${s.note ? `（${s.note}）` : ''}`).join('\n')}`

/** 跟在用户消息后面，让它知道手上有什么。没有就是空的 */
/** own：只要没掺进外面来的内容的 */
export function brief(own = false): string {
  return hub.db.goals.all().filter((g) => g.state !== 'done' && !(own && (g.outside || g.tainted))).slice(-6).map((g) => {
    const now = g.steps.find((s) => s.state === 'doing') ?? g.steps.find((s) => s.state === 'waiting') ?? g.steps.find((s) => s.state === 'todo')
    return `[${g.id}]「${g.title}」${STATE[g.state]}，${count(g)}${now ? `，${WORD[now.state]}：${now.title}${now.note ? `（${oneLine(now.note, 60)}）` : ''}` : ''}`
  }).join('\n')
}

export function goalOf(id: string): StoredGoal {
  const g = hub.db.goals.get(id)
  if (!g) throw new Friendly(L('没有这个目标，可能已经删掉了。', 'That goal isn’t there anymore.'), 'gone', 404)
  return g
}
export function stepOf(g: StoredGoal, id: string): GoalStep {
  const s = g.steps.find((s) => s.id === id)
  if (!s) throw new Friendly(`「${g.title}」里没有 ${id} 这一步。现在的计划：\n${planText(g)}`)
  return s
}

/** 这一轮里碰过的目标。你按停止时停的是它们 */
const touched = new Set<string>()
export const touch = (id: string) => void touched.add(id)

const dropReminder = (s: GoalStep) => {
  if (s.reminderId && hub.db.reminders.get(s.reminderId)) hub.deleteReminder(s.reminderId)
  delete s.reminderId
}

function save(g: StoredGoal): StoredGoal {
  g.updated = Date.now()
  // 每一步都有了结果，就是办完了
  if (g.state === 'active' && g.steps.every(over)) g.state = 'done'
  if (g.state !== 'paused') delete g.why
  if (g.state === 'done') g.steps.forEach(dropReminder)
  return hub.putGoal(g)
}

export function create(a: { title: string; aim?: string; steps: string[] }, by: Pick<StoredGoal, 'tainted' | 'outside'>): StoredGoal {
  const title = oneLine(a.title, 60)
  const live = hub.db.goals.all().filter((g) => g.state !== 'done')
  const same = live.find((g) => g.title === title)
  if (same) throw new Friendly(`已经有这个目标了，用 plan_update 改它。\n${planText(same)}`)
  if (live.length >= MAX_LIVE) throw new Friendly('手上没办完的目标太多了，先办完或删掉几个。')
  const steps = a.steps.map((x) => oneLine(x, 120)).filter(Boolean).slice(0, 12)
  if (steps.length < 2) throw new Friendly('只有一步的事不用列计划，直接做。')
  const now = Date.now()
  return hub.putGoal({ id: uid('g').slice(0, 7), title, ...(a.aim ? { aim: oneLine(a.aim, 200) } : {}), state: 'draft', steps: steps.map((title, i) => ({ id: `s${i + 1}`, title, state: 'todo' })), n: steps.length, at: now, updated: now, ...by })
}

const go = (g: StoredGoal) => `${planText(g)}\n\n从还没做的第一步开始，能接着做的就一直做下去。开始和做完一步都用 plan_update 记下来。`
/** 弹着的那张卡片还在等的话，把结果交给它；没有就另外说一声 */
function answer(g: StoredGoal, text: string) {
  const c = g.itemId && hub.db.calls.all().find((x) => x.itemId === g.itemId && x.state === 'waiting')
  if (c) resolve(c, text)
  else tell(text, { event: { label: GOAL() }, about: g.title, tainted: g.tainted, outside: g.outside })
}
const GOAL = () => L('目标', 'Goal')

export function begin(g: StoredGoal, say = true): StoredGoal {
  const fresh = g.state === 'draft'
  g.state = 'active'
  delete g.seen
  g.auto = 0
  for (const s of g.steps) {
    const r = s.reminderId && hub.db.reminders.get(s.reminderId)
    if (r && r.paused) {
      delete r.paused
      if (!r.repeat && ['time', 'task'].includes(r.kind) && r.at <= Date.now()) r.held = true
      hub.putReminder(r)
    }
  }
  save(g)
  touch(g.id)
  if (g.state === 'active') {
    hub.log({ kind: 'remind', title: L(`${fresh ? '开始' : '接着'}办：${g.title}`, `${fresh ? 'Started' : 'Continued'}: ${g.title}`), ...(g.itemId ? { itemId: g.itemId } : {}) })
    if (say) answer(g, `用户${fresh ? '同意了计划，点了开始' : '让你接着办'}。${go(g)}`)
  }
  return g
}

export function pause(g: StoredGoal, why?: string): StoredGoal {
  g.state = 'paused'
  if (why) g.why = why
  else delete g.why
  // 停着的时候，它在等的也不来叫
  for (const s of g.steps) {
    const r = s.reminderId && hub.db.reminders.get(s.reminderId)
    if (r && !r.done) hub.putReminder({ ...r, paused: true })
  }
  return save(g)
}

export function remove(id: string) {
  const g = goalOf(id)
  g.steps.forEach(dropReminder)
  hub.deleteGoal(id)
  touched.delete(id)
  if (g.state === 'draft') answer(g, `用户说「${g.title}」先不做，计划删掉了。`)
  else tell(`用户删掉了目标「${g.title}」，不用再做。`, { quiet: true })
}

/** 卡片上的「开始」和「先不做」 */
export function planAction(goalId: string, a: CardAction) {
  const g = goalOf(goalId)
  if (g.state !== 'draft') throw new Friendly(L('这个计划已经开始了。', 'This plan has already started.'), 'late', 409)
  if (a.type === 'approve') return void begin(g)
  if (a.type === 'deny') return remove(goalId)
  throw new Friendly(L('这张卡片不能这样操作。', 'That doesn’t work on this card.'))
}

/** 用户在界面上改。steps 给的是整个新的样子 */
export function edit(id: string, b: Record<string, unknown>): StoredGoal {
  const g = goalOf(id)
  const was = planText(g)
  if (typeof b.title === 'string' && b.title.trim()) g.title = oneLine(b.title, 60)
  if (typeof b.aim === 'string') g.aim = oneLine(b.aim, 200) || undefined
  let added = false
  if (Array.isArray(b.steps)) {
    const next: GoalStep[] = []
    for (const x of b.steps.slice(0, 30) as { id?: unknown; title?: unknown }[]) {
      const title = oneLine(String(x?.title ?? ''), 120)
      if (!title) continue
      const old = g.steps.find((s) => s.id === x.id && !next.includes(s))
      if (old) old.title = title
      else added = true
      next.push(old ?? { id: `s${++g.n}`, title, state: 'todo' })
    }
    if (!next.length) throw new Friendly(L('至少留一步。不想做了就删掉整个目标。', 'Keep at least one step. To drop it, delete the whole goal.'), 'steps')
    for (const s of g.steps) if (!next.includes(s)) dropReminder(s)
    g.steps = next
  }
  // 办完以后又加了一步，就是还要接着办
  if (g.state === 'done' && added && b.state === undefined) b = { ...b, state: 'active' }
  const changed = planText(g) !== was
  if (b.state === 'active' && g.state !== 'active') return begin(g)
  if (b.state === 'paused' && g.state === 'active') pause(g)
  else if (b.state === 'done' && g.state !== 'done') {
    g.state = 'done'
    save(g)
  } else save(g)
  delete g.seen
  hub.db.goals.put(g)
  if (g.state !== 'draft' && (changed || b.state)) tell(`用户在「目标」里改了计划，现在是：\n${planText(g)}`, { quiet: true })
  return g
}

export interface Update {
  title?: string
  aim?: string
  state?: string
  steps?: { id: string; state?: string; note?: string; you?: boolean }[]
  add?: { title: string; after?: string }[]
}
/** AI 记进度、改计划 */
export function update(id: string, a: Update, by: Pick<StoredGoal, 'tainted' | 'outside'>): string {
  const g = goalOf(id)
  touch(id)
  if (a.title) g.title = oneLine(a.title, 60)
  if (a.aim) g.aim = oneLine(a.aim, 200)
  // 先全部对一遍再动手，不会改了一半才说编号不对
  const list = (a.steps ?? []).map((x) => ({ x, s: stepOf(g, x.id) }))
  for (const { x, s } of list) {
    if (x.state && x.state !== s.state) {
      s.state = x.state as GoalStep['state']
      plan.moves++
      if (s.state !== 'waiting') {
        dropReminder(s)
        delete s.you
      }
      // 换了状态，原来那句「在等什么」就过时了
      delete s.note
    }
    if (x.note) s.note = oneLine(x.note, 200)
    if (s.state === 'waiting' && x.you) s.you = true
  }
  for (const x of a.add ?? []) {
    if (g.steps.length >= 30) throw new Friendly('步骤太多了，把几步合成一步。')
    const at = x.after ? g.steps.indexOf(stepOf(g, x.after)) + 1 : g.steps.length
    g.steps.splice(at, 0, { id: `s${++g.n}`, title: oneLine(x.title, 120), state: 'todo' })
  }
  if (by.tainted) g.tainted = true
  if (by.outside) g.outside = true
  if (a.state === 'dropped') {
    g.steps.forEach(dropReminder)
    hub.deleteGoal(id)
    return `目标「${g.title}」删掉了。`
  }
  if (a.state === 'active' && g.state !== 'active') {
    // 是用户在对话里说的开始，那张卡片不用再等
    for (const c of hub.db.calls.all()) if (g.itemId && c.itemId === g.itemId && c.told) hub.db.calls.delete(c.id)
    begin(g, false)
    return go(g)
  }
  if (a.state === 'paused' && g.state === 'active') pause(g)
  else if (a.state === 'done') {
    g.state = 'done'
    save(g)
  } else save(g)
  const next = g.steps.find((s) => s.state === 'doing') ?? g.steps.find((s) => s.state === 'todo')
  if (g.state === 'done') return `记下了，「${g.title}」全部办完了。告诉用户结果：每一步定了什么、还有什么要留意的。`
  return `记下了，${count(g)}。${next ? `${next.state === 'doing' ? '正在做' : '下一步'}：[${next.id}] ${next.title}` : '剩下的都在等。'}${a.add?.length ? `\n现在的计划：\n${planText(g)}` : ''}`
}

// ---------- 和提醒接上 ----------
/** 这一步在等一个提醒 */
export function waitOn(r: StoredReminder, note: string) {
  const g = goalOf(r.goal!.id)
  const s = stepOf(g, r.goal!.step)
  if (s.reminderId !== r.id) dropReminder(s)
  Object.assign(s, { state: 'waiting', note: oneLine(note, 200), reminderId: r.id })
  delete s.you
  plan.moves++
  touch(g.id)
  save(g)
}
/** 等的提醒到了。返回要一起告诉 AI 的话；目标已经不在办了就返回 undefined */
export function woke(r: StoredReminder): string | undefined {
  const g = hub.db.goals.get(r.goal!.id)
  const s = g?.steps.find((s) => s.reminderId === r.id)
  if (!g || !s || g.state !== 'active') return
  s.state = 'doing'
  delete s.reminderId
  delete s.note
  delete g.seen
  g.auto = 0
  touch(g.id)
  save(g)
  return `\n\n这是目标里 [${s.id}] 在等的。先按上面的情况办这一步，再接着往下做；等着的条件没出现，就想别的办法，要用户决定的就问。\n${go(g)}`
}

// ---------- 自己接着做 ----------
const sign = (g: StoredGoal) => g.steps.map((s) => s.id + s.state + (s.note ?? '')).join('|')

/** 用户说话了：自己做了几轮重新数 */
export function spoke() {
  for (const g of hub.db.goals.all()) if (g.auto) hub.db.goals.put({ ...g, auto: 0 })
}

/** 闲下来以后，没办完的接着办。每次只叫一件；叫过了、还是没有进展的不再叫 */
export function proceed() {
  // 每几秒来一次，手上没有事的时候要很快就走
  const live = hub.db.goals.all().filter((g) => g.state === 'active')
  if (!live.length) return touched.clear()
  if (hub.demo || talking.on || hub.run.state !== 'idle' || hub.db.inbox.all().length || getMeta('failed:' + hub.space, false) || !ai.state().configured) return
  // 有卡片在等你点，先等你
  if (hub.db.calls.all().some((c) => c.state === 'running')) return
  touched.clear()
  for (const g of live) {
    if (!g.steps.some((s) => s.state === 'todo' || s.state === 'doing') || g.seen === sign(g)) continue
    touch(g.id)
    if ((g.auto ?? 0) >= MAX_AUTO) {
      pause(g, L('自己做了很多步，等你看一眼', 'Did a lot on its own, waiting for you to look'))
      return tell(`目标「${g.title}」你已经自己接着做了很多轮，先停下来。用两三句话告诉用户做到哪了、卡在哪，问要不要继续。\n${planText(g)}`, { event: { label: GOAL() }, about: g.title, tainted: g.tainted, outside: g.outside })
    }
    hub.db.goals.put({ ...g, seen: sign(g), auto: (g.auto ?? 0) + 1 })
    return tell(`目标还没办完，现在接着做。${planText(g)}

- 能做的现在就做，做完一步用 plan_update 记下来。前面在等的不影响后面的，就先做后面的。
- 要用户决定、去做的：标成 waiting，you 填 true，note 写清楚等什么。刚才已经问过的，标好就行，不要再问一遍。
- 要等时间、等回信、等降价的：用 create_reminder，填 goal 和 step。
- 没有值得告诉用户的新结果，就只回复 <silent/>。`, { event: { label: GOAL() }, about: g.title, tainted: g.tainted, outside: g.outside })
  }
}

// 做到一半重启过的，你按停止时也要停得住
onRecover.push(() => {
  for (const g of hub.db.goals.all()) if (g.state === 'active' && g.steps.some((s) => s.state === 'doing')) touch(g.id)
})
onEnd.push((why) => {
  // 这一轮没答成（断网、余额不够）：不算叫过，好了以后还要接着办
  if (why === 'idle' && getMeta('failed:' + hub.space, false))
    for (const id of touched) {
      const g = hub.db.goals.get(id)
      if (g?.state === 'active' && g.seen) hub.db.goals.put({ ...g, seen: undefined })
    }
  if (why !== 'stop') return
  for (const id of touched) {
    const g = hub.db.goals.get(id)
    if (g?.state === 'active') pause(g, L('你按了停止', 'You pressed Stop'))
  }
  touched.clear()
})
