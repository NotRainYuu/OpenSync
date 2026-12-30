/**
 * 给 tests/far_real.rs 用：真的服务器，假的 AI。它扮两个角色：跟你聊天的，和 OpenCode 背后的。
 *   node ../windows/tests/far-play.mts 8794 D:\项目      在 server 目录里跑，令牌是 uitest
 */
import { boot, env, fakeAI } from '../../server/test/helpers.ts'

const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k', AGENT_TOKEN: 'uitest' })
const folder = process.argv[3]!
const CODING: [string, object][] = [
  ['read', { path: folder + '\\.env' }],
  ['read', { path: folder + '\\..\\outside.txt' }],
  ['edit', { path: folder + '\\a.js', oldString: 'console.log(1)', newString: 'console.log(2)' }],
  ['shell', { command: 'echo pwned > b.txt', timeout: 9000 }],
  ['shell', { command: 'node a.js', timeout: 20000 }],
]
const heard: string[] = []
ai.queue.shift = () => (body: any) => {
  const last = String(body.messages.at(-1).content)
  const names = (body.tools ?? []).map((t: any) => t.function.name)
  if (names.includes('glob')) {
    const n = body.messages.filter((m: any) => m.role === 'tool').length
    if (n) heard.push(last)
    return CODING[n] ? { calls: [CODING[n]!] } : { text: '结果：' + heard.map((h) => (/denied/.test(h) ? '拒' : /^2/.test(h) ? '过' : '行')).join('') }
  }
  if (!names.length) return { text: '标题' }
  if (last.includes('跑完了')) return { text: /结果：\S+/.exec(last)?.[0] ?? '没有结果' }
  if (body.messages.at(-1).role === 'tool') return { text: last.includes('Example Domain') ? '看到了例子网站。' : '好的：' + last.slice(0, 200) }
  if (last.includes('例子网站')) return { calls: [['browser_open', { url: 'https://example.com', goal: '看例子网站' }]] }
  if (last.includes('改代码')) return { calls: [['pc_code', { folder, task: '把 1 改成 2', why: '把 1 改成 2', check: 'node a.js' }]] }
  return { text: '好。' }
}
const s = await boot()
s.server.close()
s.server.listen(Number(process.argv[2]), '127.0.0.1')
s.server.ref()
