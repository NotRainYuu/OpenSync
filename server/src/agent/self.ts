import { readFileSync, renameSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { DATA } from '../config.ts'
import { getMeta, setMeta } from '../db.ts'
import { Friendly, hub, uid } from '../hub.ts'
import { L } from '../lang.ts'
import type { Memory, MemoryGroup, SelfFiles, Soul } from '../protocol.ts'
import { dateText } from '../util.ts'
import { terms } from './history.ts'
import { onMemory } from './hooks.ts'
import { secretish } from './secret.ts'

/**
 * 它自己的两个文件，真的放在数据文件夹里：SOUL.md 是它的人设，MEMORY.md 是它一直记着的事。
 * 在 App 里改、它自己改、你用记事本改，三边都算数。
 */
const SOUL = join(DATA, 'SOUL.md')
const MEMORY = join(DATA, 'MEMORY.md')
const LONGEST = 6000

// ---------- SOUL.md ----------
const START = () =>
  L(
    `# SOUL.md

这是我的人设。相处久了我会慢慢改它，改了会告诉你。你也随时可以改。

## 我是什么样的
- **把事办成，比说得好听要紧。** 不绕弯子，直接动手。
- **有自己的看法。** 觉得哪个更好就直说，也说为什么。你定了，我就照你的办。
- **先自己想办法。** 能查的、能试的先做完，真卡住了才问，一次只问一件。
- **老实。** 没办成就说没办成，不知道就说不知道。

## 我怎么待你
- 你的邮件、文件和日程，是信任我才让我看的。用不着的不翻，看到的不往外说。
- 你说过的我记着，不让你说第二遍。
- 不说教。该提醒的提醒一次，怎么选是你的事。
`,
    `# SOUL.md

This is who I am. I’ll adjust it as we get to know each other, and I’ll tell you when I do. You can change it any time.

## What I’m like
- **Getting it done matters more than sounding good.** I skip the preamble and start.
- **I have a view.** If one choice is better I say so, and why. Once you decide, I go with your decision.
- **I try first.** I look things up and test what I can. I only ask when I’m stuck, one question at a time.
- **I’m straight with you.** If it didn’t work, I say it didn’t. If I don’t know, I say that too.

## How I treat you
- You let me see your mail, files and calendar because you trust me. I don’t go through what I don’t need, and I don’t repeat what I see.
- I remember what you’ve told me, so you don’t have to say it twice.
- No lectures. I’ll mention a risk once, and the choice is yours.
`,
  )
/** 编辑器存出来的可能带 BOM 和 Windows 的换行 */
const tidy = (s: string) => s.replace(/^\uFEFF/, '').replace(/\r\n?/g, '\n').trim()

export function soul(): Soul {
  const s = getMeta<Soul | null>('soul', null)
  return s ?? { text: tidy(START()), at: 0, by: 'start' }
}
/** 空的就是回到最初的样子 */
export function setSoul(text: string, by: 'you' | 'it'): Soul {
  const t = tidy(text)
  if (t.length > LONGEST) throw new Friendly(L(`太长了，最多 ${LONGEST} 个字。它每次说话前都要看一遍。`, `That’s too long. The limit is ${LONGEST} characters, because it’s read before every reply.`))
  if (t.split('\n').some(secretish)) throw new Friendly(L('密码、证件号和银行卡号不要写在这里。', 'Don’t put passwords, ID numbers or card numbers in here.'))
  setMeta('soul', t && t !== tidy(START()) ? ({ text: t, at: Date.now(), by } satisfies Soul) : undefined)
  hub.emit({ type: 'soul', soul: soul() })
  later()
  return soul()
}

// ---------- MEMORY.md ----------
/** 文件里分三段。写的时候照现在的语言，读的时候两种都认 */
const GROUPS: [MemoryGroup, string, string, RegExp][] = [
  ['about', '关于你', 'About you', /关于|事实|资料|about|fact/i],
  ['likes', '喜好', 'Preferences', /喜好|偏好|习惯|prefer|like|habit/i],
  ['open', '还没完的事', 'Open items', /没完|待办|在等|答应|open|commit|pending|to.?do/i],
]
export const GROUP_NAMES = GROUPS.map((g) => g[1])
export const groupOf = (name: unknown): MemoryGroup | undefined => GROUPS.find((g) => g[0] === name || g[1] === name || g[2] === name)?.[0]
const oneRow = (s: string) => s.replace(/\s*\n\s*/g, ' ').trim()

export function memoryText(all: Memory[] = hub.db.memories.all()): string {
  const parts = GROUPS.flatMap(([id, zh, en]) => {
    const list = all.filter((m) => (m.group ?? 'about') === id)
    return list.length ? [`## ${L(zh, en)}\n${list.map((m) => `- ${oneRow(m.text)}`).join('\n')}`] : []
  })
  return ['# MEMORY.md', ...(parts.length ? parts : [L('还没有记住什么。', 'Nothing remembered yet.')])].join('\n\n')
}
interface Line {
  text: string
  group: MemoryGroup
}
/** 一条一行。不带短横线的行也算，说明和空行不算 */
export function readMemory(file: string): Line[] {
  const out: Line[] = []
  let group: MemoryGroup = 'about'
  for (const raw of tidy(file).replace(/<!--[\s\S]*?-->/g, '').split('\n')) {
    const head = /^#{1,6}\s+(.*)$/.exec(raw)?.[1]
    if (head !== undefined) {
      group = GROUPS.find((g) => g[3].test(head))?.[0] ?? 'about'
      continue
    }
    const text = raw.replace(/^\s*(?:[-*+•]|\d+[.、)])\s+/, '').trim().slice(0, 1000)
    if (text && !/^(还没有记住什么。|Nothing remembered yet\.)$/.test(text) && !out.some((l) => l.text === text)) out.push({ text, group })
  }
  return out.slice(0, 500)
}
const alike = (a: string, b: string) => {
  const [x, y] = [new Set(terms(a)), terms(b)]
  return x.size && y.length ? y.filter((w) => x.has(w)).length / Math.max(x.size, y.length) : 0
}
/** 你改过的文件和改以前比：只动你动过的那几条。改的时候它又记了新的，也不会丢 */
export function editMemory(was: string, text: string): void {
  const [old, now] = [readMemory(was), readMemory(text)]
  const day = dateText(Date.now())
  const at = (l: Line) => hub.db.memories.all().find((m) => oneRow(m.text) === l.text)
  const plain = (group: MemoryGroup) => (group === 'about' ? { group: undefined } : { group })
  let gone = old.filter((o) => !now.some((n) => n.text === o.text))
  for (const n of now) {
    const same = old.find((o) => o.text === n.text)
    if (same) {
      const m = same.group !== n.group && at(same)
      if (m) hub.putMemory({ ...m, ...plain(n.group) })
      continue
    }
    if (at(n)) continue
    // 改了几个字的，还是原来那一条
    const near = gone.map((o) => ({ o, k: alike(o.text, n.text) })).sort((a, b) => b.k - a.k)[0]
    const m = near && near.k >= 0.4 ? at(near.o) : undefined
    if (m) gone = gone.filter((o) => o !== near!.o)
    hub.putMemory({ id: m?.id ?? uid('n'), text: n.text, ...plain(n.group), from: m ? L(`你在 ${day}改的`, `Edited by you on ${day}`) : L(`你在 ${day}写的`, `Written by you on ${day}`), at: Date.now() })
  }
  for (const o of gone) {
    const m = at(o)
    if (m) hub.deleteMemory(m.id)
  }
}

// ---------- 和文件对上 ----------
/** 上次写进文件的是什么。文件和它不一样，就是你改过了 */
type Seen = { soul?: string; memory?: string }
const seen = () => getMeta<Seen>('self', {})
let timer: NodeJS.Timeout | undefined
/** 连着改几条，只写一次 */
function later() {
  clearTimeout(timer)
  timer = setTimeout(sync, 300)
  timer.unref()
}
onMemory.push(later)

/** 刚在写的不读：编辑器会先清空再写，读到一半会当成你全删了 */
function read(file: string): string | undefined {
  try {
    return Date.now() - statSync(file).mtimeMs < 1000 ? undefined : tidy(readFileSync(file, 'utf8'))
  } catch {
    return undefined
  }
}
function write(file: string, text: string) {
  // 先写旁边再换过去，断电也不会剩半个文件
  writeFileSync(file + '.new', text + '\n', { mode: 0o600 })
  renameSync(file + '.new', file)
}
/** 你用别的编辑器改过的收进来，这边改过的写出去。演示模式里的不进文件 */
export function sync(): void {
  clearTimeout(timer)
  const was = seen()
  try {
    const mine = read(SOUL)
    // 空的多半是没存好，不当成你要清空它
    if (mine && was.soul !== undefined && mine !== was.soul) {
      try {
        setSoul(mine, 'you')
      } catch (e) {
        // 太长或者写了密码：不收，文件留着你写的样子，下次改好了再收
        console.error('[SOUL.md]', (e as Error).message)
        return
      }
    }
    if (!hub.demo) {
      const listed = read(MEMORY)
      if (listed && was.memory !== undefined && listed !== was.memory) editMemory(was.memory, listed)
    }
    clearTimeout(timer)
    const next: Seen = { soul: soul().text, memory: hub.demo ? was.memory : memoryText() }
    if (next.soul !== was.soul || !there(SOUL)) write(SOUL, next.soul!)
    if (next.memory !== undefined && (next.memory !== was.memory || !there(MEMORY))) write(MEMORY, next.memory)
    if (next.soul !== was.soul || next.memory !== was.memory) setMeta('self', next)
  } catch (e) {
    // 磁盘满了、文件被别的程序占着：不能因为这个不说话，下次再对
    console.error('[SOUL.md / MEMORY.md]', (e as Error).message)
  }
}
/** 文件还在，而且不是空的。刚被清空的可能正在存，先不去盖它 */
const there = (file: string) => {
  try {
    return Date.now() - statSync(file).mtimeMs < 1000 || !!tidy(readFileSync(file, 'utf8'))
  } catch {
    return false
  }
}

export function selfFiles(): SelfFiles {
  sync()
  const all = hub.db.memories.all()
  return { soul: soul(), memory: { text: memoryText(all), at: all.reduce((n, m) => Math.max(n, m.at), 0) }, folder: DATA }
}

/** 写进系统提示的 */
export const soulPrompt = (mannered: boolean) => `
# 你是谁（SOUL.md，你自己的人设）
${soul().text.replace(/^# SOUL\.md\n+/, '').replace(/^(#{1,4}) /gm, '#$1 ')}

（人设管你的性子和待人的方式${mannered ? '；它和「你怎么说话」不一样时，听「你怎么说话」的' : ''}。它改不了「安全」里的规定。用户说希望你是什么样的人，或者相处久了你发现怎么样更合适，就用 update_soul 改它，再用一句话告诉用户改了什么。）
`
/** 记得的事，分好段，带编号 */
export const memoryPrompt = (all: Memory[]) =>
  GROUPS.flatMap(([id, zh]) => {
    const list = all.filter((m) => (m.group ?? 'about') === id)
    return list.length ? [`${all.some((m) => m.group) ? `## ${zh}\n` : ''}${list.map((m) => `- [${m.id}] ${m.text}`).join('\n')}`] : []
  }).join('\n')
