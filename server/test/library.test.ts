import assert from 'node:assert/strict'
import { before, beforeEach, test } from 'node:test'
import type { Page } from '../src/protocol.ts'
import { boot, env, fakeAI } from './helpers.ts'

const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k' })
let s: Awaited<ReturnType<typeof boot>>
let lib: typeof import('../src/agent/library.ts')
const pages = () => s.api<{ pages: Page[] }>('GET', '/v1/library').then((r) => r.pages)
const learn = (...list: object[]) => (ai.queue.push({ text: '整理好了：\n```json\n' + JSON.stringify(list) + '\n```' }), s.api('POST', '/v1/library/learn'))
const last = () => ai.got.at(-1).messages.at(-1).content as string
const talk = async (text: string, reply = '好。') => {
  ai.queue.push({ text: reply })
  await s.say(text)
  await s.idle()
}

before(async () => {
  s = await boot()
  lib = await import('../src/agent/library.ts')
})
beforeEach(async () => {
  assert.equal(ai.queue.length, 0, '上一个测试还有没用掉的回答')
  await s.api('POST', '/v1/reset')
  for (const p of await pages()) s.hub.db.pages.delete(p.id)
})

test('聊完自己整理成页；换个说法再问，自动带上；带过的不重复带，改过的再带', async () => {
  await talk('我在做一个 Roblox 游戏，叫粒子重组，脚本用 Luau 写')
  await learn({ title: '粒子重组游戏', kind: '项目', text: '用户在做的 Roblox 游戏，脚本用 Luau。', keys: ['粒子', '罗布乐思', 'Roblox', '游戏脚本'] })
  const [p] = await pages()
  assert.deepEqual([p!.title, p!.kind], ['粒子重组游戏', '项目'])
  assert.match(last(), /用户：我在做一个 Roblox 游戏/)
  assert.ok((await s.state()).activities.some((a) => a.title === '整理进资料库：粒子重组游戏'))
  // 清空对话以后，它本来什么都不记得了
  await s.api('POST', '/v1/reset')
  await talk('罗布乐思那个，下一步做什么好')
  assert.match(last(), /<资料库>\n【粒子重组游戏】[\s\S]*脚本用 Luau/)
  assert.equal((await s.state()).items[0]!.text, '罗布乐思那个，下一步做什么好', '对话里看不到带上的内容')
  await talk('粒子的颜色呢')
  assert.equal(ai.got.at(-1).messages.filter((m: any) => m.role === 'user' && m.content.includes('<资料库>')).length, 1)
  await s.api('PATCH', `/v1/library/${p!.id}`, { text: '现在改用 TypeScript 写了。' })
  await talk('粒子的声音呢')
  assert.match(last(), /改用 TypeScript/)
  await talk('今天天气不错')
  assert.doesNotMatch(last(), /<资料库>/)
})

test('同一件事更新原来那页；它写的不对的能删，你自己写的它删不掉', async () => {
  const mine = await s.api<Page>('POST', '/v1/library', { title: '家里的网络', text: '路由器在客厅', kind: '资料', keys: ['wifi'] })
  await talk('服务器买好了，东京的，2 核 2G，一个月 25 美元')
  await learn({ title: '云服务器', kind: '项目', text: '东京，2 核 2G，每月 25 美元', keys: ['AWS'] })
  const old = (await pages()).find((p) => p.title === '云服务器')!
  await talk('服务器换成 4G 的了，现在一个月 40 美元')
  await learn({ id: old.id, title: '云服务器', kind: '项目', text: '东京，2 核 4G，每月 40 美元（12 月从 2G 升上来）', keys: ['AWS', '主机'] }, { id: mine.id, delete: true })
  assert.match(last(), new RegExp(`\\[${old.id}\\] 云服务器`), '说到的那页要给它看全文')
  assert.equal(last().split(`[${old.id}]`).length, 2, '看过全文的不用再列一遍标题')
  const now = await pages()
  assert.equal(now.length, 2)
  assert.match(now.find((p) => p.id === old.id)!.text, /4G/)
  assert.ok(now.some((p) => p.id === mine.id))
})

test('密码和密钥不进资料库；你删掉的不会又写回来；一两句寒暄不整理', async () => {
  await talk('你好')
  assert.equal(await lib.learn(), 0)
  assert.equal(ai.got.length > 0 && ai.queue.length, 0)
  await talk('公司的后台地址是 admin.example.com，登录名 rain')
  await learn({ title: '公司后台', kind: '资料', text: '地址 admin.example.com\n密码是 hunter2222\n登录名 rain', keys: [] })
  const [p] = await pages()
  assert.equal(p!.text, '地址 admin.example.com\n登录名 rain')
  await s.api('DELETE', `/v1/library/${p!.id}`)
  await talk('后台我今天又上去看了')
  await learn({ title: '公司后台', kind: '资料', text: '地址 admin.example.com\n登录名 rain', keys: [] })
  assert.equal((await pages()).length, 0)
  assert.match(last(), /用户删掉的，不要再写/)
})

test('它自己也能存、找、删；删要你点头', async () => {
  ai.queue.push({ calls: [['library_save', { title: '搬家清单', text: '- 打包\n- 退押金', kind: '事情', keys: ['搬家', '押金'] }]] }, { text: '存好了。' })
  await s.say('把清单存起来')
  await s.idle()
  const [p] = await pages()
  assert.equal(p!.title, '搬家清单')
  ai.queue.push({ calls: [['library_find', { query: '押金' }], ['library_find', {}]] }, { calls: [['library_delete', { id: p!.id }]] })
  await s.say('找一下')
  const c = await s.card('approval', 'waiting')
  const tools = ai.got.at(-1).messages.filter((m: any) => m.role === 'tool').map((m: any) => m.content)
  assert.match(tools.at(-2), /【搬家清单】[\s\S]*退押金/)
  assert.match(tools.at(-1), /一共 1 页/)
  ai.queue.push({ text: '删了。' })
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.equal((await pages()).length, 0)
})

test('它回的 JSON 写得不规矩也认得出来', () => {
  assert.equal(lib.parse('好的 [{"title":"a","text":"b"}] 完成').length, 1)
  assert.equal(lib.parse('[{"title":"a","text":"b {x}"},{"title":"c","text":"d"},{"title":"e","te').length, 2)
  assert.equal(lib.parse('[]').length, 0)
  assert.equal(lib.parse('没有要写的').length, 0)
})
