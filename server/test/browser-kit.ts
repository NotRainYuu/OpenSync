import assert from 'node:assert/strict'
import { after, before, beforeEach } from 'node:test'
import { boot, env, fakeAI } from './helpers.ts'
import { fakeSite, html, type Extra } from './site.ts'

/** 真的服务器、真的 Chrome、假的 AI、假的网站。分成两个测试文件一起跑，快一些 */
export const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k' })
const { findChrome } = await import('../src/browser/chrome.ts')
const { allowed } = await import('../src/browser/guard.ts')
export const { browser } = await import('../src/browser/index.ts')
export const skip = findChrome() ? false : '这台电脑没有 Chrome'
export let s: Awaited<ReturnType<typeof boot>>
export const seen: string[] = []
/** 这个测试自己要的网页 */
export const pages: Extra = {}
export const page = (path: string, body: string, title = '小店') => (pages[path] = html(title, body))
const site = await fakeSite(seen, pages)
const port = new URL(site.url).port
allowed.add(`127.0.0.1:${port}`).add(`localhost:${port}`)
export const at = (p: string) => site.url + p

before(async () => {
  s = await boot()
  // 第一次打开 Chrome 要好几秒，不算在测试里
  if (!skip) await browser.start()
})
after(() => browser.close())
beforeEach(async () => {
  const left = ai.queue.splice(0).length
  await browser.give(false)
  await s.api('POST', '/v1/reset')
  assert.equal(left, 0, '上一个测试还有没用掉的回答')
  ai.got.length = seen.length = 0
})
/** 最后一次问 AI 时，工具的结果 */
export const result = () => ai.got.at(-1).messages.at(-1).content as string
/** 编号：页面内容里写着这几个字的那一个 */
export const ref = (name: string, from = result()) => new RegExp(`\\[([a-z]*\\d+) [^\\]]*${name}`).exec(from)?.[1] ?? assert.fail(`没有「${name}」：\n${from}`)
export const open = (p: string, goal = '看看小店') => ({ calls: [['browser_open', { url: at(p), goal }]] as [string, object][] })
export const act = (f: () => object[]) => () => ({ calls: [['browser_act', { steps: f() }]] as [string, object][] })
export const OK = { text: '好了。' }
export const input = (events: object[]) => s.api('POST', '/v1/browser/input', { events })
/** 网页里某个东西现在的位置 */
export const spot = async (sel: string) => {
  const b = browser as any
  const r = await b.chrome.send('Runtime.evaluate', { expression: `(()=>{const r=document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();return {x:r.x+r.width/2,y:r.y+r.height/2}})()`, returnByValue: true }, b.tab.session)
  return r.result.value as { x: number; y: number }
}
