import { change, drop, keep, linkOf, madeOf, pdf, textOf, wav } from '../agent/made.ts'
import { parse, toHtml } from '../agent/md.ts'
import { docx, xlsx } from '../agent/office.ts'
import { t, type Ctx, type ToolDef } from '../agent/tool.ts'
import { room } from '../agent/wording.ts'
import { Friendly, hub, publicMade, type StoredMade } from '../hub.ts'
import { L } from '../lang.ts'
import { speak } from '../voice/voices.ts'
import { clip, oneLine, sleep, whenText } from '../util.ts'

const KIND = { app: '小工具', pdf: 'PDF', word: 'Word', sheet: 'Excel', text: '文本', audio: '音频' }
const KIND_EN = { app: 'mini app', pdf: 'PDF', word: 'Word file', sheet: 'Excel file', text: 'text file', audio: 'audio file' }
/** a PDF、an Excel file */
const an = (s: string) => (/^[aeiou]/i.test(s) ? 'an ' : 'a ') + s
const EXT = ['txt', 'md', 'csv', 'json', 'ics', 'srt', 'vtt']
/** 表格软件会把这些开头的当算式运行 */
const calm = (csv: string) => csv.replace(/(^|[,;\t\n])("?)(?=[=@+-])(?![+-]?[\d.][\d.,]*%?"?(?:[,;\t\r\n]|$))/g, "$1$2'")

function give(m: StoredMade, c: Ctx, again = false) {
  c.show({ type: 'made', made: publicMade(m) })
  hub.log({ kind: 'write', title: L(`${again ? '改好了' : '做好了'}${KIND[m.kind]}：${m.title}`, `${again ? 'Updated' : 'Made'} ${an(KIND_EN[m.kind])}: ${m.title}`), detail: m.file.name })
  const link = linkOf(m)
  return `${again ? '改好了' : '做好了'}，卡片已经显示，用户点一下就能打开。编号 ${m.id}。${link ? `链接：${link}（有链接的人都能打开，也能改里面的内容）。填的内容存在服务器上，手机和电脑打开看到的是同一份` : `文件名：${m.file.name}`}`
}
/** 有外部内容在场时，它可能被骗着把你的信息拼进网址里 */
function links(html: string, c: Ctx, had: string) {
  // 只看写明 http 的：网页代码里的 document.body 也长得像网址
  const odd = c.outside ? (html.match(/https?:\/\/[^\s"'<>`\\)]+/gi) ?? []).filter((u) => !/^https?:\/\/www\.w3\.org\//.test(u) && !had.includes(u) && !c.seen(u)) : []
  if (odd.length) throw new Friendly(`里面有来路不明的网址：${odd.slice(0, 3).join('、')}。只能放用户给的，或搜索、网页里本来就有的。去掉再做。`)
}
/** had：改之前的样子，里面原来就有的网址不用再查 */
function checkHtml(html: string, c: Ctx, had = '') {
  if (html.length < 40 || !/<\w/.test(html)) throw new Friendly('html 要是一个完整的网页。')
  if (html.length > 400_000) throw new Friendly('太大了，精简一点。')
  const out = /<(?:script|link|img|iframe|video|audio|source)\b[^>]*\b(?:src|href)\s*=\s*["']?\s*(?:https?:)?\/\/[^\s"'>]*/i.exec(html)?.[0] ?? /@import\s+(?:url\()?["']?(?:https?:)?\/\/[^\s"')]*/i.exec(html)?.[0]
  if (out) throw new Friendly(`小工具里不能连网，这一处加载不出来：${clip(out, 160)}。脚本和样式直接写在网页里，图片用内联 SVG 或表情。`)
  if (/\bfetch\s*\(|\bXMLHttpRequest\b|\b(WebSocket|EventSource|WebTransport|RTC[A-Z]\w+|webkitRTC\w+|sendBeacon)\b|rel\s*=\s*["']?(preconnect|dns-prefetch|prefetch)/i.test(html)) throw new Friendly('小工具里不能请求网络。要用的数据先查好，直接写在网页里；要存的内容用 localStorage。')
  links(html, c, had)
}

export const makeTools: ToolDef[] = [
  {
    name: 'make_file',
    description: '做一个文件给用户下载：PDF、Word、Excel，或 txt、csv、ics 等文本。报告、合同草稿、简历、行程单、清单、报价、账目、日历文件都用它。对话里会出现卡片，不用再把内容抄一遍。改一个做过的，就按新的内容再做一次。',
    parameters: t.obj(
      {
        kind: t.str('哪一种', { enum: ['pdf', 'word', 'sheet', 'text'] }),
        title: t.str('标题，也是文件名，不带后缀'),
        content: t.str('pdf 和 word：正文，用 Markdown 写，可以有标题、列表、表格、引用，写完整，像要交给别人看的成品。text：文件的原文'),
        sheets: t.list(t.obj({ name: t.str('表名'), rows: { type: 'array', description: '第一行是表头，后面一行一条。数字写成数字，日期写成 2026-12-31，可以用 =SUM(B2:B9) 这样的算式', items: { type: 'array', items: {} } } }, ['name', 'rows']), 'sheet 才填：一张或几张表'),
        ext: t.str('text 才填：后缀', { enum: EXT }),
        note: t.str('一句话说明里面是什么'),
      },
      ['kind', 'title'],
    ),
    kind: 'write',
    free: '只在自己的服务器上做一个文件，你点了才会下载',
    looks: true,
    label: (a) => L(`做${KIND[a.kind as 'pdf'] ?? '文件'}：`, `Make ${an(KIND_EN[a.kind as 'pdf'] ?? 'file')}: `) + oneLine(String(a.title ?? ''), room(20)),
    async run(a, c) {
      if (a.kind === 'sheet') {
        const sheets = (a.sheets ?? []).filter((s: any) => Array.isArray(s.rows) && s.rows.length)
        if (!sheets.length) throw new Friendly('少了 sheets，表里要有内容。')
        return give(await keep('sheet', a.title, 'xlsx', xlsx(sheets.map((s: any) => ({ name: s.name, rows: s.rows.map((r: unknown) => (Array.isArray(r) ? r : [r])) }))), a.note), c)
      }
      const text = String(a.content ?? '')
      if (!text.trim()) throw new Friendly('少了 content，要有内容。')
      if (a.kind === 'text') {
        const ext = EXT.includes(a.ext) ? a.ext : 'txt'
        // 带上开头的标记，Excel 打开 csv 才不会乱码
        return give(await keep('text', a.title, ext, Buffer.from(ext === 'csv' ? '\ufeff' + calm(text) : text), a.note), c)
      }
      const blocks = parse(text)
      return give(a.kind === 'word' ? await keep('word', a.title, 'docx', docx(a.title, blocks), a.note) : await keep('pdf', a.title, 'pdf', await pdf(toHtml(a.title, blocks)), a.note), c)
    },
  },
  {
    name: 'make_app',
    description: `做一个用户能打开来用的小工具：记账本、习惯打卡、旅行清单、投票、计时器、换算器、学习卡片、仪表盘……是一个网页，手机和电脑都能开，里面存的内容会留着。用户说「做个能……的东西」「帮我弄个表能自己填」时用。
新做的填 html；改做过的填 id 和 edits，只改要改的几处，用户存的内容不会丢。改之前先用 made_read 看现在的样子。`,
    parameters: t.obj(
      {
        title: t.str('名字，短一点'),
        note: t.str('一句话说明能做什么'),
        html: t.str('整个网页，一个文件写完：样式和脚本都写在里面，不能从网上加载任何东西，也不能请求网络。要存的内容用 localStorage：这里的 localStorage 换成了存到服务器的，手机和电脑看到同一份，不要在网页或回答里说「只存在这台设备」。先放一点有用的初始内容，不要空白页。样子：手机宽度优先，跟随系统深浅色，字够大，按钮至少 44px 高，能一下看懂怎么用；做完整，不留没做的按钮'),
        id: t.str('改做过的：它的编号'),
        edits: t.list(t.obj({ find: t.str('原来的一段，一字不差，而且只出现一次'), replace: t.str('换成什么') }, ['find', 'replace']), '改做过的：要改的几处'),
      },
      [],
    ),
    kind: 'write',
    free: '只在自己的服务器上放一个网页，它连不了网，也碰不到别的东西',
    looks: true,
    label: (a) => (a.id ? L('改小工具', 'Change the mini app') : L('做小工具：', 'Make a mini app: ') + oneLine(String(a.title ?? ''), room(20))),
    async run(a, c) {
      if (!a.id) {
        if (!a.title || !a.html) throw new Friendly('新做的要有 title 和 html。')
        checkHtml(a.html, c)
        return give(await keep('app', a.title, 'html', Buffer.from(a.html), a.note), c)
      }
      const m = madeOf(a.id)
      if (m.kind !== 'app') throw new Friendly('这个不是小工具。文件要改，就用 make_file 按新的内容再做一次。')
      const had = await textOf(m)
      let html = a.html || had
      for (const [i, e] of (a.edits ?? []).entries()) {
        const n = html.split(e.find).length - 1
        if (n !== 1) throw new Friendly(`第 ${i + 1} 处的 find ${n ? `出现了 ${n} 次，多写一点让它只对上一处` : '找不到，先用 made_read 看原文'}。一处都没有改。`)
        html = html.replace(e.find, () => e.replace)
      }
      checkHtml(html, c, had)
      return give(await change(m, html, a.title, a.note), c, true)
    },
  },
  {
    name: 'make_audio',
    description: '把一段稿子念成音频文件给用户听：每日简报、把长文章讲成播客、睡前故事、外语听力。两个人对话的，每段开头写「A：」或「B：」，会用两个声音。先把稿子写好再调用，写成说的话，不要有表格和网址。',
    parameters: t.obj({ title: t.str('标题'), script: t.str('要念的稿子，最多 6000 字'), note: t.str('一句话说明') }, ['title', 'script']),
    kind: 'write',
    free: '只念成一个音频文件，用你已经接上的语音',
    looks: true,
    label: (a) => L('录音频：', 'Record audio: ') + oneLine(String(a.title ?? ''), room(20)),
    stops: true,
    async run(a, c) {
      const script = String(a.script).trim()
      if (script.length > 6000) throw new Friendly('太长了，最多 6000 字，精简一些或者分成两段。')
      const lines: { b: boolean; text: string }[] = []
      let b = false
      for (const l of script.split(/\n+/)) {
        const who = /^\s*\**([AB甲乙])\**\s*[:：]\s*\**/i.exec(l)
        if (who) b = /[B乙]/i.test(who[1]!)
        const text = l.slice(who?.[0].length ?? 0).replace(/[*#`>|]/g, '').trim()
        if (!text) continue
        const last = lines.at(-1)
        // 同一个人的几小段合起来念，自然一些，也少请求几次
        if (last && last.b === b && last.text.length + text.length < 500) last.text += '\n' + text
        else lines.push({ b, text })
      }
      const parts = lines.flatMap((l) => (l.text.match(/[\s\S]{1,480}(?:[。！？.!?\n]|$)|[\s\S]{1,480}/g) ?? []).map((text) => ({ b: l.b, text })))
      if (!parts.length) throw new Friendly('稿子是空的。')
      const other = hub.prefs.voice === 'tide' ? 'stella' : 'tide'
      const gap = Buffer.alloc(24_000 * 2 * 0.35)
      const out: Buffer[] = []
      for (const p of parts) {
        c.signal.throwIfAborted()
        const say = () => speak(p.text, { ...hub.prefs, ...(p.b ? { voice: other, voicePitch: 0 } : {}) }, c.signal)
        // 中间断一下就全部白念了，再试一次
        out.push(await say().catch(async (e) => (c.signal.throwIfAborted(), /密钥|余额|\bkey\b|balance|credit/i.test(e.message) ? Promise.reject(e) : (await sleep(1500, c.signal), say()))), gap)
      }
      const pcm = Buffer.concat(out)
      const s = Math.round(pcm.length / 48_000)
      return give(await keep('audio', a.title, 'wav', wav(pcm, 24_000), [a.note, s >= 60 ? L(`${Math.floor(s / 60)} 分 ${s % 60} 秒`, `${Math.floor(s / 60)} min ${s % 60} s`) : L(`${s} 秒`, `${s} s`)].filter(Boolean).join(L('，', ', '))), c)
    },
  },
  {
    name: 'made_read',
    description: '看你给用户做过哪些文件和小工具；填 id 就看那一个的内容。小工具会给出用户存在里面的内容（例如这个月记的账），用户问起时用它。',
    parameters: t.obj({ id: t.str('编号。不填就列出全部'), what: t.str('小工具看哪一样，默认 data', { enum: ['data', 'html'] }) }),
    kind: 'read',
    outside: true,
    label: () => L('看做过的东西', 'Look through past files'),
    async run(a, c) {
      if (!a.id) {
        c.own = true
        const all = hub.db.made.all().sort((x, y) => y.at - x.at)
        return all.length ? all.slice(0, 60).map((m) => `[${m.id}] ${KIND[m.kind]}「${m.title}」${whenText(m.at)}${m.note ? '：' + m.note : ''}`).join('\n') : '还没做过。'
      }
      const m = madeOf(a.id)
      if (m.kind === 'app' && a.what !== 'html') {
        const d = Object.entries(m.data ?? {})
        return d.length ? `「${m.title}」里存的内容：\n${clip(d.map(([k, v]) => `${k} = ${v}`).join('\n'), 30_000)}` : `「${m.title}」里还没有存内容。`
      }
      if (m.kind === 'app' || m.kind === 'text') return clip(await textOf(m), 60_000)
      return `这是 ${KIND[m.kind]} 文件「${m.file.name}」${m.note ? '：' + m.note : ''}。内容看当时的对话，用 search_history 找。`
    },
  },
  {
    name: 'made_delete',
    description: '删掉一个你做过的文件或小工具。小工具的链接会马上失效，里面存的内容也没了。',
    parameters: t.obj({ id: t.str('编号') }, ['id']),
    kind: 'write',
    label: () => L('删除做过的东西', 'Delete a past file'),
    approve(a) {
      const m = madeOf(a.id)
      const n = Object.keys(m.data ?? {}).length
      return { title: L(`删除${KIND[m.kind]}？`, `Delete this ${KIND_EN[m.kind]}?`), rows: [{ label: L('名字', 'Name'), value: m.title }, { label: L('做于', 'Made'), value: whenText(m.at) }, ...(n ? [{ label: L('注意', 'Note'), value: L('里面存的内容也会删掉，找不回来', 'What’s saved inside goes too, and can’t be recovered') }] : [])], confirm: L('删除', 'Delete'), done: L(`删了「${m.title}」`, `Deleted “${m.title}”`), danger: true, grave: true }
    },
    run(a) {
      const m = madeOf(a.id)
      drop(m.id)
      return `删掉了「${m.title}」。`
    },
  },
]
