/**
 * 给 tests/pc.rs 和 tests/pc_real.rs 用：真的服务器，假的 AI。它看着工具返回的字一步一步做。
 * 这里发出去的事情都是真的会做的，所以只放做了也没关系的；要被拦下来的，在服务器和围栏自己的测试里试。
 *   node ../windows/tests/pc-play.mts 8793 window 小窗口戊
 *   node ../windows/tests/pc-play.mts 8793 files D:\临时文件夹      在 server 目录里跑，令牌是 uitest
 */
import { boot, env, fakeAI } from '../../server/test/helpers.ts'

const [port, kind, about] = process.argv.slice(2) as [string, string, string]
const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k', AGENT_TOKEN: 'uitest' })
type Call = [string, object]
const win = (s: string, name: string) => s.split('\n').find((l) => l.startsWith('- ') && l.includes(`· ${name}`))?.split(' ')[1] ?? '没有这个窗口'
const ref = (s: string, role: string, name: string) => new RegExp(`\\[(\\S+) ${role}[^\\]]*\\] ${name}`).exec(s)?.[1] ?? '没有这个'
const act = (goal: string, ...steps: object[]): Call => ['pc_act', { goal, steps }]
const at = (name: string) => `${about}\\${name}`
let main = ''
let seen = ''
const plans: Record<string, ((s: string) => Call | string)[]> = {
  window: [
    () => ['pc_look', {}],
    (s) => ((main = win(s, about)), ['pc_look', { window: main }]),
    (s) => ((seen = s), act('写名字', { do: 'type', ref: ref(s, '输入框', '姓名'), text: '王小明' }, { do: 'click', ref: ref(s, '按钮', '保存') })),
    () => act('清空', { do: 'click', ref: ref(seen, '按钮', '清空') }),
    () => ['pc_look', {}],
    (s) => ['pc_look', { window: win(s, '清空') }],
    (s) => act('清空', { do: 'click', ref: ref(s, '按钮', '确定') }),
    () => ['pc_look', { window: main }],
    (s) => (/清空了/.test(s) ? '清空了。' : `没有清空：${s}`),
  ],
  files: [
    () => ['pc_files', { do: 'list', path: about }],
    (s) => (s.includes('旧的.txt') ? ['pc_change', { summary: '写一份新的', changes: [{ do: 'write', path: at('新的.txt'), text: '第一行\n第二行，你好' }, { do: 'copy', path: at('旧的.txt'), to: at('分类\\旧的.txt') }] }] : `没有列出来：${s}`),
    () => ['pc_files', { do: 'read', path: at('新的.txt') }],
    (s) => (s.includes('第二行，你好') ? ['pc_run', { command: '(Get-ChildItem -Recurse -File | Measure-Object).Count', why: '数一数有几个文件', cwd: about }] : `读得不对：${s}`),
    (s) => (s.trim().endsWith('3') ? ['pc_open', { path: at('没有这个.pdf') }] : `数得不对：${s}`),
    (s) => (s.includes('没有这个文件') ? '都好了。' : `应该说没有：${s}`),
  ],
}
let n = 0
ai.queue.shift = () => (body: any) => {
  const next = plans[kind]![n++]?.(String(body.messages.at(-1).content)) ?? '好。'
  return typeof next === 'string' ? { text: next } : { calls: [next] }
}
const s = await boot()
s.server.close()
s.server.listen(Number(port), '127.0.0.1')
s.server.ref()
