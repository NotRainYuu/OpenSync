import { L } from '../lang.ts'

/**
 * 把模型写在最后的 <replies>["…","…"]</replies> 从正文里分出来，做成能点的建议回答。
 * 边收边分，正文里不会闪出半截标签。模型写得不规矩也尽量认。
 */
const OPEN = '<replies>'
const SILENT = '<silent/>'
const NEXT = '<next/>'
/** 正文里出现它，就是另起一条消息 */
export const BREAK = '\u0000'

export class Replies {
  list: string[] = []
  /** 它觉得这件事不用打扰你 */
  silent = false
  private held = ''
  private inside = false

  push(s: string): string {
    this.held += s
    if (this.inside) return ''
    this.held = this.held.replace(/<silent\s*\/?>(<\/silent>)?/gi, () => ((this.silent = true), '')).replace(/\s*<next\s*\/?>(<\/next>)?\s*/gi, BREAK)
    const i = this.held.toLowerCase().indexOf(OPEN)
    if (i >= 0) {
      this.inside = true
      const out = this.held.slice(0, i)
      this.held = this.held.slice(i + OPEN.length)
      return out
    }
    // 末尾可能是半截标签，先扣着
    const j = this.held.lastIndexOf('<')
    const tail = j >= 0 ? this.held.slice(j).toLowerCase() : ''
    if (tail && (OPEN.startsWith(tail) || SILENT.startsWith(tail) || '<silent />'.startsWith(tail) || NEXT.startsWith(tail) || '<next />'.startsWith(tail))) {
      const out = this.held.slice(0, j)
      this.held = this.held.slice(j)
      return out
    }
    const out = this.held
    this.held = ''
    return out
  }

  /** 结束。返回最后扣着的正文 */
  end(): string {
    const h = this.held
    this.held = ''
    if (!this.inside) return h
    this.list = parse(h.replace(/<\/?replies>[\s\S]*$/i, ''))
    return ''
  }
}

function parse(s: string): string[] {
  let out: unknown[]
  try {
    const v = JSON.parse(s.trim())
    out = Array.isArray(v) ? v : [v]
  } catch {
    const quoted = [...s.matchAll(/["“]([^"”\n]+)["”]/g)].map((m) => m[1]!)
    out = quoted.length ? quoted : s.split(/\n|[|｜]/).map((x) => x.replace(/^[\s\-*•\d.、)）[\],]+|[\s\],]+$/g, ''))
  }
  return [...new Set(out.filter((x): x is string => typeof x === 'string').map((x) => x.trim()))].filter((x) => x && x.length <= L(40, 60)).slice(0, 4)
}
