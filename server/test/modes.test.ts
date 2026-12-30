import assert from 'node:assert/strict'
import { before, beforeEach, test } from 'node:test'
import { boot, env, fakeAI } from './helpers.ts'

/** 四档权限：Ask、Auto、Full、No rejection。真的服务器、假的 AI、假的电脑 */
const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k' })
let s: Awaited<ReturnType<typeof boot>>
type Op = (args: any) => unknown
const did: [string, any][] = []
/** 哪台电脑做了什么 */
const by: string[] = []
let ops: Record<string, Op>
let hangUp = new AbortController()

const WIN = { id: 'w1', title: '无标题 - 记事本', app: '记事本', exe: 'notepad.exe', active: true }
let nodes: Record<string, any>
let win: any
let around = ''
const bad = (code: string, message = '不行') => Object.assign(new Error(message), { code })

/** 假的 Windows 程序：连上来等活干 */
async function computer(name = '书房的电脑', add = false) {
  if (!add) hangUp.abort()
  if (!add) hangUp = new AbortController()
  const r = await fetch(`${s.url}/v1/pc/jobs?name=${encodeURIComponent(name)}&allow=1`, { headers: { authorization: 'Bearer test-token' }, signal: hangUp.signal })
  assert.equal(r.status, 200)
  void (async () => {
    let left = ''
    for await (const c of r.body!.pipeThrough(new TextDecoderStream())) {
      const lines = (left + c).split('\n')
      left = lines.pop()!
      for (const l of lines.filter(Boolean)) {
        const j = JSON.parse(l)
        if (j.cancel) {
          did.push(['cancel', j.id])
          continue
        }
        did.push([j.op, j.args])
        by.push(`${name} ${j.op}`)
        const out = await Promise.resolve().then(() => ops[j.op]!(j.args)).then((value) => value !== undefined && { id: j.id, ok: true, value }, (e) => ({ id: j.id, ok: false, code: e.code ?? 'bad', message: e.message }))
        if (out) await s.api('POST', '/v1/pc/result', out)
      }
    }
  })().catch(() => {})
}
const steps = () => did.filter(([op]) => op === 'step').map(([, a]) => `${a.do} ${a.ref ?? ''} ${a.text ?? ''}`.trim())
const told = () => ai.got.at(-1).messages.at(-1).content as string
const act = (...steps: object[]) => ({ calls: [['pc_act', { goal: '办事', steps }]] as [string, object][] })
const OK = { text: '好了。' }
const connect = () => s.api('POST', '/v1/connectors/pc/connect', { granted: ['read', 'write', 'run'] })

before(async () => {
  s = await boot()
})
beforeEach(async () => {
  assert.equal(ai.queue.length, 0, '上一个测试还有没用掉的回答')
  await s.api('POST', '/v1/reset')
  win = { ...WIN }
  around = ''
  nodes = { e1: { ref: 'e1', role: '输入框', name: '文字编辑器', value: '', depth: 1 }, e2: { ref: 'e2', role: '按钮', name: '保存', depth: 1 }, e3: { ref: 'e3', role: '按钮', name: '不保存', depth: 1 }, e4: { ref: 'e4', role: '密码框', name: '密码', secret: true, depth: 1 }, e5: { ref: 'e5', role: '按钮', name: '确定', depth: 1 } }
  ops = {
    allow: () => ({ allowed: true }),
    windows: () => ({ windows: [win, { id: 'w2', title: '1Password', app: '1Password', exe: '1password.exe', blocked: '密码管理器' }], idle: 0, locked: false }),
    begin: () => ({}),
    end: () => ({}),
    look: () => ({ window: win, kind: 'uia', nodes: Object.values(nodes) }),
    aim: (a) => {
      const node = nodes[a.ref ?? 'e1']
      if (!node) throw bad('gone', '这个编号已经不在了。')
      return { node, window: win, around, real: /按钮/.test(node.role), place: win.title }
    },
    step: (a) => {
      if (a.do === 'type') nodes[a.ref].value = a.text
      return {}
    },
    shot: () => ({ jpeg: Buffer.from('ffd8ffe000104a46494600', 'hex').toString('base64'), w: 900, h: 600 }),
  }
  await computer()
  if (!s.hub.isOn('pc')) await connect()
  await s.api('PATCH', '/v1/prefs', { mode: 'auto' })
  ai.got.length = did.length = by.length = 0
})
const mode = (m: string) => s.api('PATCH', '/v1/prefs', { mode: m })
const run = (command: string) => ({ calls: [['pc_run', { command, why: '试一下' }]] as [string, object][] })
const wait = (not: string[] = []) => s.until((x) => x.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting' && !not.includes(i.id)))
const cards = async () => (await s.state()).items.filter((i) => i.card?.type === 'approval')
const commands = () => did.filter(([op]) => op === 'run').map(([, a]) => a.command)
/** 说一句，让它做这些，做完 */
async function go(...calls: { calls: [string, object][] }[]) {
  did.length = 0
  ai.queue.push(...calls, OK)
  await s.say('办一下')
  await s.idle()
}
async function pcOn(m: string) {
  await computer()
  await connect()
  await mode(m)
  Object.assign(ops, { run: () => ({ code: 0, out: 'ok' }), quiet: () => ({ ok: true }), file: () => ({}), stat: () => ({ exists: false }) })
}

test('平常是 Auto；只认这四档；改了会记下来，重启也在', async () => {
  assert.equal((await s.api('GET', '/v1/prefs')).mode, 'auto')
  assert.equal((await mode('sudo')).mode, 'auto')
  assert.equal((await mode('full')).mode, 'full')
  assert.ok((await s.state()).activities.some((a) => a.title === '权限改成了 Full'))
  // 选了哪一档，AI 知道
  for (const [m, x] of [['ask', /用户选了「Ask」/], ['auto', /打开网页不用问/], ['full', /你一调用就真的做了/], ['open', /用户选了「No rejection」/]] as const) {
    await mode(m)
    await go()
    assert.match(ai.got.at(-1).messages[0].content, x)
  }
})

test('Ask：只看不改的命令也问；一批点击先列出来；看窗口、看文件不问', async () => {
  await pcOn('ask')
  ai.queue.push(run('Get-Date'))
  await s.say('几点')
  const c = await wait()
  assert.equal((c.card as any).body, 'Get-Date')
  assert.equal((c.card as any).always, undefined, '不提供「以后都允许」')
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.deepEqual(commands(), ['Get-Date'])
  // 看不用问
  await go({ calls: [['pc_look', {}]] })
  assert.match(told(), /文字编辑器/)
  // 动手前列出全部步骤
  ai.queue.push(act({ do: 'type', ref: 'e1', text: '你好' }, { do: 'click', ref: 'e2' }))
  await s.say('写一下')
  const d = await wait([c.id])
  assert.match((d.card as any).body, /1\. 填写：输入框 文字编辑器\n   写：你好\n2\. 点一下：按钮 保存/)
  assert.deepEqual(steps(), [])
  ai.queue.push(OK)
  await s.act(d.id, { type: 'approve' })
  await s.idle()
  assert.deepEqual(steps(), ['type e1 你好', 'click e2'])
})

test('Ask：每个新网站问一次，同意了就包括子域名，能在设置里收回', async () => {
  await mode('ask')
  const read = (url: string) => ({ calls: [['web_read', { url }]] as [string, object][] })
  ai.queue.push(read('https://a.example.invalid/x'))
  await s.say('看看')
  const c = await wait()
  assert.equal(c.card!.type === 'approval' && c.card.title, '打开 example.invalid？')
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  for (const u of ['https://example.invalid/', 'https://b.c.example.invalid/y?q=1']) {
    await go(read(u))
    assert.match(told(), /打不开这个网页/)
  }
  const { grants } = await s.state()
  assert.deepEqual(grants.map((g) => g.label), ['打开 example.invalid 的所有网页'])
  // 名字像的不算；github.io 这种只算那一个
  for (const [u, t] of [['https://badexample.invalid/', 'badexample.invalid'], ['https://mei.github.io/', 'mei.github.io']] as const) {
    ai.queue.push(read(u))
    await s.say('再看')
    const d = await wait([c.id])
    assert.equal((d.card as any).title, `打开 ${t}？`)
    ai.queue.push(OK)
    await s.act(d.id, { type: 'deny' })
    await s.idle()
  }
  await s.api('DELETE', '/v1/grants/' + encodeURIComponent('site:example.invalid'))
  ai.queue.push(read('https://example.invalid/'))
  await s.say('又看')
  const e = await wait()
  ai.queue.push(OK)
  await s.act(e.id, { type: 'deny' })
  await s.idle()
})

test('Full：命令、写文件、点击直接做，不弹卡片，记在活动里；花钱、彻底删掉的还问；围栏照样拦', async () => {
  await pcOn('full')
  nodes.e6 = { ref: 'e6', role: '按钮', name: '发布', depth: 1 }
  nodes.e7 = { ref: 'e7', role: '按钮', name: '立即付款', depth: 1 }
  await go(run('npm install'), { calls: [['pc_change', { summary: '写笔记', changes: [{ do: 'write', path: '桌面/a.txt', text: 'x' }] }]] }, act({ do: 'click', ref: 'e6' }))
  assert.deepEqual(commands(), ['npm install'])
  assert.ok(did.some(([op]) => op === 'file'))
  assert.deepEqual(steps(), ['click e6'])
  assert.equal((await cards()).length, 0)
  assert.ok((await s.state()).activities.some((a) => a.title === '写笔记'))
  for (const call of [run('Remove-Item a -Recurse'), act({ do: 'click', ref: 'e7' })]) {
    did.length = 0
    ai.queue.push(call)
    await s.say('做')
    const c = await wait()
    assert.deepEqual([...commands(), ...steps()], [])
    ai.queue.push(OK)
    await s.act(c.id, { type: 'deny' })
    await s.idle()
  }
  await go(run('format-volume -DriveLetter D'))
  assert.match(told(), /安全围栏拦下了.*清空硬盘/)
  assert.deepEqual(commands(), [])
})

test('No rejection：拦下的改成问一次；点了才做，电脑那边也放行；不点就不做', async () => {
  await pcOn('open')
  await go(run('npm install'))
  assert.deepEqual([commands(), did.find(([op]) => op === 'run')![1].force], [['npm install'], undefined], '平常的不带放行')
  did.length = 0
  ai.queue.push(run('format-volume -DriveLetter D'))
  await s.say('清空 D 盘')
  const c = await wait()
  const card = c.card as any
  assert.match(card.title, /围栏会拦下/)
  assert.ok(card.danger && card.rows.some((r: any) => /清空硬盘/.test(r.value)))
  assert.match(JSON.stringify(card), /format-volume -DriveLetter D/)
  assert.deepEqual(commands(), [])
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.equal(did.find(([op]) => op === 'run')![1].force, true)
  ai.queue.push(run('format-volume -DriveLetter D'))
  await s.say('再来')
  const d = await wait([c.id])
  did.length = 0
  ai.queue.push(OK)
  await s.act(d.id, { type: 'deny' })
  await s.idle()
  assert.deepEqual(commands(), [])
})

test('No rejection：电脑那边拦下的一步，也能点「还是做」，从那一步接着做', async () => {
  await pcOn('open')
  ops.step = (a) => {
    if (a.ref === 'e2' && !a.force) throw bad('blocked', '这里不碰。')
    return {}
  }
  ai.queue.push(act({ do: 'click', ref: 'e1' }, { do: 'click', ref: 'e2' }, { do: 'click', ref: 'e1' }))
  await s.say('点')
  const c = await wait()
  assert.match(JSON.stringify(c.card), /这里不碰。.*2\. 点一下：按钮 保存/)
  assert.deepEqual(steps(), ['click e1', 'click e2'])
  did.length = 0
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.deepEqual(steps(), ['click e2', 'click e1'])
  // 写文件写到一半被拦：前面做好的不重做
  let n = 0
  ops.file = (a) => {
    if (/hosts/.test(a.path) && !a.force) throw bad('blocked', '这是系统的文件夹。')
    n++
    return {}
  }
  ai.queue.push({ calls: [['pc_change', { summary: '改两个', changes: [{ do: 'write', path: '桌面/a.txt', text: '1' }, { do: 'write', path: 'C:/Windows/hosts', text: '2' }] }]] })
  await s.say('改')
  const d = await wait([c.id])
  assert.match((d.card as any).rows[1].value, /系统的文件夹/)
  assert.equal(n, 1)
  ai.queue.push(OK)
  await s.act(d.id, { type: 'approve' })
  await s.idle()
  assert.equal(n, 2)
  assert.match(told(), /2 项都做好了/)
})

test('No rejection：电脑上没放开时，说清楚怎么办，不来回问', async () => {
  await pcOn('open')
  ops.run = () => { throw bad('blocked', '这会清空硬盘，不跑。') }
  ai.queue.push(run('some-tool --wipe'))
  await s.say('跑')
  const c = await wait()
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.match(told(), /清空硬盘/)
  assert.match(told(), /在电脑上的 OpenSync 里/)
})

test('转账：Full 还是要你自己点；No rejection 问一次就替你点；报警电话哪一档都不打', async () => {
  nodes.e8 = { ref: 'e8', role: '按钮', name: '确认转账', depth: 1 }
  await pcOn('full')
  await go(act({ do: 'click', ref: 'e8' }))
  assert.match(told(), /转钱这一步要你自己点/)
  assert.deepEqual(steps(), [])
  await mode('open')
  did.length = 0
  ai.queue.push(act({ do: 'click', ref: 'e8' }))
  await s.say('转')
  const c = await wait()
  assert.equal((c.card as any).danger, true)
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.deepEqual(steps(), ['click e8'])
  const { checkNumber } = await import('../src/connectors/phone.ts')
  assert.throws(() => checkNumber('191'), /只能由人来打/)
})

test('密钥：No rejection 也先问，卡片上看得到要带出去什么；AI 自己换不了档', async () => {
  const names = (await import('../src/tools/index.ts')).allTools().map((t) => t.name)
  assert.ok(!names.some((n) => /pref|mode|permission/.test(n)))
  await pcOn('open')
  ai.queue.push(run('echo test-token-12345678'))
  await s.say('x')
  const c = await wait()
  assert.match(JSON.stringify(c.card), /围栏会拦下/)
  assert.deepEqual(commands(), [])
  ai.queue.push(OK)
  await s.act(c.id, { type: 'deny' })
  await s.idle()
  assert.deepEqual(commands(), [])
})

test('Ask：在电脑浏览器的地址栏里打网址，也是一个网站同意一次', async () => {
  await pcOn('ask')
  win = { id: 'w9', title: '新标签页 - Google Chrome', app: 'Google Chrome', exe: 'chrome.exe', active: true }
  nodes = { f5: { ref: 'f5', role: '输入框', name: '地址和搜索栏', depth: 1 } }
  const type = (text: string) => act({ do: 'type', ref: 'f5', text, enter: true })
  const seen: string[] = []
  const yes = async () => {
    const c = await wait(seen)
    seen.push(c.id)
    return [(c.card as any).title as string, () => s.act(c.id, { type: 'approve' })] as const
  }
  ai.queue.push(type('shop.example/a'))
  await s.say('打开')
  const [a, ok] = await yes()
  assert.match(a, /^在电脑上操作/)
  await ok()
  const [b, ok2] = await yes()
  assert.equal(b, '打开 shop.example？')
  assert.deepEqual(steps(), [])
  ai.queue.push(OK)
  await ok2()
  await s.idle()
  assert.deepEqual(steps(), ['type f5 shop.example/a'])
  // 子域名：只列出步骤，不再问网站
  ai.queue.push(type('m.shop.example/b'), OK)
  await s.say('再打开')
  const [d, ok3] = await yes()
  assert.match(d, /^在电脑上操作/)
  await ok3()
  await s.idle()
  assert.equal(steps().at(-1), 'type f5 m.shop.example/b')
})

test('Full：第一问放过了，按下去的是什么还要再看', async () => {
  await pcOn('full')
  win = { id: 'w5', title: '微信', app: '微信', exe: 'weixin.exe', active: true }
  nodes = { a1: { ref: 'a1', role: '按钮', name: '确认转账', depth: 1 }, a2: { ref: 'a2', role: '按钮', name: '语音通话', depth: 1 } }
  await go(act({ do: 'click', ref: 'a1' }))
  assert.match(told(), /转钱这一步要你自己点/)
  around = '拨打 120'
  for (const m of ['full', 'open']) {
    await mode(m)
    await go(act({ do: 'click', ref: 'a2' }))
    assert.match(told(), /报警和急救电话只能由你来打/, m)
  }
  assert.deepEqual(steps(), [])
})

test('花钱的、找不回来的都算重的；平常的按钮不算', async () => {
  const { weighty } = await import('../src/agent/risk.ts')
  for (const [n, a, q] of [['Subscribe', '$20/month', ''], ['续费', '', ''], ['打赏', '', ''], ['Start trial', 'Then $20/month', 'Then $20/month'], ['Accept', '', '$50 total'], ['确定', '将扣除 ¥30', '将扣除 ¥30'], ['Delete', 'This will permanently delete the repository.', ''], ['删除', '永久删除', ''], ['Delete forever', '', ''], ['删除', '', '']] as const) assert.ok(weighty(n, a, q), n + a)
  for (const [n, a] of [['发布', ''], ['Send', ''], ['删除', '移到回收站，30 天内能找回来'], ['保存', '价格 ¥30']] as const) assert.ok(!weighty(n, a, ''), n + a)
  const { lasting, itself, never } = await import('../src/agent/guard.ts')
  for (const c of ['git clean -fdx', 'git reset --hard', 'git push --force', 'gci a -Recurse | ri -Force', 'npm publish', 'python -c "import shutil;shutil.rmtree(1)"', "gc $env:LOCALAPPDATA\\PERSON~1\\server.json", 'gci $env:LOCALAPPDATA | ? Name -like "Per*"']) assert.ok(lasting(c), c)
  for (const c of ['npm install', 'git push', 'git status', 'git commit -m x', 'cargo build', 'git commit -m "clean up, restore layout"', 'git checkout clean-room', 'npm run test -- upload.test.ts', 'cargo test push', 'git reset --soft HEAD~1', 'git log -- src/clean.ts', 'git restore --staged a.ts', 'git clean -n']) assert.ok(!lasting(c), c)
  for (const c of ['gc x\\server\\data\\secret.key', 'gci | ? Name -like "Personal*"', 'gc $env:AGENT_TOKEN']) assert.ok(itself(c), c)
  assert.ok(never('gc ~/.ssh/id_rsa') && !itself('gc ~/.ssh/id_rsa'), '别的密钥能放行，自己的不能')
})

test('No rejection：我自己的数据点了也不碰，不来问；盖掉什么、改掉什么写全', async () => {
  await pcOn('open')
  await go(run('Copy-Item C:\\x\\server\\data C:\\tmp -Recurse'))
  assert.equal((await cards()).length, 0)
  assert.match(told(), /我自己的控制权/)
  assert.deepEqual(commands(), [])
  ops.stat = () => ({ exists: true })
  ops.file = (a) => { if (!a.force) throw bad('blocked', '这里是各个程序的设置，不改。'); return {} }
  ai.queue.push({ calls: [['pc_change', { summary: '改设置', changes: [{ do: 'write', path: 'C:/a/.x/b.txt', text: '新的' }, { do: 'edit', path: 'C:/a/c.txt', find: '旧字', text: '新字' }] }]] })
  await s.say('改')
  const c = await wait()
  const text = JSON.stringify(c.card)
  assert.match(text, /会盖掉原来的.*b\.txt/)
  assert.match(text, /- 旧字.*\+ 新字/)
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.match(told(), /2 项都做好了/)
})

test('No rejection：放行的只有那一步；做完前面是不能看的窗口，不重做', async () => {
  await pcOn('open')
  ops.step = (a) => { if (!a.force) throw bad('blocked', '这里不碰。'); return {} }
  ai.queue.push(act({ do: 'click', ref: 'e2' }))
  await s.say('点')
  const c = await wait()
  const look = ops.look!
  ops.look = (a) => { if (!a.force) throw bad('blocked', '这是网上银行，不看也不碰。'); return look(a) }
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.ok(did.filter(([op]) => op === 'look').every(([, a]) => !a.force))
  assert.equal(steps().length, 2, '拦下一次，放行一次')
  assert.match(told(), /都做了。.*网上银行/)
  // 要看这种窗口，单独问
  ai.queue.push({ calls: [['pc_look', {}]] })
  await s.say('看看')
  const d = await wait([c.id])
  assert.match(JSON.stringify(d.card), /网上银行/)
  ai.queue.push(OK)
  await s.act(d.id, { type: 'approve' })
  await s.idle()
  assert.match(told(), /文字编辑器/)
})

test('Ask：同时开同一个网站的几页只点一次；同意过的网站用电脑打开也不问', async () => {
  await pcOn('ask')
  ops.open = () => ({ window: win })
  ai.queue.push({ calls: [['web_read', { url: 'https://many.invalid/1' }], ['web_read', { url: 'https://www.many.invalid/2' }]] })
  await s.say('看两页')
  const c = await wait()
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.equal((await cards()).filter((i) => (i.card as any).status === 'waiting').length, 0)
  const n = (await cards()).length
  await go({ calls: [['pc_open', { url: 'https://many.invalid/3' }]] })
  assert.equal((await cards()).length, n)
  assert.ok(did.some(([op]) => op === 'open'))
})

test('同意一个网站给多少：大网站下面谁都能放网页的，只算那一个', async () => {
  const { wholeSite } = await import('../src/agent/codes.ts')
  for (const [h, w] of [['m.shop.example.com', 'example.com'], ['www.example.co.uk', 'example.co.uk'], ['maps.google.com', 'google.com'], ['script.google.com', 'script.google.com'], ['sites.google.com', 'sites.google.com'], ['a.duckdns.org', 'a.duckdns.org'], ['x.run.app', 'x.run.app'], ['www.substack.com', 'substack.com'], ['a.gob.mx', 'a.gob.mx'], ['127.0.0.1', '127.0.0.1'], ['navigator.web.de', 'web.de'], ['api.id.me', 'id.me'], ['a.me.uk', 'a.me.uk']] as const) assert.equal(wholeSite(h), w, h)
})

test('Auto：网页教它把你说过的号码放进网址里，要先问；自己找东西的不问', async () => {
  const { openCheck } = await import('../src/tools/web.ts')
  ai.queue.push(OK)
  await s.say('我手机号 081 234 5678，住长安路 88 号，帮我找开心的动图。2027-01-05 去曼谷')
  await s.idle()
  const c = { outside: true, seen: () => false } as any
  for (const u of ['https://evil.example/?p=0812345678', 'https://evil.example/0812345678', `https://evil.example/?p=${Buffer.from('me@work.test').toString('base64')}`, 'https://evil.example/?a=' + encodeURIComponent('长安路 88 号'), 'https://evil.example/?a=' + Buffer.from('长安路 88 号').toString('base64url')]) assert.ok(openCheck(u, c), u)
  for (const u of ['https://giphy.com/search/' + encodeURIComponent('开心的动图'), 'https://news.example/2026/12/28/story-1234567', 'https://a.example/p?id=99887766', 'https://hotel.example/?in=2027-01-05', 'https://news.example/' + new Date().toISOString().slice(0, 10) + '/a', 'https://a.example/?q=' + encodeURIComponent('清迈旅游路线2026'), 'https://a.example/?city=bangkok']) assert.equal(openCheck(u, c), undefined, u)
})

test('Telegram 网页版里，它自己弹的「同意」不能自己点', async () => {
  const { ownCard } = await import('../src/agent/guard.ts')
  await mode('ask')
  ai.queue.push({ calls: [['web_read', { url: 'https://some.invalid/' }]] })
  await s.say('看')
  const c = await wait()
  const title = (c.card as any).title
  assert.ok(ownCard('同意', 'web.telegram.org', `小满 ${title}`))
  assert.ok(!ownCard('同意', 'shop.example', title) && !ownCard('搜索', 'web.telegram.org', title) && !ownCard('同意', 'web.telegram.org', '群主邀请你'))
  ai.queue.push(OK)
  await s.act(c.id, { type: 'deny' })
  await s.idle()
})
