import { deflateRawSync, crc32 } from 'node:zlib'
import { L } from '../lang.ts'
import { DAY } from '../util.ts'
import type { Block, Run } from './md.ts'

/** 自己写 Word 和 Excel 文件：它们就是一包 XML */
export function zip(files: Record<string, string>): Buffer {
  const parts: Buffer[] = []
  const dir: Buffer[] = []
  let at = 0
  for (const [name, s] of Object.entries(files)) {
    const raw = Buffer.from(s)
    const z = deflateRawSync(raw)
    const n = Buffer.from(name)
    const sum = crc32(raw)
    const h = Buffer.alloc(30)
    h.writeUInt32LE(0x04034b50, 0)
    h.writeUInt16LE(20, 4)
    h.writeUInt16LE(8, 8)
    h.writeUInt16LE(0x21, 12)
    h.writeUInt32LE(sum, 14)
    h.writeUInt32LE(z.length, 18)
    h.writeUInt32LE(raw.length, 22)
    h.writeUInt16LE(n.length, 26)
    const d = Buffer.alloc(46)
    d.writeUInt32LE(0x02014b50, 0)
    d.writeUInt16LE(20, 4)
    d.writeUInt16LE(20, 6)
    d.writeUInt16LE(8, 10)
    d.writeUInt16LE(0x21, 14)
    d.writeUInt32LE(sum, 16)
    d.writeUInt32LE(z.length, 20)
    d.writeUInt32LE(raw.length, 24)
    d.writeUInt16LE(n.length, 28)
    d.writeUInt32LE(at, 42)
    parts.push(h, n, z)
    dir.push(d, n)
    at += 30 + n.length + z.length
  }
  const e = Buffer.alloc(22)
  e.writeUInt32LE(0x06054b50, 0)
  e.writeUInt16LE(dir.length / 2, 8)
  e.writeUInt16LE(dir.length / 2, 10)
  e.writeUInt32LE(dir.reduce((s, b) => s + b.length, 0), 12)
  e.writeUInt32LE(at, 16)
  return Buffer.concat([...parts, ...dir, e])
}
const HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>\n'
// XML 里不许有的控制字符要去掉，不然整个文件打不开
const esc = (s: string) => s.replace(/[\x00-\x08\x0b\x0c\x0e-\x1f\ufffe\uffff]/g, '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!)
const rels = (list: [id: string, type: string, target: string][]) => `${HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">${list.map(([id, t, to]) => `<Relationship Id="${id}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/${t}" Target="${to}"/>`).join('')}</Relationships>`
const types = (list: [part: string, type: string][]) => `${HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>${list.map(([p, t]) => `<Override PartName="${p}" ContentType="application/vnd.openxmlformats-officedocument.${t}+xml"/>`).join('')}</Types>`

// ---------- Word ----------
const run = (r: Run, more = '') =>
  `<w:r><w:rPr>${r.code ? '<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas"/>' : ''}${r.b ? '<w:b/>' : ''}${r.i ? '<w:i/>' : ''}${more}</w:rPr>${r.text.split('\n').map((l) => `<w:t xml:space="preserve">${esc(l)}</w:t>`).join('<w:br/>')}</w:r>`
const para = (runs: Run[], pr = '', more = '') => `<w:p>${pr ? `<w:pPr>${pr}</w:pPr>` : ''}${runs.map((r) => run(r, more)).join('')}</w:p>`
export function docx(title: string, blocks: Block[]): Buffer {
  const first = blocks[0]
  const all: Block[] = first?.t === 'h' && first.level === 1 ? blocks : [{ t: 'h', level: 1, runs: [{ text: title }] }, ...blocks]
  const body = all.map((b) => {
    if (b.t === 'h') return para(b.runs, `<w:pStyle w:val="Heading${Math.min(b.level, 4)}"/>`)
    if (b.t === 'p') return para(b.runs)
    if (b.t === 'quote') return para(b.runs, '<w:pBdr><w:left w:val="single" w:sz="18" w:space="8" w:color="C98B7F"/></w:pBdr><w:ind w:left="240"/>', '<w:color w:val="555555"/>')
    if (b.t === 'li') return para([{ text: b.mark + '\t' }, ...b.runs], `<w:tabs><w:tab w:val="left" w:pos="${360 * (b.level + 1)}"/></w:tabs><w:spacing w:after="60"/><w:ind w:left="${360 * (b.level + 1)}" w:hanging="360"/>`)
    if (b.t === 'code') return para([{ text: b.text, code: true }], '<w:shd w:val="clear" w:color="auto" w:fill="F5F5F5"/>', '<w:sz w:val="18"/>')
    if (b.t === 'hr') return '<w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="4" w:space="1" w:color="CCCCCC"/></w:pBdr></w:pPr></w:p>'
    const w = Math.floor(9360 / Math.max(1, b.rows[0]!.length))
    const side = ['top', 'left', 'bottom', 'right', 'insideH', 'insideV'].map((s) => `<w:${s} w:val="single" w:sz="4" w:space="0" w:color="D0D0D0"/>`).join('')
    return `<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/><w:tblBorders>${side}</w:tblBorders><w:tblCellMar><w:left w:w="100" w:type="dxa"/><w:right w:w="100" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid>${b.rows[0]!.map(() => `<w:gridCol w:w="${w}"/>`).join('')}</w:tblGrid>${b.rows
      .map((r, i) => `<w:tr>${i ? '' : '<w:trPr><w:tblHeader/></w:trPr>'}${r.map((c) => `<w:tc><w:tcPr><w:tcW w:w="${w}" w:type="dxa"/>${i ? '' : '<w:shd w:val="clear" w:color="auto" w:fill="F6F1EF"/>'}</w:tcPr>${para(i ? c : c.map((x) => ({ ...x, b: true })), '<w:spacing w:before="40" w:after="40"/>')}</w:tc>`).join('')}</w:tr>`)
      .join('')}</w:tbl><w:p/>`
  }).join('')
  const h = (n: number, size: number) => `<w:style w:type="paragraph" w:styleId="Heading${n}"><w:name w:val="heading ${n}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:keepNext/><w:spacing w:before="${n === 1 ? 0 : 280}" w:after="100"/><w:outlineLvl w:val="${n - 1}"/></w:pPr><w:rPr><w:b/><w:sz w:val="${size}"/></w:rPr></w:style>`
  const W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
  return zip({
    '[Content_Types].xml': types([['/word/document.xml', 'wordprocessingml.document.main'], ['/word/styles.xml', 'wordprocessingml.styles']]),
    '_rels/.rels': rels([['rId1', 'officeDocument', 'word/document.xml']]),
    'word/_rels/document.xml.rels': rels([['rId1', 'styles', 'styles.xml']]),
    'word/styles.xml': `${HEAD}<w:styles ${W}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Microsoft YaHei" w:cs="Leelawadee UI"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="140" w:line="300" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>${h(1, 40)}${h(2, 30)}${h(3, 25)}${h(4, 22)}</w:styles>`,
    'word/document.xml': `${HEAD}<w:document ${W}><w:body>${body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1250" w:right="1270" w:bottom="1250" w:left="1270" w:header="700" w:footer="700" w:gutter="0"/></w:sectPr></w:body></w:document>`,
  })
}

// ---------- Excel ----------
export interface Sheet {
  name: string
  /** 第一行是表头 */
  rows: unknown[][]
}
const col = (n: number): string => (n < 26 ? '' : col(Math.floor(n / 26) - 1)) + String.fromCharCode(65 + (n % 26))
/** 算式只放行常用的几个函数：别的能连网、能运行程序。写得不完整的也不当算式，不然整个文件会被说成坏的 */
const FUNCS = new Set('SUM AVERAGE MIN MAX COUNT COUNTA COUNTIF COUNTIFS SUMIF SUMIFS AVERAGEIF IF IFERROR AND OR NOT ROUND ROUNDUP ROUNDDOWN INT ABS MOD TODAY DATE YEAR MONTH DAY DAYS SUMPRODUCT VLOOKUP INDEX MATCH'.split(' '))
export function formula(s: string): boolean {
  if (!s.startsWith('=')) return false
  const all = [...s.slice(1).matchAll(/\s+|(?<ref>(?:(?:'[^'[\]]+'|[\p{L}_][\p{L}\d_]*)!)?\$?[A-Z]{1,3}\$?\d+(?::\$?[A-Z]{1,3}\$?\d+)?(?![\p{L}\d(])|(?:(?:'[^'[\]]+'|[\p{L}_][\p{L}\d_]*)!)?\$?[A-Z]{1,3}:\$?[A-Z]{1,3}(?![\p{L}\d(])|\d+(?:\.\d+)?|"[^"]*"|TRUE\b|FALSE\b)|(?<fn>[A-Z]+)(?=\()|(?<op><=|>=|<>|[-+*/^&=<>])|(?<p>[(),%])|(?<bad>[\s\S])/gu)].filter((m) => m[0].trim())
  let i = 0
  const g = (k: string) => all[i]?.groups?.[k]
  const expr = (): boolean => {
    for (;;) {
      while (g('op') === '-' || g('op') === '+') i++
      if (g('ref')) i++
      else if (g('fn')) {
        if (!FUNCS.has(g('fn')!)) return false
        i += 2
        if (g('p') !== ')') for (;;) {
          if (!expr()) return false
          if (g('p') !== ',') break
          i++
        }
        if (g('p') !== ')') return false
        i++
      } else if (g('p') === '(') {
        i++
        if (!expr() || g('p') !== ')') return false
        i++
      } else return false
      while (g('p') === '%') i++
      if (!g('op')) return true
      i++
    }
  }
  return expr() && i === all.length
}
const width = (s: string) => [...s].reduce((n, c) => n + (c.charCodeAt(0) > 0x2e7f ? 2 : 1), 0)
export function xlsx(sheets: Sheet[]): Buffer {
  const names = new Set<string>()
  const list = sheets.slice(0, 20).map((s, i) => {
    // 名字里有的字符 Excel 不许，也不能重名
    const plain = L(`表${i + 1}`, `Sheet${i + 1}`)
    let name = (s.name || plain).replace(/[\\/?*[\]:]/g, ' ').trim().slice(0, 28) || plain
    while (names.has(name.toLowerCase())) name += '_'
    names.add(name.toLowerCase())
    const rows = s.rows.slice(0, 20_000)
    const w = Math.min(200, Math.max(1, ...rows.map((r) => r.length)))
    const cols = Array.from({ length: w }, (_, c) => Math.min(48, Math.max(8, ...rows.slice(0, 200).map((r) => width(String(r[c] ?? '')) + 2))))
    const cell = (v: unknown, r: number, c: number) => {
      const at = `r="${col(c)}${r + 1}"`
      if (v === null || v === undefined || v === '') return ''
      const head = r === 0 ? ' s="1"' : ''
      if (typeof v === 'number' && Number.isFinite(v)) return `<c ${at}${head || (Number.isInteger(v) && Math.abs(v) < 1000 ? '' : ' s="3"')}><v>${v}</v></c>`
      if (typeof v === 'boolean') return `<c ${at}${head} t="b"><v>${v ? 1 : 0}</v></c>`
      const t = String(v).slice(0, 32_000)
      const d = /^(\d{4})-(\d\d)-(\d\d)$/.exec(t)
      if (d && r) return `<c ${at} s="2"><v>${Math.round(Date.UTC(+d[1]!, +d[2]! - 1, +d[3]!) / DAY) + 25569}</v></c>`
      if (r && t.length < 500 && formula(t)) return `<c ${at} s="3"><f>${esc(t.slice(1))}</f></c>`
      return `<c ${at}${head || (t.includes('\n') ? ' s="4"' : '')} t="inlineStr"><is><t xml:space="preserve">${esc(t)}</t></is></c>`
    }
    const data = rows.map((r, i) => `<row r="${i + 1}">${r.slice(0, w).map((v, c) => cell(v, i, c)).join('')}</row>`).join('')
    return {
      name,
      xml: `${HEAD}<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetViews><sheetView workbookViewId="0"${i ? '' : ' tabSelected="1"'}><pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews><cols>${cols.map((x, c) => `<col min="${c + 1}" max="${c + 1}" width="${x}" customWidth="1"/>`).join('')}</cols><sheetData>${data}</sheetData>${rows.length > 1 ? `<autoFilter ref="A1:${col(w - 1)}${rows.length}"/>` : ''}</worksheet>`,
    }
  })
  return zip({
    '[Content_Types].xml': types([['/xl/workbook.xml', 'spreadsheetml.sheet.main'], ['/xl/styles.xml', 'spreadsheetml.styles'], ...list.map((_, i): [string, string] => [`/xl/worksheets/sheet${i + 1}.xml`, 'spreadsheetml.worksheet'])]),
    '_rels/.rels': rels([['rId1', 'officeDocument', 'xl/workbook.xml']]),
    'xl/_rels/workbook.xml.rels': rels([...list.map((_, i): [string, string, string] => [`rId${i + 1}`, 'worksheet', `worksheets/sheet${i + 1}.xml`]), ['rId99', 'styles', 'styles.xml']]),
    'xl/workbook.xml': `${HEAD}<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>${list.map((s, i) => `<sheet name="${esc(s.name)}" sheetId="${i + 1}" r:id="rId${i + 1}"/>`).join('')}</sheets><calcPr fullCalcOnLoad="1"/></workbook>`,
    'xl/styles.xml': `${HEAD}<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><numFmts count="1"><numFmt numFmtId="164" formatCode="yyyy\\-mm\\-dd"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="3"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFF6F1EF"/></patternFill></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf/></cellStyleXfs><cellXfs count="5"><xf/><xf fontId="1" fillId="2" applyFont="1" applyFill="1"/><xf numFmtId="164" applyNumberFormat="1"/><xf numFmtId="4" applyNumberFormat="1"/><xf applyAlignment="1"><alignment wrapText="1" vertical="top"/></xf></cellXfs></styleSheet>`,
    ...Object.fromEntries(list.map((s, i) => [`xl/worksheets/sheet${i + 1}.xml`, s.xml])),
  })
}
