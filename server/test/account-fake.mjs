// 假的官方程序。第一个参数是哪一家；接口照真的那几个写（2026-12-31 用真程序对过）
import { createInterface } from 'node:readline'
const [, , kind, server, pass] = process.argv
const out = (o) => process.stdout.write(JSON.stringify(o) + '\n')
const lines = createInterface({ input: process.stdin })
let n = 0
/** 听到的话里要什么就给什么 */
const wants = (all, text = all.split('</之前的对话>').at(-1)) => ({
  tool: /查价格/.test(text) && !/7\.35/.test(text),
  limit: /额度/.test(text),
  slow: /讲个长的/.test(text),
  pick: /用工具 (\w+) (\{.*?\})(?!\})/.exec(text.replaceAll('\\"', '"')),
})
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
if (kind === 'chatgpt') {
  let turn = 0
  const delta = (id, text) => (out({ method: 'item/started', params: { item: { type: 'agentMessage', id, text: '' } } }), text.match(/.{1,2}/gs).forEach((delta) => out({ method: 'item/agentMessage/delta', params: { itemId: id, delta } })))
  const waits = new Map()
  const end = (status = 'completed', error = null) => out({ method: 'turn/completed', params: { turn: { id: 't', status, error } } })
  lines.on('line', (l) => {
    const m = JSON.parse(l)
    if (m.method === 'initialize') out({ id: m.id, result: {} })
    if (m.method === 'model/list') out({ id: m.id, result: { data: [{ id: 'gpt-a', displayName: 'GPT A' }, { id: 'gpt-old', displayName: 'x', hidden: true }] } })
    if (m.method === 'thread/start') out({ id: m.id, result: { thread: { id: 'th' } } })
    if (m.method === 'turn/start') {
      out({ id: m.id, result: {} })
      const text = m.params.input.map((i) => i.text).join('')
      const w = wants(text)
      if (w.limit) return end('failed', { message: 'x', codexErrorInfo: 'usageLimitExceeded' })
      if (w.slow) return void (async () => {
        for (let i = 0; i < 300; i++) delta('s' + i, '一二三'), await sleep(15)
        end()
      })()
      if (w.pick) {
        out({ method: 'item/tool/call', id: ++n, params: { callId: 'p' + n + '-' + process.pid, tool: w.pick[1], arguments: JSON.parse(w.pick[2]) } })
        return waits.set(n, 1)
      }
      if (!w.tool) return delta('m' + ++turn, '第' + turn + '句'), out({ method: 'thread/tokenUsage/updated', params: { tokenUsage: { last: { inputTokens: 50, outputTokens: 5, cachedInputTokens: 0 } } } }), end()
      delta('a', '我查。')
      const [tool, args] = globalThis.tool ?? ['no_such_tool', {}]
      for (const c of ['c1', 'c2']) {
        waits.set(++n, c)
        out({ method: 'item/tool/call', id: n, params: { callId: c + '-' + process.pid, tool, arguments: args } })
      }
    }
    if (m.result?.contentItems) {
      if (waits.get(m.id) === 1) return waits.delete(m.id), delta('p', '得到：' + m.result.contentItems[0].text), end()
      waits.delete(m.id)
      globalThis.got = [...(globalThis.got ?? []), m.result.contentItems[0].text]
      if (!waits.size) delta('b', '结果：' + globalThis.got.map((g) => g.slice(0, 12)).join('|') + (globalThis.got.some((g) => g.includes('这期间又来了')) ? '（听到新的了）' : '')), end()
    }
  })
}
const mcp = async (method, params) => {
  const r = await fetch(server + '/v1/ai/tools', { method: 'POST', headers: { authorization: 'Bearer ' + pass, 'content-type': 'application/json' }, body: JSON.stringify({ jsonrpc: '2.0', id: ++n, method, params }) })
  const t = await r.text()
  return JSON.parse(t.startsWith('{') ? t : t.split('data: ')[1]).result
}
if (kind === 'antigravity') {
  let turn = 0
  let listed = 0
  const say = (text) => out({ jsonrpc: '2.0', method: 'session/update', params: { update: { sessionUpdate: 'agent_message_chunk', content: { type: 'text', text } } } })
  lines.on('line', async (l) => {
    const m = JSON.parse(l)
    const ok = (result) => out({ jsonrpc: '2.0', id: m.id, result })
    if (m.method === 'initialize') ok({})
    if (m.method === 'session/new') {
      // 工具单晚一点才去拿，和真的一样
      setTimeout(async () => (listed = (await mcp('tools/list')).tools.length), 100)
      ok({ sessionId: 's', models: { availableModels: [{ modelId: 'old', name: 'Old' }, { modelId: 'gem', name: 'Gem' }], currentModelId: 'gem' } })
    }
    if (m.method === 'session/set_model') m.params.modelId === 'gone' ? out({ jsonrpc: '2.0', id: m.id, error: { code: -32602, message: 'unknown model' } }) : ok({})
    if (m.method === 'session/prompt') {
      const said = m.params.prompt.map((p) => p.text ?? '').join('').split('</要求>').at(-1)
      if (!listed) return say('还没有工具'), ok({ stopReason: 'end_turn' })
      if (wants(said).limit) return out({ jsonrpc: '2.0', id: m.id, error: { code: -32603, message: 'quota exhausted' } })
      if (wants(said).slow) for (let i = 0; i < 300; i++) say('一二三'), await sleep(15)
      const pick = wants(said).pick
      if (pick) say('得到：' + (await mcp('tools/call', { name: pick[1], arguments: JSON.parse(pick[2]) })).content[0].text)
      else if (/要求写在哪/.test(said.split('</之前的对话>').at(-1))) say(/<要求>/.test(m.params.prompt[0].text) ? '第一句里' : '没有')
      else if (wants(said).tool) {
        say('我查。')
        const got = await Promise.all([1, 2].map(() => mcp('tools/call', { name: 'no_such_tool', arguments: {} })))
        say('结果：' + got.map((g) => g.content[0].text.slice(0, 12)).join('|'))
      } else say('第' + ++turn + '句')
      ok({ stopReason: 'end_turn' })
    }
  })
}
