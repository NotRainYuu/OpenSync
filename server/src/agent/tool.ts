import type { Call } from '../hub.ts'
import type { Card, Row } from '../protocol.ts'

/** 要你点头的操作，显示成审批卡片 */
export interface Approval {
  title: string
  rows: Row[]
  body?: string
  editable?: boolean
  confirm: string
  deny?: string
  done: string
  /** 给出它才提供「以后都允许」 */
  always?: { key: string; label: string }
  danger?: boolean
  /** 花钱的、收不回来的、会开门的：选了 Full 也还是问 */
  grave?: boolean
  /** 围栏本来会拦下的。点了同意，这一次就不拦 */
  force?: boolean
  /** 点了同意，以后都算数，不用再勾什么：例如能打开哪个网站 */
  grant?: { key: string; label: string }
  /** 点了以后还能撤销多久，毫秒 */
  undo?: number
}

/** 这次调用已经弹出卡片，等你点 */
export interface Hold {
  hold: string
}

/** 做到一半才碰到要你点头的：先弹卡片。你点了以后再调用一次 run，keep 在 call.keep 里 */
export interface Ask {
  ask: Approval
  keep: Record<string, unknown>
}

export interface Ctx {
  signal: AbortSignal
  call: Call
  /** 用哪个连接器做 */
  via: string
  /** 后台检查时为真：不弹卡片，不改东西 */
  side: boolean
  /** 审批卡片里改过的正文 */
  body?: string
  /** 工具自己写：做完以后卡片上显示的话，和一开始想的不一样时用 */
  done?: string
  /** 工具自己写：你点头的那一步没做成，为什么 */
  failed?: string
  /** 弹一张卡片并等你点 */
  hold(card: Card): Hold
  /** 只显示，不等 */
  show(card: Card): string
  /** 这个网址是你发的，或搜索、网页、邮件里本来就有的吗。它自己拼出来的不算 */
  seen(url: string): boolean
  /** 围栏本来会拦下，你看过原因、点了「还是做」 */
  force: boolean
  /** approve 看清楚了，这一次只是看：选了「每次都问」也不用问 */
  looked?: boolean
  /** 现在的对话里有外部内容（邮件、网页、文件……），可能藏着骗它的话 */
  outside: boolean
  /** 工具自己标：这次的结果只是刚写进去的内容，不算外部内容 */
  own?: boolean
}

export type Args = Record<string, any>

export interface ToolDef {
  name: string
  description: string
  parameters: { type: 'object'; properties: Record<string, unknown>; required?: string[] }
  /** 用到哪些连接器，有一个连着就行。第一个是默认的 */
  connectors?: string[] | ((a: Args) => string[])
  need?: 'read' | 'write'
  /** read 只看不改；write 会改动；ui 只在对话里显示东西 */
  kind: 'read' | 'write' | 'ui'
  /** 进度里显示的字。不写就不显示进度 */
  label?: (a: Args) => string
  /** 连接卡片上「连好以后」要做的事 */
  then?: (a: Args) => string
  /** 返回空就不用问。ui 类的也可以有 */
  /** 会改动东西、但是不用问你的，写明为什么。两样都没写的，围栏会每次都问 */
  free?: string
  /** 只是看，或者只请你来做：选了「每次都问」也不用问 */
  looks?: boolean | ((a: Args) => boolean)
  approve?: (a: Args, c: Ctx) => Promise<Approval | undefined> | Approval | undefined
  run(a: Args, c: Ctx): Promise<string | Hold | Ask> | string | Hold | Ask
  /** 你点了同意，现在能做吗。不能就抛出原因，卡片还留着 */
  can?: () => void
  /** 你点过头、正在做的时候按了停：真的停下。没写的（例如发邮件）做完为止 */
  stops?: boolean
  /** 结果来自外部，别人可能在里面写了骗 AI 的话 */
  outside?: boolean
  /** 会动到你眼前的屏幕：动手前要先说一声去做什么。空的就是只看一眼 */
  moves?: (a: Args) => string
  /** 会把内容写到别的服务上。对话里有外部内容时，就算说过「以后都允许」也要再问 */
  sends?: boolean
}

const str = (description: string, more: object = {}) => ({ type: 'string', description, ...more })
const num = (description: string) => ({ type: 'number', description })
const bool = (description: string) => ({ type: 'boolean', description })
const list = (items: object, description: string) => ({ type: 'array', items, description })
const obj = (properties: Record<string, object>, required: string[] = []) => ({ type: 'object' as const, properties, required })
export const t = { str, num, bool, list, obj }

/** 按说明检查并整理参数。模型常把数字写成字符串，能改的直接改；改不了的说清楚哪里不对，让它重来 */
export function checkArgs(schema: any, raw: unknown, path = ''): { value?: any; error?: string } {
  const at = path || '参数'
  let v = raw
  const parsed = () => {
    try {
      return JSON.parse(v as string)
    } catch {
      return undefined
    }
  }
  switch (schema.type) {
    case 'object': {
      if (typeof v === 'string') v = parsed()
      if (!v || typeof v !== 'object' || Array.isArray(v)) return { error: `${at} 要是一个对象` }
      const out: Record<string, unknown> = {}
      const src = v as Record<string, unknown>
      if (!schema.properties) return { value: src }
      for (const k of schema.required ?? []) if (src[k] === undefined || src[k] === null || src[k] === '') return { error: `少了 ${path ? path + '.' : ''}${k}` }
      for (const [k, s] of Object.entries(schema.properties)) {
        if (src[k] === undefined || src[k] === null) continue
        const r = checkArgs(s, src[k], path ? `${path}.${k}` : k)
        if (r.error) return r
        out[k] = r.value
      }
      return { value: out }
    }
    case 'array': {
      if (typeof v === 'string') v = parsed() ?? [v]
      if (!Array.isArray(v)) v = [v]
      const out = []
      for (const [i, x] of (v as unknown[]).entries()) {
        const r = checkArgs(schema.items, x, `${at}[${i}]`)
        if (r.error) return r
        out.push(r.value)
      }
      return { value: out }
    }
    case 'number': {
      const n = typeof v === 'string' ? parseFloat(v.replace(/[^\d.eE+-]/g, '')) : v
      return typeof n === 'number' && Number.isFinite(n) ? { value: n } : { error: `${at} 要是数字` }
    }
    case 'boolean':
      if (v === 'true' || v === 1) v = true
      if (v === 'false' || v === 0) v = false
      return typeof v === 'boolean' ? { value: v } : { error: `${at} 要是 true 或 false` }
    default: {
      if (typeof v === 'object') v = JSON.stringify(v)
      const s = String(v)
      if (schema.enum && !schema.enum.includes(s)) return { error: `${at} 只能是 ${schema.enum.join('、')} 之一` }
      return { value: s }
    }
  }
}
