import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ai, heard, spoken, s, nap, until, phone, idle } from './voice-kit.ts'

/** 假的电脑：只管打开 App、接声音 */
const opened: any[] = []
let cable: string | undefined = 'CABLE Input'
async function computer() {
  const r = await fetch(`${s.url}/v1/pc/jobs?name=pc&allow=0`, { headers: { authorization: 'Bearer test-token' } })
  void (async () => {
    let left = ''
    for await (const c of r.body!.pipeThrough(new TextDecoderStream())) {
      const lines = (left + c).split('\n')
      left = lines.pop()!
      for (const l of lines.filter(Boolean)) {
        const j = JSON.parse(l)
        opened.push([j.op, j.args])
        const value = j.op === 'call_check' ? { cable, apps: { phone: true, whatsapp: true, wechat: true } } : {}
        await s.api('POST', '/v1/pc/result', { id: j.id, ok: true, value })
      }
    }
  })().catch(() => {})
}
const CALL = { name: '小王', app: 'whatsapp', number: '+66 81 234 5678', purpose: '问他七点能不能来吃饭', language: 'zh-CN' }

test('用自己的号码打：没有虚拟声卡连不上；你点拨打，对方出声它才开口；说完提醒你挂', async () => {
  await computer()
  cable = undefined
  const go = () => s.api('POST', '/v1/connectors/mycall/connect', { granted: ['write'] })
  assert.match((await go()).error, /虚拟声卡/)
  cable = 'CABLE Input'
  assert.equal((await go()).ok, true)

  ai.queue.push({ calls: [['phone_call', CALL]] })
  await s.say('打给小王')
  const c = await s.card('call', 'waiting')
  assert.equal(c.card.app, 'whatsapp')
  assert.equal(opened.filter(([op]) => op === 'call_open').length, 0, '没点之前什么都不打开')
  await s.act(c.id, { type: 'call' })
  await until(() => opened.some(([op]) => op === 'call_open'))
  assert.deepEqual(opened.at(-1), ['call_open', { item: c.id, app: 'whatsapp', name: '小王', number: '+66812345678' }])
  assert.match((await s.card('call', 'dialing')).card.guide!, /WhatsApp 里点语音通话/)

  const p = await phone('kind=call&item=' + c.id)
  p.talk(1000, '嘟嘟嘟。')
  await until(() => heard.length === 1)
  await nap(700)
  assert.equal(ai.got.length, 1, '还在响铃，不开口')
  assert.equal((await s.card('call')).card.status, 'dialing')
  ai.queue.push({ text: '你好，我是 AI 助理，代小雨打来，通话会转成文字。七点能来吃饭吗？' })
  p.talk(400, '喂？')
  await until(() => spoken.some((x) => /七点能来吃饭/.test(x)))
  assert.equal((await s.card('call')).card.status, 'live')
  await idle(p)

  // 你自己接过去说，它不出声，但记着对方的话
  p.send({ t: 'take', on: true })
  p.talk(400, '你是真人吗？')
  await s.until((x) => (x.items.find((i) => i.id === c.id)!.card as any).lines.length === 3)
  await nap(200)
  assert.equal(ai.got.length, 2)
  ai.queue.push({ text: '那七点见，对吗？' })
  p.send({ t: 'take', on: false })
  await until(() => spoken.includes('那七点见，对吗？'))
  await idle(p)
  ai.queue.push({ text: '好的，再见。', calls: [['end_call', { success: true, result: '小王七点来' }]] }, { text: '小王 **七点来**。' })
  p.talk(400, '对，七点见')
  assert.match((await p.seen('end')).reason, /点一下挂断/)
  const st = await s.idle()
  const card = st.items.find((i) => i.id === c.id)!.card as any
  assert.equal(card.status, 'ended')
  assert.equal(card.result, '小王七点来')
  assert.match(card.guide, /WhatsApp 里点挂断/)
  assert.equal(st.items.at(-1)!.text, '小王 **七点来**。')
})

test('接通以后一直没有人说话：不一直等，提醒你挂断', async () => {
  const { wait } = await import('../src/voice/bridge.ts')
  Object.assign(wait, { picked: 600, silent: 1200 })
  ai.queue.push({ calls: [['phone_call', CALL]] })
  await s.say('打给小王')
  const c = await s.card('call', 'waiting')
  await s.act(c.id, { type: 'call' })
  const p = await phone('kind=call&item=' + c.id)
  ai.queue.push({ text: '你好，有人吗？' }, { text: '没有人说话。' })
  p.talk(1000, '嘟嘟嘟。')
  await until(() => spoken.includes('你好，有人吗？'))
  assert.match((await p.seen('end')).reason, /点一下挂断/)
  const st = await s.idle()
  assert.match((st.items.find((i) => i.id === c.id)!.card as any).result, /一直没有人说话/)
  Object.assign(wait, { picked: 8000, silent: 30_000 })
})

test('微信不用号码；中途点停，电脑也断开；语音菜单会按键', async () => {
  ai.queue.push({ calls: [['phone_call', { ...CALL, app: 'wechat', number: undefined }]] })
  await s.say('微信打给小王')
  const c = await s.card('call', 'waiting')
  assert.equal(c.card.app, 'wechat')
  await s.act(c.id, { type: 'call' })
  const p = await phone('kind=call&item=' + c.id)
  ai.queue.push({ text: '', calls: [['press_keys', { digits: '1#' }]] })
  p.talk(400, '订位请按一')
  await until(() => p.audio >= 600, '按键的声音')
  await s.until((x) => (x.items.find((i) => i.id === c.id)!.card as any).lines.at(-1)?.text === '（按了 1#）')
  ai.queue.push({ text: '好，不打了。' })
  await s.act(c.id, { type: 'hangup' })
  await p.seen('end')
  await until(() => opened.some(([op]) => op === 'call_close'))
  assert.equal((await s.card('call', 'ended')).card.cut, true)
  await s.idle()
  // 普通电话一定要号码
  ai.queue.push({ calls: [['phone_call', { ...CALL, app: 'phone', number: undefined }]] }, { text: '号码是多少？' })
  await s.say('打给小王')
  await s.idle()
  assert.match(ai.got.at(-1).messages.at(-1).content, /要填 number/)
})
