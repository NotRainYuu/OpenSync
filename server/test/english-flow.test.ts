import assert from 'node:assert/strict'
import { after, before, test } from 'node:test'
import type { Card } from '../src/protocol.ts'
import { act, ai, at, browser, open, page, ref, s, skip } from './browser-kit.ts'
import { listen, read, reply } from './helpers.ts'

/** 语言选了英文，把常见的事走一遍：你看得到的地方，一个汉字都不能有。工具的结果、系统提示只有 AI 看，照样是中文 */
const { gmail, googleCalendar } = await import('../src/connectors/google.ts')
const { tick } = await import('../src/reminders.ts')
const { isoDay, isoLocal } = await import('../src/util.ts')
const { Friendly } = await import('../src/hub.ts')
const MIN = 60_000
const HAN = /[\u3000-\u303f\u3400-\u9fff\uff00-\uffef]/
function left(v: unknown, at = ''): string[] {
  // 资料库的分类是协议里的值，界面自己换成英文
  if (typeof v === 'string') return HAN.test(v) && !/pages?\.(\d+\.)?kind$/.test(at) ? [`${at}: ${v}`] : []
  return v && typeof v === 'object' ? Object.entries(v).flatMap(([k, x]) => left(x, `${at}.${k}`)) : []
}
/** 一路上发给界面的每一条，中间状态也算 */
const events: any[] = []

/** 假的 Home Assistant */
const devices: Record<string, [state: string, name: string]> = { 'light.living': ['on', 'Living room light'], 'lock.door': ['locked', 'Front door'], 'light.hall': ['unavailable', 'Hall light'] }
const home = await listen(async (req, res) => {
  const as = ([id, [state, name]]: [string, [string, string]]) => ({ entity_id: id, state, attributes: { friendly_name: name } })
  const one = /^\/api\/states\/(.+)$/.exec(req.url!)?.[1]
  if (one) return reply(res, as([one, devices[one]!]))
  if (req.method !== 'POST') return reply(res, req.url === '/api/states' ? Object.entries(devices).map(as) : { message: 'ok' })
  const b = JSON.parse(await read(req))
  devices[b.entity_id]![0] = req.url!.endsWith('off') ? 'off' : 'on'
  reply(res, [])
})

/** 假的电脑。控件是什么，那边一直用中文说 */
const jobs: [string, any][] = []
let ops: Record<string, (a: any) => unknown>
const hangUp = new AbortController()
async function computer() {
  const win = { id: 'w1', title: 'Untitled - Notepad', app: 'Notepad', exe: 'notepad.exe', active: true }
  const nodes: any = { e1: { ref: 'e1', role: '输入框', name: 'Text editor', value: '', depth: 1 }, e2: { ref: 'e2', role: '按钮', name: 'Don’t save', depth: 1 }, e3: { ref: 'e3', role: '按钮', name: 'Save', off: true, depth: 1 } }
  ops = {
    allow: () => ({ allowed: true }),
    windows: () => ({ windows: [win], idle: 0, locked: false }),
    begin: () => ({}),
    end: () => ({}),
    look: () => ({ window: win, kind: 'uia', nodes: Object.values(nodes) }),
    aim: (a) => ({ node: nodes[a.ref ?? 'e1'], window: win, around: 'Do you want to save changes to Untitled?', real: a.ref !== 'e1', place: win.title }),
    step: (a) => (a.do === 'type' && (nodes[a.ref].value = a.text), {}),
    shot: () => ({ jpeg: Buffer.from('ffd8ffe000104a46494600', 'hex').toString('base64'), w: 900, h: 600 }),
    run: (a) => (a.command.startsWith('npm') ? { id: 'j-1', what: 'Build the app', seconds: 4, running: true, code: null, out: 'started\n' } : { code: 1, out: 'nope\n' }),
    stat: () => ({ exists: false }),
    change: () => ({}),
  }
  const r = await fetch(`${s.url}/v1/pc/jobs?name=STUDY-PC&allow=1`, { headers: { authorization: 'Bearer test-token' }, signal: hangUp.signal })
  void (async () => {
    let rest = ''
    for await (const c of r.body!.pipeThrough(new TextDecoderStream())) {
      const lines = (rest + c).split('\n')
      rest = lines.pop()!
      for (const j of lines.filter(Boolean).map((l) => JSON.parse(l))) {
        if (j.cancel) continue
        jobs.push([j.op, j.args])
        const out = await Promise.resolve().then(() => ops[j.op]!(j.args)).then((value) => ({ id: j.id, ok: true, value }), (e) => ({ id: j.id, ok: false, code: e.code ?? 'bad', message: e.message }))
        await s.api('POST', '/v1/pc/result', out)
      }
    }
  })().catch(() => {})
}

before(async () => {
  s.hub.subscribe(s.hub.seq, (e) => events.push(e))
  await s.api('PATCH', '/v1/prefs', { lang: 'en', timezone: 'Asia/Bangkok', quiet: false, morning: '', proactive: 'off' })
  await computer()
})
after(async () => {
  hangUp.abort()
  // 和别的测试放在一个进程里跑时，不把英文留给它们
  ;(await import('../src/lang.ts')).setLang('zh')
})
/** 到这一刻为止，界面上的、发给界面的，都是英文 */
async function clean() {
  const st = await s.idle()
  assert.deepEqual(left(st, 'state'), [])
  assert.deepEqual([...new Set(events.splice(0).flatMap((e) => left(e, e.type)))], [])
  return st
}
const said = (t: string) => s.until((x) => x.items.findLast((i) => i.text === t))
const OK = { text: 'Done.' }
const waiting = () => s.card('approval', 'waiting')
const rows = (c: Card) => Object.fromEntries((c as Extract<Card, { type: 'approval' }>).rows.map((r) => [r.label, r.value]))
const logged = async () => (await s.state()).activities.map((a) => a.title)
/** 让它用一次工具，弹出要点头的卡片 */
async function asks(tool: string, args: object, say = 'do it') {
  ai.queue.push({ calls: [[tool, args]] })
  await s.say(say)
  return waiting()
}
async function yes(id: string, more: object = {}) {
  ai.queue.push(OK)
  await s.act(id, { type: 'approve', ...more })
  await s.until((x) => x.run.state === 'idle' && !ai.queue.length)
}

test('连接 → 接着做；控制家里的东西；不同意；离线', async () => {
  ai.queue.push({ calls: [['home_devices', { query: 'light' }]] })
  await s.say('Is the light on?')
  const c = await s.card('connect', 'idle')
  const st = await s.until((x) => x.run.state === 'waiting' && x)
  assert.equal(st.items.at(-2)!.text, 'Connect Home Assistant first and I’ll check the devices at home.')
  assert.equal(c.card.then, 'check the devices at home')
  ai.queue.push({ text: 'It is on.' })
  await s.api('POST', '/v1/connectors/homeassistant/connect', { fields: { url: home.url, token: 'good' } })
  await said('It is on.')
  assert.ok((await logged()).includes('Checked the devices at home'))

  const a = await asks('home_control', { id: 'light.living', action: 'off', name: 'Living room light' })
  assert.deepEqual([a.card.title, a.card.confirm, a.card.deny], ['Turn off · Living room light', 'Turn off', 'Decline'])
  await yes(a.id)
  assert.equal((await s.card('approval')).card.done, 'Living room light: turned off')
  const lock = await asks('home_control', { id: 'lock.door', action: 'unlock', name: 'Front door' })
  ai.queue.push({ text: 'Okay, I left it.' })
  await s.act(lock.id, { type: 'deny' })
  await said('Okay, I left it.')
  ai.queue.push({ calls: [['home_control', { id: 'light.hall', action: 'on' }]] }, OK)
  await s.say('hall light')
  await clean()
  assert.match(ai.got.at(-1).messages.at(-1).content, /^没做成：Hall light is offline/, '工具结果的前后还是中文，AI 看得懂')
})

test('邮件：改正文、撤回、发出去；没发成的卡片', async () => {
  s.hub.setLink('gmail', { status: 'on', granted: ['read', 'write'], account: 'me@example.com' })
  const sent: any[] = []
  gmail.search = async () => [{ id: 'g1', from: 'Landlord <landlord@example.com>', to: 'me@example.com', subject: 'Air conditioner', at: Date.now() - MIN, unread: true, snippet: 'Thursday 9 to 11' }]
  gmail.send = async (m) => void sent.push(m)
  ai.queue.push({ calls: [['mail_search', { query: 'air' }]] })
  const a = await asks('mail_send', { to: 'dentist@example.com', subject: 'Thursday', body: 'I will be there.' }, 'tell the dentist I will come')
  assert.deepEqual([a.card.title, a.card.confirm, a.card.deny, rows(a.card)], ['Send email', 'Send', 'Don’t send', { To: 'dentist@example.com', Subject: 'Thursday' }])
  await s.act(a.id, { type: 'approve', body: 'I’ll be there.' })
  await s.card('approval', 'sending')
  await s.act(a.id, { type: 'undo' })
  await waiting()
  ai.queue.push(OK)
  await s.act(a.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)!.text === 'Done.', 9000)
  assert.equal((await s.card('approval')).card.done, 'Sent')
  assert.equal(sent.length, 1)
  assert.ok((await logged()).includes('Found mail about “air”'))

  gmail.send = async () => {
    throw new Friendly('Gmail did not accept the message.')
  }
  const b = await asks('mail_send', { to: 'dentist@example.com', subject: 'Again', body: 'Hello', reply_to: 'gmail:g1' })
  assert.equal(b.card.title, 'Reply to email')
  ai.queue.push({ text: 'It did not go out.' })
  await s.act(b.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)!.text === 'It did not go out.', 9000)
  assert.equal((await s.card('approval', 'failed')).card.error, 'Gmail did not accept the message.')
  await clean()
})

test('日程：新建、改时间、删除，日期都是英文的', async () => {
  s.hub.setLink('googlecalendar', { status: 'on', granted: ['read', 'write'] })
  const day = isoDay(Date.now() + 24 * 60 * MIN)
  const e = { id: 'e1', title: 'Dentist', start: Date.parse(day + 'T10:00+07:00'), end: Date.parse(day + 'T11:00+07:00'), location: 'Smile Clinic' }
  googleCalendar.list = async () => ({ events: [e, { id: 'e2', title: 'Trip', start: Date.parse('2030-01-10T00:00+07:00'), end: Date.parse('2030-01-13T00:00+07:00'), allDay: true }], failed: [], read: ['primary'] })
  googleCalendar.get = async () => e
  googleCalendar.create = async (x) => ({ ...x, id: 'n1' }) as typeof e
  googleCalendar.update = async (_id, p) => ({ ...e, ...p })
  googleCalendar.remove = async () => {}
  ai.queue.push({ text: 'Here is tomorrow.', calls: [['calendar_list', { from: day, show: true }]] }, OK)
  await s.say('What is on tomorrow?')
  await s.idle()
  assert.equal((await s.card('agenda')).card.title, 'Tomorrow')
  assert.ok((await logged()).includes('Checked the calendar for tomorrow'))
  const a = await asks('calendar_create', { title: 'Lunch', start: day + 'T12:00', end: day + 'T13:00', location: 'Old Town', note: 'Bring the keys' })
  assert.deepEqual(rows(a.card), { Event: 'Lunch', Time: 'Tomorrow 12:00–13:00', Place: 'Old Town', Notes: 'Bring the keys' })
  await yes(a.id)
  assert.equal((await s.card('approval')).card.done, 'Added to calendar: Tomorrow 12:00')
  const b = await asks('calendar_update', { id: 'e1', start: day + 'T15:00' })
  assert.deepEqual([b.card.title, b.card.confirm], ['Change event', 'Move to 15:00'])
  await yes(b.id)
  const c = await asks('calendar_create', { title: 'Trip', start: '2030-01-10', end: '2030-01-12' })
  assert.match(rows(c.card).Time!, /^Jan 10 – Jan 12, all day$/)
  ai.queue.push(OK)
  await s.act(c.id, { type: 'deny' })
  await s.idle()
  await yes((await asks('calendar_delete', { id: 'e1' })).id)
  assert.equal((await s.card('approval')).card.done, 'Deleted')
  await clean()
})

test('提醒：到点、错过、每天的任务、盯着的事、改和删', async () => {
  const t = Date.now() + 90 * MIN
  ai.queue.push({ calls: [['create_reminder', { kind: 'time', text: 'Leave for the dentist', at: isoLocal(t) }]] }, { text: 'Set.' })
  await s.say('remind me')
  await said('Set.')
  await tick(t + 1000)
  assert.equal((await said('Leave for the dentist')).event!.label, 'Reminder')
  assert.ok((await logged()).includes('Reminded you: Leave for the dentist'))
  // 服务器没开，晚了两个小时才说
  await s.api('POST', '/v1/reminders', { text: 'Call Mum', at: t })
  await tick(t + 120 * MIN)
  const late = await s.until((x) => x.items.findLast((i) => i.text?.startsWith('Call Mum')))
  assert.match(late.text!, /^Call Mum \(planned for (today|tomorrow) \d\d:\d\d, but the server was off\)$/)

  ai.queue.push({ calls: [['create_reminder', { kind: 'task', text: 'Weather', at: isoLocal(t), repeat: 'daily', task: 'Check the weather' }]] }, { text: 'Every day then.' })
  await s.say('every day')
  await said('Every day then.')
  ai.queue.push({ text: 'Sunny today.' })
  await tick(t + 1000)
  assert.equal((await said('Sunny today.')).event!.label, 'Scheduled task')

  ai.queue.push({ calls: [['create_reminder', { kind: 'watch', text: 'Ticket price', condition: 'Under 1,000 baht', every_minutes: 15 }]] }, { text: 'Watching it.' })
  await s.say('watch the price')
  await said('Watching it.')
  ai.queue.push({ text: 'YES\nIt is 950 now.' }, { text: 'The ticket is 950 baht.' })
  await tick(Date.now() + 20 * MIN)
  assert.equal((await said('The ticket is 950 baht.')).event!.label, 'Watching')
  assert.match(JSON.stringify(ai.got.at(-1).messages[0].content), /用户的界面是英文/)

  const r = (await s.state()).reminders.find((x) => x.text === 'Weather')!
  const del = await asks('delete_reminder', { id: r.id }).catch(() => undefined)
  if (del) await yes(del.id)
  await clean()
  for (const x of (await s.state()).reminders) await s.api('DELETE', '/v1/reminders/' + x.id)
})

test('大事列成计划：开始、记进度、停止、接着办', async () => {
  const id = () => s.hub.db.goals.all().at(-1)!.id
  ai.queue.push({ text: 'Here is a plan.', calls: [['plan_create', { title: 'Trip to Tokyo', aim: 'Under 40,000 baht', steps: ['Find flights', 'Book a hotel', 'Plan the days'] }]] })
  await s.say('help me plan a trip to Tokyo')
  const c = await s.card('plan')
  ai.queue.push(
    () => ({ calls: [['plan_update', { goal: id(), steps: [{ id: 's1', state: 'done', note: 'AirAsia, 9,200' }, { id: 's2', state: 'waiting', you: true, note: 'Pick a hotel' }, { id: 's3', state: 'waiting', you: true, note: 'Needs the hotel first' }] }]] }),
    { text: 'Which hotel do you like?' },
  )
  await s.act(c.id, { type: 'approve' })
  await said('Which hotel do you like?')
  await s.idle()
  await s.api('POST', `/v1/goals/${id()}/pause`).catch(() => {})
  const log = await logged()
  assert.ok(log.includes('Made a plan: Trip to Tokyo') && log.includes('Started: Trip to Tokyo'), log.join('\n'))
  await clean()
  await s.api('DELETE', '/v1/goals/' + id())
  await s.until((x) => x.run.state === 'idle' && !ai.queue.length)
})

test('浏览器：要验证码的时候停下来，点了允许它自己去拿；要付钱的先问', { skip }, async () => {
  page('/en', '<h1>Sign in</h1><p>Enter the code we sent to +66 •• 4567</p><input name=otp maxlength=6 autocomplete="one-time-code" aria-label="Verification code"><button onclick="if(document.querySelector(\'input\').value==\'998877\')location=\'/en-shop\'">Verify</button>', 'Corner shop')
  page('/en-shop', '<h1>Checkout</h1><p>Total: $42.00</p><input id=q aria-label="Search"><button onclick="document.title=\'Paid\'">Place order</button>', 'Corner shop')
  const { setMeta } = await import('../src/db.ts')
  setMeta('sms', { key: 'x' })
  s.hub.setLink('gmail', { status: 'off' })
  s.hub.setLink('sms', { status: 'on', granted: ['read'] })
  ai.queue.push(open('/en', 'Order the lamp'), act(() => [{ do: 'click', ref: ref('Verify') }]), OK)
  await s.say(`Order the lamp on ${at('/en')}`)
  const c = await s.until((x) => x.items.findLast((i) => i.card?.type === 'browser' && i.card.block?.kind === 'code' && i.card.block.auto))
  const block = (c.card as Extract<Card, { type: 'browser' }>).block!
  assert.deepEqual([block.title, block.auto!.from], ['Fill in the code', 'text messages'])
  await s.act(c.id, { type: 'autocode', always: true })
  await s.until((x) => x.run.label === 'Waiting for a code')
  const { received } = await import('../src/agent/codes.ts')
  received('Text message', '+66', 'Your 127.0.0.1 code is 998877. It expires in 5 minutes.')
  await s.until((x) => x.run.state === 'idle' && !ai.queue.length)
  assert.ok((await logged()).includes('Filled in the code from text messages on 127.0.0.1'), (await logged()).join('\n'))

  ai.queue.push({ calls: [['browser_read', {}]] }, act(() => [{ do: 'click', ref: ref('Place order') }]))
  await s.say('go on')
  const a = await waiting()
  assert.equal(a.card.title, 'Click “Place order”?')
  assert.equal(rows(a.card).Site, '127.0.0.1')
  await yes(a.id)
  assert.equal((await s.card('approval')).card.done, 'Clicked “Place order”')
  await clean()
  assert.doesNotMatch(JSON.stringify([ai.got, (await s.state()).items]), /998877/)
  await browser.close()
})

test('电脑：平常的步骤、丢东西的先问、命令、改文件；报错和不同意', async () => {
  assert.equal((await s.api('POST', '/v1/connectors/pc/connect', { granted: ['read', 'write', 'run'] })).ok, true)
  jobs.length = 0
  ai.queue.push({ calls: [['pc_act', { goal: 'Write the note', steps: [{ do: 'type', ref: 'e1', text: 'Hello' }] }]] }, OK)
  await s.say('write hello in Notepad')
  await s.until((x) => x.run.state === 'idle' && !ai.queue.length)
  assert.ok((await s.state()).items.some((i) => i.text === 'I’ll do this on your PC: write the note.'))
  assert.ok((await s.state()).items.some((i) => i.card?.type === 'pc'))
  const a = await asks('pc_act', { goal: 'Close Notepad', steps: [{ do: 'click', ref: 'e2' }] })
  assert.equal(a.card.title, 'Click “Don’t save”?')
  assert.deepEqual(rows(a.card), { App: 'Notepad · Untitled - Notepad', 'The window says': 'Do you want to save changes to Untitled?' })
  await yes(a.id)

  const run = await asks('pc_run', { command: 'Remove-Item old.txt', why: 'Delete the old file' })
  assert.deepEqual([run.card.title, run.card.confirm], ['Run this command on the PC?', 'Run'])
  assert.equal(rows(run.card).Note, 'Deletes things, skipping the Recycle Bin')
  await yes(run.id)
  assert.equal((await s.card('approval')).card.done, 'Ran the command, it reported an error (1)')
  const job = await asks('pc_run', { command: 'npm run build', why: 'Build the app', background: true })
  await yes(job.id)
  ai.queue.push({ text: 'The build is done.' })
  await s.api('POST', '/v1/pc/done', { id: 'j-1', what: 'Build the app', seconds: 30, running: false, code: 2, out: 'x' })
  assert.equal((await said('The build is done.')).event!.label, 'Background command')
  assert.ok((await logged()).includes('Background command finished: Build the app'))

  const files = await asks('pc_change', { summary: 'Tidy up the invoices', changes: [{ do: 'mkdir', path: 'C:\\in\\2026' }, { do: 'move', path: 'C:\\in\\a.pdf', to: 'C:\\in\\2026\\a.pdf' }, { do: 'trash', path: 'C:\\in\\old.txt' }] })
  assert.match(files.card.body!, /^New folder C:\\in\\2026\nMove C:\\in\\a\.pdf → .*\nRecycle C:\\in\\old\.txt$/)
  assert.deepEqual(rows(files.card), { Changes: '3', 'To the Recycle Bin': '1, can be restored' })
  ai.queue.push({ text: 'Left as it is.' })
  await s.act(files.id, { type: 'deny' })
  await said('Left as it is.')
  await clean()
  assert.deepEqual(left(jobs, 'jobs'), [], '显示在你电脑上的那几个字也是英文')
})

test('选了 Ask，一批操作先列出来看：哪个按钮、写什么都用英文说', async () => {
  const { mode } = (await s.state()).prefs
  await s.api('PATCH', '/v1/prefs', { mode: 'ask' })
  const a = await asks('pc_act', { goal: 'Save the note', steps: [{ do: 'click', ref: 'e3' }, { do: 'type', ref: 'e1', text: 'Bye', enter: true }, { do: 'press', text: 'Ctrl+S' }] })
  assert.equal(a.card.title, 'Do this on the PC: Save the note')
  assert.equal(a.card.body, '1. Click: button Save\n2. Fill in: field Text editor\n   Text: Bye, then press Enter\n3. Press Ctrl+S')
  ai.queue.push(OK)
  await s.act(a.id, { type: 'deny' })
  await s.idle()
  await s.api('PATCH', '/v1/prefs', { mode })
  await clean()
})

test('记忆、资料库、文件、清单、选项、网页', async () => {
  ai.queue.push({ calls: [['remember', { text: 'Likes window seats' }], ['library_save', { title: 'Flat', text: 'Rent is 18,000 baht, due on the 5th.' }], ['make_file', { kind: 'text', title: 'Packing list', content: '- Passport\n- Charger' }], ['make_app', { title: 'Tip counter', html: '<!doctype html><title>t</title><body><p>Tip counter for the table</p></body>' }]] }, { calls: [['show_choices', { title: 'Which one?', options: [{ title: 'Window' }, { title: 'Aisle' }] }]] })
  await s.say('My work email is sam@example.com. Remember my seat, save the flat, make a list')
  const c = await s.card('choices')
  ai.queue.push(OK)
  await s.act(c.id, { type: 'pick', id: c.card.options[0]!.id })
  await s.until((x) => x.run.state === 'idle' && !ai.queue.length)
  const st = await clean()
  assert.ok(st.memories.some((m) => m.text === 'User’s work email: sam@example.com' && /^You said this on /.test(m.from)), JSON.stringify(st.memories))
  const log = await logged()
  for (const t of ['Made a text file: Packing list', 'Made a mini app: Tip counter', 'Remembered your work email']) assert.ok(log.includes(t), t + '\n' + log.join('\n'))
  const { made } = await s.api('GET', '/v1/made')
  assert.deepEqual(left(made, 'made'), [])
  await yes((await asks('made_delete', { id: made.find((m: any) => m.kind === 'app').id })).id)
  // 选了 Ask，没说过的网址先问。用 .test 的，万一没拦住也连不出去
  const { mode } = (await s.state()).prefs
  await s.api('PATCH', '/v1/prefs', { mode: 'ask' })
  const w = await asks('web_read', { url: 'https://shop.test/?q=sam@example.com' })
  assert.equal(w.card.title, 'Open shop.test?')
  ai.queue.push(OK)
  await s.act(w.id, { type: 'deny' })
  await s.idle()
  await s.api('PATCH', '/v1/prefs', { mode })
  await clean()
})

test('AI 出错、按停止、固定的几句带上称呼', async () => {
  const { line } = await import('../src/agent/manner.ts')
  ai.queue.push({ status: 400, error: 'nope' })
  await s.say('hello')
  await s.until((x) => x.items.at(-1)!.error)
  await clean()
  await s.api('PATCH', '/v1/persona', { callMe: 'Sam', tone: '' })
  assert.equal(line('connect', { 服务: 'Gmail', 事: 'Check your mail' }), 'Sam, connect Gmail first and I’ll check your mail.')
  assert.equal(line('talk_hello'), 'Sam, I’m here, go ahead.')
  assert.equal(line('error', { 原因: 'No answer came back this time.' }), 'Sam, no answer came back this time.')
  assert.equal(line('error', { 原因: 'DeepSeek is busy.' }), 'Sam, DeepSeek is busy.')
  assert.equal(line('pc', { 事: 'Tidy up the invoices' }), 'Sam, I’ll do this on your PC: tidy up the invoices.')
  assert.equal(line('talk_hello', {}, 'zh'), 'Sam，我在，你说。')
  await s.api('PATCH', '/v1/persona', { callMe: '' })
})

test('改写语气：英文的请它用英文写，夹着中文的不要；两种语言各存各的', async () => {
  const { line, rewrite } = await import('../src/agent/manner.ts')
  const { setLang } = await import('../src/lang.ts')
  ai.queue.push({ text: JSON.stringify({ talk_hello: ['Hey you, I’m all ears!', 'Hey you, 我在'], talk_drop: ['Fine, dropping it.'], error: ['Ugh. {原因}!'], connect: ['Hook up {服务} and I’m on it: {事}.'] }) })
  await s.api('PATCH', '/v1/persona', { callMe: '', tone: 'cheeky' })
  assert.equal(await rewrite(), 4)
  assert.equal(line('talk_drop'), 'Fine, dropping it.')
  const asked = ai.got.at(-1).messages.map((m: any) => m.content).join('\n')
  assert.match(asked, /用英文写/)
  assert.match(asked, /I’m here, go ahead/)
  for (let i = 0; i < 3; i++) assert.equal(line('talk_hello'), 'Hey you, I’m all ears!')
  assert.equal(line('error', { 原因: 'No answer came back.' }), 'Ugh. No answer came back.')
  setLang('zh')
  assert.equal(line('talk_drop'), '好，不做了。', '中文的还没改写过')
  setLang('en')
  assert.equal(line('talk_drop'), 'Fine, dropping it.')
  await s.api('PATCH', '/v1/persona', { tone: '' })
  await s.idle()
})

test('早上的消息：系统提示说了用英文写；换语言以外不会变，中文的那份一字不多', async () => {
  const { setLang } = await import('../src/lang.ts')
  const { systemPrompt } = await import('../src/agent/prompt.ts')
  const en = systemPrompt('')
  assert.equal(en, systemPrompt(''))
  assert.match(en, /你自己开的头（早上的消息、提醒/)
  setLang('zh')
  assert.doesNotMatch(systemPrompt(''), /用户的界面是英文/)
  setLang('en')
  ai.got.length = 0
  await s.api('POST', '/v1/reminders', { text: 'Pay the rent', at: Date.now() + 5 * 60 * MIN })
  s.hub.setLink('googlecalendar', { status: 'off' })
  s.hub.setLink('gmail', { status: 'off' })
  await s.api('PATCH', '/v1/prefs', { morning: '00:00', proactive: 'important' })
  ai.queue.push({ text: 'Good morning. Rent is due today.' })
  const day = isoDay(Date.now() + 24 * 60 * MIN)
  await tick(Date.parse(day + 'T00:01+07:00'))
  assert.equal((await said('Good morning. Rent is due today.')).event!.label, 'Good morning')
  assert.match(ai.got[0].messages[0].content, /用户的界面是英文/)
  await s.api('PATCH', '/v1/prefs', { morning: '' })
  await clean()
})
