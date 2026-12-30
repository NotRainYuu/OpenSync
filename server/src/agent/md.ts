import { L } from '../lang.ts'

/** 把 AI 写的 Markdown 拆成一块一块，拿去做 PDF 和 Word。只认常用的那些，认不出的当成普通文字 */
export interface Run {
  text: string
  b?: boolean
  i?: boolean
  code?: boolean
}
export type Block =
  | { t: 'h'; level: number; runs: Run[] }
  | { t: 'p'; runs: Run[] }
  | { t: 'quote'; runs: Run[] }
  | { t: 'li'; level: number; mark: string; runs: Run[] }
  | { t: 'table'; rows: Run[][][] }
  | { t: 'code'; text: string }
  | { t: 'hr' }

export function runs(s: string): Run[] {
  const out: Run[] = []
  const put = (text: string, more: Partial<Run> = {}) => text && out.push({ text, ...more })
  let at = 0
  for (const m of s.matchAll(/\*\*(.+?)\*\*|`([^`]+)`|(?<![\w*])\*([^*\s][^*]*?)\*(?![\w*])|!?\[([^\]]*)\]\(([^)\s]+)\)/g)) {
    put(s.slice(at, m.index))
    if (m[1] !== undefined) put(m[1], { b: true })
    else if (m[2] !== undefined) put(m[2], { code: true })
    else if (m[3] !== undefined) put(m[3], { i: true })
    else put(m[4] && m[4] !== m[5] ? L(`${m[4]}（${m[5]}）`, `${m[4]} (${m[5]})`) : m[5]!)
    at = m.index + m[0].length
  }
  put(s.slice(at))
  return out
}
const cells = (l: string) => l.trim().replace(/^\||\|$/g, '').split(/(?<!\\)\|/).map((c) => runs(c.trim().replace(/\\\|/g, '|')))

export function parse(md: string): Block[] {
  const out: Block[] = []
  const lines = md.replace(/\r/g, '').split('\n')
  let para: string[] = []
  const flush = () => {
    if (para.length) out.push({ t: 'p', runs: runs(para.join('\n')) })
    para = []
  }
  for (let i = 0; i < lines.length; i++) {
    const l = lines[i]!
    let m
    if ((m = /^\s*(```|~~~)/.exec(l))) {
      flush()
      const text: string[] = []
      while (++i < lines.length && !lines[i]!.trim().startsWith(m[1]!)) text.push(lines[i]!)
      out.push({ t: 'code', text: text.join('\n') })
    } else if ((m = /^\s{0,3}(#{1,6})\s+(.+?)\s*#*$/.exec(l))) flush(), out.push({ t: 'h', level: m[1]!.length, runs: runs(m[2]!) })
    else if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(l)) flush(), out.push({ t: 'hr' })
    else if (/\|/.test(l) && /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/.test(lines[i + 1] ?? '')) {
      flush()
      const rows = [cells(l)]
      for (i += 2; i < lines.length && /\|/.test(lines[i]!); i++) rows.push(cells(lines[i]!))
      i--
      const w = rows[0]!.length
      out.push({ t: 'table', rows: rows.map((r) => Array.from({ length: w }, (_, k) => r[k] ?? [])) })
    } else if ((m = /^(\s*)([-*+]|\d{1,3}[.)])\s+(\[[ xX]\]\s+)?(.*)$/.exec(l))) {
      flush()
      const box = m[3] ? (/x/i.test(m[3]) ? '☑' : '☐') : ''
      out.push({ t: 'li', level: Math.min(4, Math.floor(m[1]!.replace(/\t/g, '  ').length / 2)), mark: box || (/\d/.test(m[2]!) ? m[2]!.replace(')', '.') : '•'), runs: runs(m[4]!) })
    } else if ((m = /^\s*>\s?(.*)$/.exec(l))) {
      flush()
      const last = out.at(-1)
      if (last?.t === 'quote' && i && /^\s*>/.test(lines[i - 1]!)) last.runs.push({ text: '\n' }, ...runs(m[1]!))
      else out.push({ t: 'quote', runs: runs(m[1]!) })
    } else if (!l.trim()) flush()
    else para.push(l.trim())
  }
  flush()
  return out
}

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => `&#${c.charCodeAt(0)};`)
const inline = (r: Run[]) =>
  r.map((x) => {
    const t = esc(x.text).replace(/\n/g, '<br>')
    return x.b ? `<b>${t}</b>` : x.code ? `<code>${t}</code>` : x.i ? `<i>${t}</i>` : t
  }).join('')

/** 打印用的网页。没有脚本，也不连网 */
export function toHtml(title: string, blocks: Block[]): string {
  const first = blocks[0]
  const own = first?.t === 'h' && first.level === 1
  const body = blocks.map((b) => {
    if (b.t === 'h') return `<h${b.level}>${inline(b.runs)}</h${b.level}>`
    if (b.t === 'p') return `<p>${inline(b.runs)}</p>`
    if (b.t === 'quote') return `<blockquote>${inline(b.runs)}</blockquote>`
    if (b.t === 'li') return `<div class="li" style="margin-left:${b.level * 18}px"><span>${b.mark}</span><div>${inline(b.runs)}</div></div>`
    if (b.t === 'code') return `<pre>${esc(b.text)}</pre>`
    if (b.t === 'hr') return '<hr>'
    return `<table><thead><tr>${b.rows[0]!.map((c) => `<th>${inline(c)}</th>`).join('')}</tr></thead><tbody>${b.rows.slice(1).map((r) => `<tr>${r.map((c) => `<td>${inline(c)}</td>`).join('')}</tr>`).join('')}</tbody></table>`
  }).join('\n')
  return `<!doctype html><html lang="${L('zh', 'en')}"><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'"><title>${esc(title)}</title><style>
@page{size:A4;margin:20mm 18mm}
body{margin:0;color:#1a1a1a;font:11pt/1.65 "Noto Sans CJK SC","Noto Sans SC","Microsoft YaHei","PingFang SC","Noto Sans Thai","Leelawadee UI",sans-serif;-webkit-print-color-adjust:exact}
h1{font-size:21pt;line-height:1.3;margin:0 0 12pt}h2{font-size:15pt;margin:18pt 0 6pt}h3{font-size:12.5pt;margin:14pt 0 4pt}h4,h5,h6{font-size:11pt;margin:10pt 0 4pt}
h1,h2,h3,h4{break-after:avoid}p{margin:0 0 8pt;white-space:normal}
.li{display:flex;gap:7px;margin:3pt 0}.li>span{flex:none;min-width:14px;color:#8f3a2e;font-weight:600}
table{border-collapse:collapse;width:100%;margin:8pt 0 12pt;font-size:10pt}th,td{border-bottom:.6pt solid #ddd;padding:5pt 7pt;text-align:left;vertical-align:top}th{background:#f6f1ef;font-weight:600;border-bottom:1pt solid #c9b8b3}tr{break-inside:avoid}
blockquote{margin:8pt 0;padding:6pt 12pt;border-left:3pt solid #c98b7f;background:#faf6f5;color:#444}
pre{background:#f5f5f5;padding:8pt;border-radius:4pt;font:9pt/1.5 Consolas,"DejaVu Sans Mono",monospace;white-space:pre-wrap;word-break:break-all}code{font-family:Consolas,"DejaVu Sans Mono",monospace;font-size:.92em;background:#f3f3f3;padding:0 3px;border-radius:3px}hr{border:0;border-top:.6pt solid #ccc;margin:12pt 0}
</style>${own ? '' : `<h1>${esc(title)}</h1>`}${body}</html>`
}
