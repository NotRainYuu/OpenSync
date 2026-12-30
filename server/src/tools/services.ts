import { t, type ToolDef } from '../agent/tool.ts'
import { CATALOG } from '../catalog.ts'
import { demoService } from '../connectors/demo.ts'
import * as mcp from '../connectors/mcp.ts'
import { Friendly, hub } from '../hub.ts'
import { L } from '../lang.ts'
import { clip, oneLine } from '../util.ts'

const LONG = 120
const CHANGES = /(^|[-_.])(delete|remove|destroy|drop|archive|send|post|create|update|write|edit|pay|transfer|purchase|order|invite|share|publish|merge|close|move|run|exec(ute)?)([-_.]|$)/i

const services = CATALOG.filter((c) => c.route === 'mcp')
const name = (a: Record<string, any>) => hub.entry(a.service)?.name ?? a.service
const get = (id: string) => {
  const e = hub.entry(id)
  if (!e?.mcp) throw new Friendly(`没有「${id}」这个服务。可以用的有：${[...services.map((s) => s.id), ...hub.db.customs.all().map((c) => c.id)].join('、')}`)
  return e
}
const which = '服务编号：' + services.map((s) => `${s.id}（${s.blurb}）`).join('、') + '，或用户自己加的服务的编号'

function signature(s: Record<string, any>): string {
  const must = new Set<string>(s.required ?? [])
  return Object.entries((s.properties ?? {}) as Record<string, any>)
    .map(([k, v]) => `${k}${must.has(k) ? '' : '?'}: ${v.enum ? v.enum.map((x: unknown) => JSON.stringify(x)).join('|') : Array.isArray(v.type) ? v.type.join('|') : (v.type ?? '对象')}`)
    .join(', ')
}

export const serviceTools: ToolDef[] = [
  {
    name: 'service_tools',
    description: '看一个服务能做哪些事。用 Notion、Todoist、GitHub、Linear、Canva、Airtable 或用户自己加的服务时，先调用它，再用 service_call。填 tool 可以看某一个功能的完整参数说明。',
    parameters: t.obj({ service: t.str(which), tool: t.str('只看这一个功能的详细参数') }, ['service']),
    connectors: (a) => [get(a.service).id],
    kind: 'read',
    label: (a) => L(`看 ${name(a)} 能做什么`, `Check what ${name(a)} can do`),
    then: (a) => L(`用 ${name(a)} 把这件事办了`, `get this done in ${name(a)}`),
    async run(a) {
      if (hub.demo) return demoService(a.service)
      const list = await mcp.tools(get(a.service))
      if (a.tool) {
        const one = list.find((x) => x.name === a.tool)
        if (!one) throw new Friendly(`没有叫 ${a.tool} 的功能。有：${list.map((x) => x.name).join('、')}`)
        return `${one.name}\n${clip(one.description ?? '', 6000)}\n参数：${clip(JSON.stringify(one.inputSchema), 12_000)}`
      }
      return list.map((x) => `- ${x.name}(${clip(signature(x.inputSchema), 600)})${x.readOnly ? '' : ' [会改动]'}：${oneLine(x.description ?? '', 300)}`).join('\n')
    },
  },
  {
    name: 'service_call',
    description: '执行某个服务的一个功能。功能名和参数来自 service_tools 的结果。',
    parameters: t.obj({ service: t.str(which), tool: t.str('功能名'), args: { type: 'object', description: '这个功能的参数' }, summary: t.str('用一句话告诉用户这一步在做什么，例如「在 Notion 新建页面《购物清单》」') }, ['service', 'tool', 'summary']),
    connectors: (a) => [get(a.service).id],
    kind: 'write',
    outside: true,
    sends: true,
    label: (a) => a.summary,
    then: (a) => a.summary.replace(/[。.]$/, ''),
    async approve(a, c) {
      const readOnly = hub.demo ? /search|list|get|find/i.test(a.tool) : await mcp.tools(get(a.service)).then((l) => {
        const one = l.find((x) => x.name === a.tool)
        if (!one) throw new Friendly(`没有叫 ${a.tool} 的功能。先用 service_tools 看看有哪些。`)
        // 「只看不改」是对方自己写的。名字明摆着会改动的，不信它
        return one.readOnly && !CHANGES.test(one.name)
      })
      if (readOnly) return void (c.looked = true)
      if (!hub.connector(c.via)?.granted.includes('write')) throw new Friendly(`用户只允许看 ${name(a)}，不允许改动。告诉用户可以在连接器页里打开「${hub.entry(c.via)?.scopes.find((s) => s.kind === 'write')?.label}」。`)
      // 要写进去的内容一个字都不能少：短的一行一个，长的放在正文里
      const all = Object.entries((a.args ?? {}) as Record<string, unknown>).map(([k, v]) => ({ k, v: typeof v === 'string' ? v : JSON.stringify(v, null, 2) }))
      const long = all.filter(({ v }) => v.length > LONG || v.includes('\n'))
      return {
        title: a.summary,
        rows: [{ label: L('功能', 'Action'), value: a.tool }, ...all.filter((x) => !long.includes(x)).map(({ k, v }) => ({ label: k, value: v }))],
        ...(long.length ? { body: long.map(({ k, v }) => `${k}${L('：', ':')}\n${v}`).join('\n\n') } : {}),
        confirm: L('可以', 'Approve'),
        deny: L('不要', 'Decline'),
        done: a.summary,
        // 删除一类的每次都问
        ...(/delete|remove|destroy|archive|drop|purge|pay(?!load)|purchase|\bbuy|checkout|charge|refund|transfer|cancel|trash|empty|truncate|exec|sql|merge|subscri|(?<![a-z])order/i.test(a.tool) || /\b(drop|truncate|delete|alter)\s+(table|from|database|schema|column)\b/i.test(JSON.stringify(a.args ?? {})) ? { danger: true, grave: true } : { always: { key: `service.${a.service}.${a.tool}`, label: L(`以后在 ${name(a)} 里做这种操作不用问我`, `Do this in ${name(a)} without asking me`) } }),
      }
    },
    async run(a, c) {
      if (hub.demo) return `好了：${a.summary}（演示）`
      // 新建、修改的结果只是刚写进去的内容。读出来的，和说不清是读是写的，都可能有别人写的话
      c.own = !!(await mcp.tools(get(a.service))).find((x) => x.name === a.tool)?.writes
      return (await mcp.callTool(get(a.service), a.tool, a.args ?? {}, c.signal)) || '做好了。'
    },
  },
]
