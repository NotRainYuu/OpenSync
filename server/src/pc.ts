import type { ServerResponse } from 'node:http'
import { hostname } from 'node:os'
import { blocked, forbidden } from './agent/guard.ts'
import { getMeta, setMeta } from './db.ts'
import { Friendly, hub, uid } from './hub.ts'
import type { PcState } from './protocol.ts'
import { L } from './lang.ts'

/** 你的电脑。真正动手的是电脑上的 Windows 程序，这里只发指令、等结果。做什么见 shared/PROTOCOL.md */
export interface Host {
  name: string
  /** 电脑上的总开关「让它操控这台电脑」 */
  allow: boolean
}
interface Line extends Host {
  res: ServerResponse
}
interface Wait {
  line: Line
  ok: (v: any) => void
  no: (e: Error) => void
}
const lines = new Map<string, Line>()
const waits = new Map<string, Wait>()

/** 连上来过的电脑叫什么 */
const met = new Set<string>()
/** 不止一台电脑：卡片上要写清楚是哪台，哪怕另一台现在没连着 */
export const several = () => met.size > 1
/** 做事用哪台。有几台时，先用开了总开关的，再看谁最近连上 */
export const host = (): Host | undefined => [...lines.values()].reverse().sort((a, b) => Number(b.allow) - Number(a.allow))[0]
export const offline = () => new Friendly(L('电脑上的 OpenSync 没开着，或者电脑睡着了。打开它就能接着做。', 'OpenSync is not running on the PC, or the PC is asleep. Open it to carry on.'), 'offline')

/** 服务器不在你的电脑上，也就是有「云端」和「电脑」两个地方可以选。电脑关着时按上次的算 */
export const away = () => getMeta('pc:away', false)
// Windows 报的名字最多 15 个字，都是大写
const same = (name: string) => name.toUpperCase() === hostname().toUpperCase().slice(0, 15)
hub.pc = (): PcState => {
  const h = host()
  return { away: away(), ...(h ? { name: h.name } : {}) }
}
let last = ''
function changed() {
  const s = hub.pc()
  if (JSON.stringify(s) === last) return
  last = JSON.stringify(s)
  hub.emit({ type: 'pc', pc: s })
}

/** 电脑连上来等活干。同一台后来的顶掉先来的 */
export function jobs(res: ServerResponse, name: string, allow: boolean) {
  lines.get(name)?.res.end()
  const line: Line = { name, allow, res }
  // 删了再放，最近连上的排在最后
  lines.delete(name)
  lines.set(name, line)
  met.add(name)
  setMeta('pc:away', !same(name))
  changed()
  res.writeHead(200, { 'content-type': 'application/x-ndjson; charset=utf-8', 'cache-control': 'no-store', 'x-accel-buffering': 'no' })
  res.write('\n')
  const beat = setInterval(() => res.write('\n'), 15_000)
  res.on('close', () => {
    clearInterval(beat)
    if (lines.get(name) === line) lines.delete(name), changed()
    for (const [id, p] of pipes) if (p.line === line) pipes.delete(id), p.end(gone())
    for (const [id, w] of waits) if (w.line === line) waits.delete(id), w.no(new Friendly(L('电脑断开了，这一步不知道做没做成。先看一眼现在的样子再决定。', 'The PC disconnected, so this step may or may not have worked. Look at how things are now before deciding.'), 'unsure'))
  })
}

export function result(b: { id?: string; ok?: boolean; value?: unknown; code?: string; message?: string }) {
  const w = waits.get(String(b.id))
  if (!w) return
  waits.delete(String(b.id))
  if (b.ok) return w.ok(b.value ?? {})
  const m = String(b.message || L('没做成。', 'It did not work.'))
  w.no(
    b.code === 'blocked' ? blocked(m)
      : b.code === 'never' ? forbidden(m)
      // 当成登录过期：对话里会弹「重新连接」，点了就在电脑上问要不要打开
      : b.code === 'off' ? new Friendly(L('电脑上的「让它操控这台电脑」关着。', 'Control of this PC is turned off on the PC.'), 'expired')
        : b.code === 'user' ? new Friendly(L('用户正在用电脑，等了一会儿也没停手。告诉用户做到哪里了，说一声「继续」就接着做。', 'The PC was in use the whole time, so it stopped here. Say how far it got. A “continue” from the user picks it up again.'), 'user')
          : new Friendly(m, b.code || 'bad'),
  )
}

/** 后台的命令跑完了，由 tools/pc.ts 决定怎么说 */
export const onDone: ((t: Task) => void)[] = []
export interface Task {
  id: string
  what: string
  seconds: number
  running: boolean
  code?: number | null
  out?: string
  cut?: boolean
}
export const finished = (t: Task) => onDone.forEach((f) => f(t))

/** 只认这台电脑上的路径。网络地址本身就能把内容带出去 */
function local(args: object) {
  for (const [k, v] of Object.entries(args)) {
    if (!['path', 'to', 'in', 'cwd'].includes(k) || typeof v !== 'string') continue
    const p = v.trim().replace(/^["']+/, '')
    if (/^[\\/]/.test(p) || p.slice(2).includes(':') || (p.slice(0, 2).includes(':') && !/^[a-z]:/i.test(p))) throw forbidden(L('只能用这台电脑上的文件和文件夹，不能写网络地址。', 'Only files and folders on this PC work here, not network addresses.'))
  }
}

/** 让电脑做一件事。at 是哪一台，不写就现挑 */
export async function pc<T = any>(op: string, args: object = {}, o: { ms?: number; signal?: AbortSignal; at?: string } = {}): Promise<T> {
  local(args)
  const line = (o.at ? lines.get(o.at) : host()) as Line | undefined
  if (!line && o.at && lines.size) throw new Friendly(L(`「${o.at}」没连着，没有换到别的电脑上做。打开它就能接着做。`, `“${o.at}” is not connected, and nothing was done on another PC. Turn it on to carry on.`), 'offline')
  if (!line) return Promise.reject(offline())
  const id = uid('j')
  const ms = o.ms ?? 20_000
  return new Promise<T>((ok, no) => {
    const stop = () => {
      if (!waits.delete(id)) return
      line.res.write(JSON.stringify({ id, cancel: true }) + '\n')
      no(o.signal?.aborted ? (o.signal.reason as Error) : new Friendly(L('电脑很久没有回应，这一步不知道做没做成。先看一眼现在的样子再决定。', 'The PC did not answer for a long time, so this step may or may not have worked. Look at how things are now before deciding.'), 'unsure'))
    }
    // 用户正在用电脑时，那边会等 60 秒
    const timer = setTimeout(stop, ms + 70_000).unref()
    const end = <A>(f: (a: A) => void) => (a: A) => {
      clearTimeout(timer)
      o.signal?.removeEventListener('abort', stop)
      f(a)
    }
    waits.set(id, { line, ok: end(ok), no: end(no) })
    if (o.signal?.aborted) return stop()
    o.signal?.addEventListener('abort', stop, { once: true })
    line.res.write(JSON.stringify({ id, op, args, ms }) + '\n')
  })
}

// ---------- 和电脑上的官方 AI 程序说话 ----------

/** 电脑上开着的一个官方程序。只能是那几个，能说的话也由电脑那边过一遍 */
export interface Pipe {
  say(o: object): void
  close(): void
}
interface Tube {
  line: Line
  seq: number
  take(line: string): void
  end(why: string): void
}
const pipes = new Map<string, Tube>()
const gone = () => L('电脑上的 OpenSync 没开着，或者电脑睡着了。', 'OpenSync is not running on the PC, or the PC is asleep.')

export async function openPipe(args: object, take: (line: string) => void, end: (why: string) => void): Promise<Pipe> {
  const h = host()
  const line = h && lines.get(h.name)
  if (!line) throw offline()
  const id = uid('p')
  pipes.set(id, { line, seq: 0, take, end })
  try {
    await pc('acc_open', { pipe: id, ...args }, { at: line.name, ms: 5_000 })
  } catch (e) {
    pipes.delete(id)
    throw e
  }
  const write = (o: object) => pipes.has(id) && line.res.write(JSON.stringify({ id, ...o }) + '\n')
  return {
    say: (o) => void write({ op: 'acc_say', args: { line: o } }),
    close: () => void (write({ op: 'acc_close' }), pipes.delete(id)),
  }
}
/** 官方程序说了几行，或者它自己关了 */
export function piped(b: { pipe?: string; seq?: number; lines?: string[]; end?: string }) {
  const id = String(b.pipe)
  const p = pipes.get(id)
  // 没说到的会再说一次，不能听成两遍
  if (!p || !(Number(b.seq) > p.seq)) return { open: !!p }
  p.seq = Number(b.seq)
  for (const l of Array.isArray(b.lines) ? b.lines : []) p.take(String(l))
  if (typeof b.end === 'string') pipes.delete(id), p.end(b.end || L('它自己关掉了，再试一次。', 'It closed by itself. Try again.'))
  return { open: pipes.has(id) }
}
