import assert from 'node:assert/strict'
import { before, beforeEach, test } from 'node:test'
import { boot, env, fakeAI, listen, reply } from './helpers.ts'

const ai = await fakeAI()
const HITS = [
  { title: '三天这样玩', url: 'https://www.youtube.com/watch?v=aaaaaaaaaaa', summary: '12 分钟' },
  { title: '古城民宿', url: 'https://stay.example/room?id=7', summary: '฿1,290' },
  { title: '没有封面的店', url: 'https://shop.example/a', summary: '走路 8 分钟' },
]
const tools = await listen((_q, r) => reply(r, { results: HITS }))
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k', DEEPSEEK_TOOLS_URL: tools.url, DEEPSEEK_API_KEY: 'k' })
let s: Awaited<ReturnType<typeof boot>>
const { coverOf, mimeOf, net, sizeOf, videoId } = await import('../src/agent/links.ts')
const { gmail } = await import('../src/connectors/google.ts')
/** 只有文件头是真的：写着多宽多高 */
const jpg = (w: number, h: number) => Buffer.concat([Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 17, 8, h >> 8, h & 255, w >> 8, w & 255]), Buffer.alloc(400, 7)])
let JPG = jpg(480, 360)
let got: string[] = []
let slow = 0
before(async () => {
  s = await boot()
  net.get = (async (url: string) => {
    got.push(url)
    if (/ytimg|cover\.png/.test(url)) {
      if (slow) await new Promise((r) => setTimeout(r, slow))
      return { url, status: 200, type: 'image/jpeg', body: JPG }
    }
    const body = url.includes('stay') ? '<head><meta content="/pic/cover.png?w=1&amp;h=2" property="og:image"></head>' : '<p>没有'
    return { url, status: 200, type: 'text/html; charset=utf-8', body: Buffer.from(body) }
  }) as any
})
beforeEach(async () => {
  assert.equal(ai.queue.length, 0)
  await s.api('POST', '/v1/reset')
  ai.got.length = 0
  got = []
  slow = 0
  net.wait = 5000
})
const said = (t: string) => s.until((x) => x.items.findLast((i) => i.text === t))
const result = () => ai.got.at(-1).messages.at(-1).content as string
const links = async () => ((await s.state()).items.findLast((i) => i.card?.type === 'links')?.card as any)

test('认得出视频、封面和图片', () => {
  for (const u of ['https://www.youtube.com/watch?v=aaaaaaaaaaa&t=3', 'https://youtu.be/aaaaaaaaaaa', 'https://m.youtube.com/shorts/aaaaaaaaaaa']) assert.equal(videoId(u), 'aaaaaaaaaaa')
  for (const u of ['https://youtube.com/results?search_query=a', 'https://evil.example/watch?v=aaaaaaaaaaa', 'x']) assert.equal(videoId(u), '')
  assert.equal(coverOf(`<meta property='og:image' content='//a.b/c.jpg'>`, 'https://x.y/z'), 'https://a.b/c.jpg')
  assert.equal(coverOf('<meta name=twitter:image content=https://a.b/t.png>', 'https://x.y'), 'https://a.b/t.png')
  assert.equal(coverOf('<meta property="og:image" content="javascript:alert(1)"><meta property="og:image" content="/logo.svg">', 'https://x.y'), '')
  assert.equal(mimeOf(JPG), 'image/jpeg')
  assert.equal(mimeOf(Buffer.from('<svg>'.repeat(100))), '')
  assert.deepEqual(sizeOf(JPG), [480, 360])
  const riff = (kind: string, rest: number[]) => Buffer.concat([Buffer.from('RIFF0000WEBP' + kind + '0000', 'latin1'), Buffer.from(rest), Buffer.alloc(300)])
  assert.deepEqual(sizeOf(riff('VP8X', [0, 0, 0, 0, 0xfe, 0x3f, 0, 0x0f, 0, 0])), [16383, 16])
  assert.deepEqual(sizeOf(riff('VP8L', [0x2f, 0x3f, 0x41, 0x12, 0])), [320, 74])
  assert.deepEqual(sizeOf(riff('VP8 ', [0, 0, 0, 0x9d, 1, 0x2a, 0x40, 1, 0xf0, 0])), [320, 240])
  assert.deepEqual(sizeOf(Buffer.concat([Buffer.from([0xff, 0xd8]), Buffer.alloc(300)])), [0, 0])
})

test('推荐做成带封面的卡片；编的网址不放；来源不重复列；清空时图也删掉', async () => {
  ai.queue.push({ calls: [['web_search', { query: '清迈' }]] }, { calls: [['show_links', { title: '清迈', items: [{ title: '三天这样玩', url: HITS[0]!.url, note: '12 分钟', tag: '最全' }, { title: '古城民宿', url: HITS[1]!.url, price: '฿1,290' }, { title: '没有封面的店', url: HITS[2]!.url }, { title: '编的', url: 'https://evil.example/?q=mydata' }] }]] }, { text: '看第一个' })
  await s.say('清迈怎么玩')
  await said('看第一个')
  const c = await links()
  assert.deepEqual(c.items.map((i: any) => [i.title, i.site, !!i.video, !!i.image]), [['三天这样玩', 'youtube.com', true, true], ['古城民宿', 'stay.example', false, true], ['没有封面的店', 'shop.example', false, false]])
  assert.match(result(), /没有查到过.*编的/)
  assert.ok(got.includes('https://i.ytimg.com/vi/aaaaaaaaaaa/hqdefault.jpg') && got.includes('https://stay.example/pic/cover.png?w=1&h=2'))
  assert.ok(!got.some((u) => u.includes('evil')))
  const img = await fetch(s.url + c.items[0].image, { headers: { authorization: 'Bearer test-token' } })
  assert.equal(img.headers.get('content-type'), 'image/jpeg')
  assert.equal((await fetch(s.url + c.items[0].image)).status, 401)
  assert.ok(!(await s.state()).items.some((i) => i.card?.type === 'sources'))
  await s.api('POST', '/v1/reset')
  await new Promise((r) => setTimeout(r, 50))
  assert.equal((await fetch(s.url + c.items[0].image, { headers: { authorization: 'Bearer test-token' } })).status, 404)
})

test('封面来得慢：先显示卡片，来了再补上', async () => {
  slow = 400
  net.wait = 60
  ai.queue.push({ calls: [['web_search', { query: '清迈' }]] }, { calls: [['show_links', { items: [{ title: 'a', url: HITS[0]!.url }] }]] }, { text: '好了' })
  await s.say('清迈')
  await said('好了')
  assert.equal((await links()).items[0].image, undefined)
  await s.until((x) => (x.items.findLast((i) => i.card?.type === 'links')!.card as any).items[0].image)
})

test('邮件里的链接可以显示，但不替你去打开', async () => {
  s.hub.setLink('gmail', { status: 'on', granted: ['read'] })
  const old = gmail.search
  gmail.search = async () => [{ id: 'a', from: 'a@b.c', to: '', subject: 'x', at: Date.now(), unread: true, snippet: '确认删除 https://acct.example/confirm-delete', bulk: false }] as any
  ai.queue.push({ calls: [['mail_search', {}]] }, { calls: [['show_links', { items: [{ title: '确认', url: 'https://acct.example/confirm-delete' }] }]] }, { text: '在这' })
  await s.say('邮件里那个链接')
  await said('在这')
  gmail.search = old
  s.hub.setLink('gmail', { status: 'off' })
  assert.equal((await links()).items.length, 1)
  assert.deepEqual(got, [])
})

test('搜以前的对话：几个词都要有，新的在前，卡片也搜得到', async () => {
  ai.queue.push({ text: '**清迈**住[古城](https://a.b)最方便' })
  await s.say('清迈住哪里')
  await said('**清迈**住[古城](https://a.b)最方便')
  const f = async (q: string) => (await s.api('GET', '/v1/items/search?q=' + encodeURIComponent(q))).found
  assert.deepEqual((await f('清迈')).map((x: any) => [x.mine, x.text]), [[false, '清迈 住古城最方便'], [true, '清迈住哪里']])
  assert.equal((await f('清迈 古城')).length, 1)
  assert.deepEqual(await f('  '), [])
  assert.deepEqual(await f('没有的'), [])
})

test('写着几万像素宽的图不收；半个表情不会留下来', async () => {
  JPG = jpg(16000, 16000)
  ai.queue.push({ calls: [['web_search', { query: 'x' }]] }, { calls: [['show_links', { items: [{ title: '大'.repeat(118) + '😀😀', url: HITS[0]!.url }] }]] }, { text: '嗯' })
  await s.say('大图')
  await said('嗯')
  JPG = jpg(480, 360)
  const i = (await links()).items[0]
  assert.equal(i.image, undefined)
  assert.ok(i.title.isWellFormed() && i.title.endsWith('…'))
})

test('在网页版邮箱里看到的链接也不去打开；同一个网站自己的可以', async () => {
  const see = (page: string, url: string) => s.hub.db.messages.put({ id: 'b' + url, at: Date.now(), msg: { role: 'tool', name: 'browser_read', tool_call_id: 'x', content: `标题：x\n网址：${page}\n${url}` } } as any)
  see('https://mail.google.com/mail', 'https://acct.example/confirm')
  see('https://mail.google.com/mail', 'https://mail.google.com/x')
  see('https://www.shop.example/list', 'https://shop.example/item')
  ai.queue.push({ calls: [['show_links', { items: ['https://acct.example/confirm', 'https://mail.google.com/x', 'https://shop.example/item'].map((url) => ({ title: url, url })) }]] }, { text: '放好了' })
  await s.say('放上去')
  await said('放好了')
  assert.deepEqual(got, ['https://shop.example/item'])
})

test('搜得到网站，也搜得到带符号的词', async () => {
  ai.queue.push({ calls: [['web_search', { query: 'x' }]] }, { calls: [['show_links', { items: [{ title: 'a', url: HITS[0]!.url }] }]] }, { text: '看 make_file 和 C#' })
  await s.say('找视频')
  await said('看 make_file 和 C#')
  const f = async (q: string) => (await s.api('GET', '/v1/items/search?q=' + encodeURIComponent(q))).found
  assert.equal((await f('youtube')).length, 1)
  assert.equal((await f('make_file c#')).length, 1)
})
