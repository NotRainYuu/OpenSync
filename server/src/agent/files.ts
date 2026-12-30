import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import { inflateRawSync } from 'node:zlib'
import { FILES } from '../config.ts'
import type { FileRef } from '../protocol.ts'
import { clip, DAY, decodeHtml, htmlToText, stripTags } from '../util.ts'

const LIMIT = 40_000
/** 表格里一格最多要多少字，全部工作表加起来最多多少字 */
const CELL = 3000
const SHEETS = 36_000

/** 把附件变成 AI 能读的文字 */
export async function fileText(f: FileRef): Promise<string> {
  try {
    return clip(await toText(await readFile(join(FILES, f.id)), f.mime, f.name), LIMIT) || '（文件里没有文字，可能是扫描件或图片。可以让用户截图发过来。）'
  } catch (e) {
    console.error('[读附件]', f.name, e)
    return '（这个文件读不出来，可能坏了或加了密码。）'
  }
}

/** tab 只读表格里的这一张 */
export async function toText(b: Buffer, mime: string, name = '', tab?: string): Promise<string> {
  const ext = /\.([a-z0-9]+)$/i.exec(name)?.[1]?.toLowerCase() ?? ''
  if (mime.includes('pdf') || ext === 'pdf') {
    const { extractText } = await import('unpdf')
    const { text } = await extractText(new Uint8Array(b), { mergePages: true })
    return text.trim()
  }
  if (['docx', 'xlsx', 'pptx'].includes(ext) || mime.includes('officedocument')) return office(b, tab)
  if (mime.includes('html')) return htmlToText(b.toString('utf8')).text
  if (/^text\/|json|xml|javascript|csv|yaml/.test(mime) || /^(txt|md|csv|json|log|xml|ya?ml|ini|toml|js|ts|py|rs|swift|java|c|h|cpp|go|sql|sh|ps1|ics|vcf|srt)$/.test(ext)) return decode(b)
  return `（暂时读不了 ${ext || mime} 格式的文件。）`
}

function decode(b: Buffer): string {
  if (b[0] === 0xff && b[1] === 0xfe) return b.toString('utf16le').slice(1)
  const s = b.toString('utf8')
  // 不少中文 txt 和 csv 是 GBK 编码
  return s.includes('\ufffd') ? new TextDecoder('gb18030').decode(b) : s.replace(/^\ufeff/, '')
}

/** 一个个取出 <tag …>…</tag>。只往后找，后面没有结束标签就停，特意做坏的文件也不会卡住 */
function* blocks(x: string, tag: string): Generator<{ attrs: string; inner: string }> {
  const open = new RegExp(`<${tag}(?=[\\s/>])([^<>]*)>`, 'g')
  for (let m = open.exec(x); m; m = open.exec(x)) {
    if (m[1]!.endsWith('/')) {
      yield { attrs: m[1]!, inner: '' }
      continue
    }
    const end = x.indexOf(`</${tag}>`, open.lastIndex)
    if (end < 0) return
    yield { attrs: m[1]!, inner: x.slice(open.lastIndex, end) }
    open.lastIndex = end + tag.length + 3
  }
}
const attr = (s: string, name: string) => new RegExp(`(?:^|\\s)${name}="([^"]*)"`).exec(s)?.[1]
const xmlText = (x: string) => decodeHtml(stripTags(x))

/** Word、Excel、PPT 其实是 zip，里面是 XML */
function office(b: Buffer, tab?: string): string {
  const files = unzip(b, /^(word\/document\.xml|xl\/(sharedStrings|styles|workbook|worksheets\/[\w-]+)\.xml|xl\/_rels\/workbook\.xml\.rels|ppt\/slides\/slide\d+\.xml)$/)
  const doc = files.get('word/document.xml')
  if (doc)
    return xmlText(doc.replace(/<w:tab\/>/g, '\t').replace(/<\/w:tc>/g, ' | ').replace(/<\/w:p>|<w:br\/>/g, '\n'))
      .replace(/\n{3,}/g, '\n\n')
      .trim()
  const num = (s: string) => Number(/(\d+)\.xml$/.exec(s)?.[1])
  // 有的程序导出时给每个标签都加前缀：<x:sheet>
  for (const [k, v] of files) if (k.startsWith('xl/')) files.set(k, v.replace(/<(\/?)\w+:/g, '<$1'))
  const pages = [...files.keys()].filter((k) => /slide\d|xl\/worksheets\//.test(k)).sort((a, b) => num(a) - num(b))
  if (pages[0]?.startsWith('ppt')) return pages.map((k, i) => `第 ${i + 1} 页\n` + xmlText(files.get(k)!.replace(/<\/a:p>/g, '\n')).trim()).join('\n\n')
  return sheets(files, pages, tab)
}

/** 日期、时长和百分比在表格里存的都是数字，要看格式才知道该怎么写 */
interface Kind {
  as?: 'date' | 'span' | 'percent'
  seconds?: boolean
}
function kindOf(id: number, format = ''): Kind {
  // Excel 自己最多允许 255 个字。更长的是故意做坏的
  const code = format.slice(0, 255)
  const plain = code.replace(/"[^"]*"|\\.|\[[^[\]]*\]/g, '')
  if (id === 9 || id === 10 || plain.includes('%')) return { as: 'percent' }
  // [h]:mm 是一共多少小时，可以超过 24
  if (id === 46 || /\[(h+|m+|s+)\]/i.test(code)) return { as: 'span', seconds: id === 46 || /s/i.test(plain) || /\[s+\]/i.test(code) }
  if ((id >= 14 && id <= 22) || (id >= 27 && id <= 36) || id === 45 || id === 47 || (id >= 50 && id <= 58) || (/[ymdhs]/i.test(plain) && !/general/i.test(plain))) return { as: 'date', seconds: [19, 21, 45, 47].includes(id) || /s/i.test(plain) }
  return {}
}

/** 几张表一起放不下时，短的给全，长的平分剩下的，免得第一张把后面的全挤掉 */
function share(sizes: number[], total: number): number[] {
  const out = sizes.map(() => 0)
  let left = total
  const order = sizes.map((n, i) => ({ n, i })).sort((a, b) => a.n - b.n)
  for (const [k, { n, i }] of order.entries()) left -= out[i] = Math.min(n, Math.floor(left / (order.length - k)))
  return out
}

function sheets(files: Map<string, string>, pages: string[], only?: string): string {
  const book = files.get('xl/workbook.xml') ?? ''
  const rels = new Map([...blocks(files.get('xl/_rels/workbook.xml.rels') ?? '', 'Relationship')].map(({ attrs }) => [attr(attrs, 'Id'), 'xl/' + (attr(attrs, 'Target') ?? '').replace(/^\/?(xl\/)?/, '')]))
  const tabs = [...blocks(book, 'sheet')].map(({ attrs }, i) => ({ name: decodeHtml(attr(attrs, 'name') ?? String(i + 1)), file: rels.get(attr(attrs, 'r:id')) ?? pages[i] ?? '' })).filter((t) => files.has(t.file))
  const shared = [...blocks(files.get('xl/sharedStrings.xml') ?? '', 'si')].map((m) => clip(xmlText(m.inner), CELL))

  const styles = files.get('xl/styles.xml') ?? ''
  const custom = new Map([...blocks(styles, 'numFmt')].map(({ attrs }) => [Number(attr(attrs, 'numFmtId')), decodeHtml(attr(attrs, 'formatCode') ?? '')]))
  const known = new Map<number, Kind>()
  const kinds = [...blocks([...blocks(styles, 'cellXfs')][0]?.inner ?? '', 'xf')].map(({ attrs }) => {
    const id = Number(attr(attrs, 'numFmtId'))
    if (!known.has(id)) known.set(id, kindOf(id, custom.get(id)))
    return known.get(id)!
  })
  const from = Date.UTC(1899, 11, 30) + (/date1904="(1|true)"/.test(book) ? 1462 * DAY : 0)
  const two = (n: number) => String(n).padStart(2, '0')
  const show = (raw: string, { as, seconds }: Kind = {}) => {
    const n = Number(raw)
    if (!as || !raw || !Number.isFinite(n)) return raw
    if (as === 'percent') return Math.round(n * 1e6) / 1e4 + '%'
    if (as === 'span') {
      const s = seconds ? Math.round(Math.abs(n) * 86_400) : Math.round(Math.abs(n) * 1440) * 60
      return `${n < 0 ? '-' : ''}${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}${seconds ? ':' + two(s % 60) : ''}`
    }
    if (n < 0 || n > 2_900_000) return raw
    const t = new Date(from + (seconds ? Math.round(n * 86_400) * 1000 : Math.round(n * 1440) * 60_000)).toISOString()
    const end = seconds ? 19 : 16
    return n < 1 ? t.slice(11, end) : Number.isInteger(n) ? t.slice(0, 10) : t.slice(0, end).replace('T', ' ')
  }
  const column = (ref = '') => [.../^[A-Z]{1,3}/.exec(ref)?.[0] ?? ''].reduce((s, ch) => s * 26 + ch.charCodeAt(0) - 64, 0) - 1

  // 一张都认不出来：当作读不出内容，不说「没有这张表」
  if (!tabs.length) return ''
  const chosen = only ? tabs.filter((t) => t.name === only) : tabs
  if (!chosen.length) return `没有叫「${only}」的工作表。有：${tabs.map((t) => t.name).join('、')}`
  const all = chosen.map(({ name, file }) => {
    const rows: string[] = []
    let size = 0
    for (const r of blocks(files.get(file)!, 'row')) {
      const cells: string[] = []
      for (const { attrs, inner } of blocks(r.inner, 'c')) {
        const type = attr(attrs, 't')
        const v = clip(xmlText([...blocks(inner, 'v')][0]?.inner ?? [...blocks(inner, 'is')][0]?.inner ?? ''), CELL)
        // 空着的格子文件里会直接跳过，要按位置放，不然整行都错开
        const at = column(attr(attrs, 'r'))
        while (cells.length < Math.min(at, 200)) cells.push('')
        cells.push(type === 's' ? (shared[Number(v)] ?? '') : type === 'b' ? (v === '1' ? '是' : '否') : type && type !== 'n' ? v : show(v, kinds[Number(attr(attrs, 's') ?? 0)]))
      }
      // 只设了格式、没有字的格子和行不要：Google 表格导出来常常带着上千行
      while (cells.length && !cells.at(-1)!.trim()) cells.pop()
      if (!cells.length) continue
      const row = clip(cells.join(' | '), SHEETS)
      rows.push(row)
      // 只留用得上的，不然一个反复用同一段长文字的小文件能把内存撑爆
      if ((size += row.length + 1) > SHEETS) break
    }
    return { name, text: rows.join('\n') }
  })
  const room = share(all.map((t) => t.text.length), SHEETS)
  const cut = all.some((t, i) => t.text.length > room[i]!)
  return (
    (cut && tabs.length > 1 ? `一共 ${tabs.length} 张工作表：${tabs.map((t) => t.name).join('、')}\n\n` : '') +
    all.map((t, i) => `工作表「${t.name}」\n${t.text.length > room[i]! ? t.text.slice(0, room[i]) + '\n……（这张表太长，后面省略）' : t.text}`).join('\n\n')
  )
}

function unzip(b: Buffer, want: RegExp): Map<string, string> {
  const out = new Map<string, string>()
  let end = b.length - 22
  while (end >= 0 && b.readUInt32LE(end) !== 0x06054b50) end--
  if (end < 0) throw new Error('不是有效的 zip')
  let p = b.readUInt32LE(end + 16)
  let total = 0
  for (let n = b.readUInt16LE(end + 10); n > 0; n--) {
    if (b.readUInt32LE(p) !== 0x02014b50) break
    const method = b.readUInt16LE(p + 10)
    const size = b.readUInt32LE(p + 20)
    const nameLen = b.readUInt16LE(p + 28)
    const name = b.toString('utf8', p + 46, p + 46 + nameLen)
    const at = b.readUInt32LE(p + 42)
    if (want.test(name)) {
      const start = at + 30 + b.readUInt16LE(at + 26) + b.readUInt16LE(at + 28)
      const raw = b.subarray(start, start + size)
      // 限制解压后的大小，防止故意做坏的压缩包撑爆内存
      const data = method === 0 ? raw : inflateRawSync(raw, { maxOutputLength: 20_000_000 })
      if ((total += data.length) > 40_000_000) break
      out.set(name, data.toString('utf8'))
    }
    p += 46 + nameLen + b.readUInt16LE(p + 30) + b.readUInt16LE(p + 32)
  }
  return out
}
