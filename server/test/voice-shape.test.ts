import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ai, asked, eleven, spoken, s, until, phone, idle, system } from './voice-kit.ts'
const { Shape } = await import('../src/voice/shape.ts')
const { voiceFor } = await import('../src/voice/voices.ts')

/** 一秒多的正弦波，分成大小不一的小块喂进去，再数它一秒转几圈 */
function through(speed: number, pitch: number, hz = 220, seconds = 2) {
  const b = Buffer.alloc(24_000 * seconds * 2)
  for (let i = 0; i < b.length / 2; i++) b.writeInt16LE(Math.round(8000 * Math.sin((2 * Math.PI * hz * i) / 24_000)), i * 2)
  const sh = new Shape(speed, pitch)
  const out: Buffer[] = []
  for (let i = 0, n = 777; i < b.length; i += n, n = 501 + ((n * 7) % 4001)) out.push(sh.feed(b.subarray(i, i + n)))
  out.push(sh.end())
  const o = Buffer.concat(out)
  let turns = 0
  let jump = 0
  const n = o.length / 2
  for (let i = 1; i < n - 2000; i++) {
    const [a, c] = [o.readInt16LE(i * 2 - 2), o.readInt16LE(i * 2)]
    if (a < 0 && c >= 0) turns++
    jump = Math.max(jump, Math.abs(c - a))
  }
  return { seconds: n / 24_000, hz: turns / ((n - 2000) / 24_000), jump }
}

test('快慢只改长短，高低只改音高，接的地方没有咔哒声', () => {
  assert.deepEqual(new Shape(1, 0).feed(Buffer.from([1, 2, 3])), Buffer.from([1, 2, 3]))
  for (const [speed, pitch] of [[0.7, 0], [1.4, 0], [1, 4], [1, -5], [1.3, -3], [0.8, 5]] as const) {
    const r = through(speed, pitch)
    const hz = 220 * 2 ** (pitch / 12)
    assert.ok(Math.abs(r.seconds - 2 / speed) < 0.08, `${speed} ${pitch}：${r.seconds} 秒`)
    assert.ok(Math.abs(r.hz / hz - 1) < 0.03, `${speed} ${pitch}：${r.hz}，要 ${hz}`)
    // 正弦波本来一步最多走这么多，接得不顺就会跳
    assert.ok(r.jump < ((8000 * 2 * Math.PI * hz) / 24_000) * 1.8, `${speed} ${pitch}：跳了 ${r.jump}`)
  }
})

test('调快慢高低：写错的不收，太大的收到边上；下一句就生效；能试听', async () => {
  const get = async () => (await s.api('GET', '/v1/prefs')) as any
  await s.api('PATCH', '/v1/prefs', { voice: 'nobody', voiceSpeed: 9, voicePitch: '高' })
  const p = await get()
  assert.deepEqual([p.voice, p.voiceSpeed, p.voicePitch], ['stella', 1.4, 0])
  const { pcm, rate } = (await s.api('POST', '/v1/voice/sample', { voice: 'tide', voiceSpeed: 0.8 })) as any
  assert.equal(rate, 24_000)
  assert.ok(Math.abs(Buffer.from(pcm, 'base64').length / 48_000 - 2 / 0.8) < 0.1)
  assert.equal((await get()).voice, 'stella', '试听不改设置')
  await s.api('PATCH', '/v1/prefs', { voiceSpeed: 1 })
})

test('跟它说「说慢一点」就改', async () => {
  ai.queue.push({ calls: [['my_voice', { speed: 0.85, voice: 'tide' }]] }, { text: '好，慢一点说。' })
  await s.say('换个男声，说慢一点')
  await s.idle()
  const p = (await s.api('GET', '/v1/prefs')) as any
  assert.deepEqual([p.voice, p.voiceSpeed], ['tide', 0.85])
  await s.api('PATCH', '/v1/prefs', { voice: 'stella', voiceSpeed: 1 })
})

test('接上 ElevenLabs：密钥先试；用你自己的声音念；泰语和念不出来的时候用原来的', async () => {
  const bad = (await s.api('POST', '/v1/connectors/elevenlabs/connect', { granted: ['write'], fields: { key: 'nope' } })) as any
  assert.equal(bad.ok, false)
  assert.match(bad.error, /没有接受/)
  const ok = (await s.api('POST', '/v1/connectors/elevenlabs/connect', { granted: ['write'], fields: { key: 'el-key' } })) as any
  assert.equal(ok.ok, true, JSON.stringify(ok))
  const v = (await s.api('GET', '/v1/voices')) as any
  assert.deepEqual(v.voices.map((x: any) => x.id), ['stella', 'tide', 'el:myownvoice1'])
  assert.equal(v.voices[2].note, '你克隆的')
  assert.ok(!JSON.stringify(v).includes('el-key'))
  await s.api('PATCH', '/v1/prefs', { voice: 'el:myownvoice1', voiceSpeed: 1.1 })
  assert.equal(voiceFor('สวัสดีครับ'), 'stella')
  asked.length = 0
  const p = await phone()
  await until(() => spoken.some((x) => x.includes('我在，你说。')))
  assert.match(asked[0], /^\/v1\/text-to-speech\/myownvoice1\/stream-input\?model_id=eleven_flash_v2_5&output_format=pcm_24000/)
  assert.deepEqual(asked[1], { text: ' ', voice_settings: { speed: 1.1 } })
  await until(() => p.audio > 300)
  await idle(p)
  await p.bye()
  // 念不出来：说一声，用原来的念完
  eleven.bad = 9
  const q = await phone()
  assert.match((await q.seen('error')).message, /先用原来的/)
  await until(() => q.audio > 300)
  await q.bye()
  eleven.bad = 0
  await s.api('POST', '/v1/connectors/elevenlabs/disconnect')
  assert.equal(voiceFor('你好'), 'stella')
  await s.api('PATCH', '/v1/prefs', { voice: 'stella', voiceSpeed: 1 })
})

test('共享屏幕边看边说：给原图，说清是哪个窗口；画面算外面来的内容', async () => {
  const p = await phone()
  await idle(p)
  const jpeg = Buffer.concat([Buffer.from([1, 0xff, 0xd8]), Buffer.alloc(900)])
  p.send({ t: 'video', on: 'screen', title: '合同.docx「终稿」' })
  p.ws.send(jpeg)
  ai.queue.push({ text: '这一条是违约金。' })
  p.talk(600, '这个是什么意思？')
  await until(() => spoken.includes('这一条是违约金。'))
  assert.match(system().at(-1)!, /共享的窗口「合同\.docx 终稿 」，用户说「这个」/)
  const pic = ai.got.at(-1).messages.findLast((m: any) => m.role === 'user').content.find((c: any) => c.type === 'image_url')
  assert.ok(pic.image_url.url.startsWith('data:image/jpeg'))
  assert.equal(pic.image_url.detail, undefined, '压到 512 就看不清字了')
  assert.ok(s.hub.db.messages.all().some((m: any) => m.outside && /什么意思/.test(m.msg.content)))
  await idle(p)
  await p.bye()
})
