import assert from 'node:assert/strict'
import { before, test } from 'node:test'
import { boot, env } from './helpers.ts'

env({ AGENT_DEMO: '1', AGENT_LANG: 'en' })
let s: Awaited<ReturnType<typeof boot>>
before(async () => {
  s = await boot()
  await s.api('PATCH', '/v1/prefs', { lang: 'en' })
})
const last = (re: RegExp, ms = 15_000) => s.until((x) => x.run.state === 'idle' && x.items.findLast((i) => i.kind === 'agent' && !i.streaming && re.test(i.text ?? '')), ms)

test('英文的演示：说的、按钮和假数据都是英文，照着建议点能走下去', async () => {
  await s.say('What can you do?')
  const hello = await last(/This is the demo/)
  assert.deepEqual(hello.replies, ['What’s on tomorrow?', 'Order me something to eat', 'Anything in my mail?'])

  await s.say(hello.replies[0])
  await s.card('connect', 'idle')
  const r = await s.api('POST', '/v1/connectors/googlecalendar/connect', {})
  const html = await (await fetch(r.authUrl)).text()
  const form = [...html.matchAll(/<form action="([^"]+)"[^>]*>([\s\S]*?)<\/form>/g)].find((f) => />Allow</.test(f[2]!))!
  const q = new URLSearchParams([...form[2]!.matchAll(/name="(\w+)" value="([^"]*)"/g)].map((m) => [m[1]!, m[2]!]))
  await fetch(form[1]!.replace(/&#(\d+);/g, (_, n) => String.fromCharCode(n)) + '?' + q)
  const plan = await last(/two of them clash/)
  assert.deepEqual(plan.replies, ['Move the dentist to 15:30', 'I’ll leave the review early', 'Leave it'])

  await s.say(plan.replies[0])
  const a = await s.card('approval', 'waiting')
  assert.match(a.card.rows.map((x: { value: string }) => x.value).join(), /15:30/)
  await s.act(a.id, { type: 'approve' })
  await s.until((x) => x.items.at(-1)!.card?.type === 'connect' && x.run.state === 'waiting')

  // 除了用户自己写的，屏幕上不该有中文
  const seen = JSON.stringify((await s.state()).items)
  assert.doesNotMatch(seen, /[一-鿿]/, seen.match(/.{0,60}[一-鿿].{0,60}/)?.[0])
})

test('英文的演示：买东西、看天气、设提醒', async () => {
  // weather 里有 eat，不能当成点外卖
  await s.say('What’s the weather?')
  await last(/no rain/)
  await s.say('Order me something to eat')
  const c = await s.card('choices')
  await s.act(c.id, { type: 'pick', id: c.card.options[0]!.id })
  const b = await s.card('basket')
  await s.until((x) => x.run.state === 'waiting')
  assert.equal(b.card.currency, '$')
  await s.act(b.id, { type: 'confirm' })
  await last(/You pay in Grab/)
  await s.say('Remind me at 14:55 tomorrow')
  const done = await last(/It’s set/)
  assert.deepEqual(done.replies, ['Make it 10 minutes earlier', 'Show my reminders'])
  await s.say(done.replies[0])
  await last(/10 minutes earlier/)
})
