import { L, lang } from '../lang.ts'

/**
 * 英文的步骤名写成「Check the calendar」这样。正在做的时候要变成 Checking，做完记到「活动」里变成 Checked，
 * 接在一句话后面时开头要小写。开头那个词不认识的，照原样。
 */
const VERBS = new Map(
  `add:adding:added ask:asking:asked book:booking:booked build:building:built call:calling:called change:changing:changed check:checking:checked
  choose:choosing:chose clean:cleaning:cleaned clear:clearing:cleared click:clicking:clicked close:closing:closed compare:comparing:compared connect:connecting:connected
  control:controlling:controlled convert:converting:converted copy:copying:copied create:creating:created delete:deleting:deleted double-click:double-clicking:double-clicked
  download:downloading:downloaded draft:drafting:drafted edit:editing:edited fetch:fetching:fetched fill:filling:filled find:finding:found fix:fixing:fixed get:getting:got
  go:going:went install:installing:installed launch:launching:launched list:listing:listed lock:locking:locked look:looking:looked make:making:made measure:measuring:measured
  merge:merging:merged move:moving:moved open:opening:opened order:ordering:ordered organize:organizing:organized pause:pausing:paused pick:picking:picked play:playing:played
  prepare:preparing:prepared press:pressing:pressed put:putting:put read:reading:read record:recording:recorded remove:removing:removed rename:renaming:renamed
  reply:replying:replied restart:restarting:restarted resume:resuming:resumed review:reviewing:reviewed right-click:right-clicking:right-clicked run:running:ran
  save:saving:saved schedule:scheduling:scheduled scroll:scrolling:scrolled search:searching:searched see:seeing:saw send:sending:sent set:setting:set show:showing:showed
  skip:skipping:skipped sort:sorting:sorted start:starting:started stop:stopping:stopped summarize:summarizing:summarized switch:switching:switched take:taking:took
  test:testing:tested tidy:tidying:tidied translate:translating:translated turn:turning:turned type:typing:typed unlock:unlocking:unlocked update:updating:updated
  upload:uploading:uploaded use:using:used view:viewing:viewed wait:waiting:waited write:writing:wrote`
    .split(/\s+/)
    .map((x) => x.split(':') as [string, string, string])
    .map(([a, now, past]) => [a, [now, past]] as const),
)
const PAST = new Set([...VERBS.values()].map((v) => v[1]))
const turn = (s: string, i: 0 | 1) =>
  s.replace(/^[A-Za-z]+(-click)?(?=\s|$)/, (w) => {
    const v = VERBS.get(w.toLowerCase())?.[i]
    return v ? (/^[A-Z]/.test(w) ? v[0]!.toUpperCase() + v.slice(1) : v) : w
  })

/** 「看日程」→「正在看日程」 */
export const doingText = (s: string) => (lang() === 'en' ? turn(s, 0) : '正在' + s)
/** 做完了的说法。中文不用变 */
export const didText = (s: string) => (lang() === 'en' ? turn(s, 1) : s)
/** 接在一句话中间：Check the calendar → check the calendar。名字、月份、PDF、I’ll 这些不变 */
export const low = (s: string) => (lang() === 'en' ? s.replace(/^[A-Z][a-z]+(-click)?(?=[ ,.]|$)/, (w) => (VERBS.has(w.toLowerCase()) || PAST.has(w.toLowerCase()) || /^(Today|Tomorrow|Yesterday)$/.test(w) ? w.toLowerCase() : w)) : s)
/** 接在「I’ll」后面：开头一定是动词，不在上面的表里也改成小写 */
export const verb = (s: string) => (lang() === 'en' ? s.replace(/^[A-Z][a-z]+(?= )/, (w) => w.toLowerCase()) : s)
/** 卡片上这么长就截断。同样的意思，英文要多一倍的地方 */
export const room = (n: number) => L(n, n * 2)
/** 「甲、乙、丙」 */
export const listed = (all: string[]) => all.join(L('、', ', '))
