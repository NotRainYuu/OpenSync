import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ai, heard, spoken, tts, words, s, nap, until, phone, idle, system } from './voice-kit.ts'

test('没配对的接不进来；没有 DeepSeek 密钥时说清楚', async () => {
  await assert.rejects(phone('kind=talk', 'wrong'), /401/)
  const key = process.env.DEEPSEEK_API_KEY
  process.env.DEEPSEEK_API_KEY = ''
  const p = await phone()
  assert.match((await p.seen('end')).reason, /DeepSeek 密钥/)
  process.env.DEEPSEEK_API_KEY = key
})

test('说一句 → 听写 → 想 → 念出来；对话里都有；念的没有符号；不再长篇思考', async () => {
  const p = await phone()
  await until(() => spoken[0] === '我在，你说。')
  await idle(p)
  ai.queue.push({ text: '明天 **两件事**：10 点过方案，11 点看牙医。\n- [详情](https://a.com/x)\n<replies>["好"]</replies>' })
  p.talk(700, '明天忙吗？')
  assert.equal((await p.seen('you')).text, '明天忙吗？')
  await until(() => spoken[1]?.includes('详情'))
  assert.equal(spoken[1], '明天 两件事：10 点过方案，11 点看牙医。详情。')
  await p.seen('state', (m) => m.state === 'speaking')
  await until(() => p.got.filter((m) => m.t === 'me').length >= 3, '字幕')
  await idle(p)
  const st = await s.idle()
  const [me, it] = st.items.slice(-2)
  assert.deepEqual([me!.kind, me!.text, me!.voice], ['user', '明天忙吗？', true])
  assert.equal(it!.voice, true)
  const q = system()
  assert.match(q.at(-1)!, /明天忙吗[\s\S]*现在是语音通话/)
  assert.ok(p.audio > 2000)
  // 听写的声音带着开口前的那一点，又没有一直录着
  assert.ok(heard[0]! > 700 * 32 && heard[0]! < 1700 * 32, String(heard[0]))
  await p.bye()
  // 挂了以后就不再提，也没有留在对话里
  ai.queue.push({ text: '不客气。' })
  await s.say('谢谢')
  await s.idle()
  assert.ok(!JSON.stringify(ai.got.at(-1).messages).includes('现在是语音通话'))
})

test('插话：先压低，听出真的在说就停，告诉它念到了哪里；「嗯」不算插话', async () => {
  const p = await phone()
  await idle(p)
  ai.queue.push({ text: '第一件事是过方案，地点在三楼的大会议室，记得带上电脑和合同，还有上次的报价单。' })
  p.talk(400, '明天有什么？')
  await p.seen('me', (m) => /第一件/.test(m.text))
  p.talk(300, '嗯。')
  await p.seen('duck', (m) => m.on)
  await p.seen('duck', (m) => !m.on)
  assert.ok(!p.last('flush'))
  await nap(300)
  ai.queue.push({ text: '好，改到下午。' })
  p.talk(900, '等一下，改到', '等一下，改到下午')
  await p.seen('flush')
  p.send({ t: 'left', ms: 1000 })
  await until(() => spoken.includes('好，改到下午。'))
  assert.match(system().at(-1)!, /等一下，改到下午\n（你刚才念到「.*会议室.*」就被打断了/)
  assert.doesNotMatch(system().at(-1)!, /报价单/)
  await p.bye()
})

test('没说完就停顿：多等一会儿，合成一句；回答到一半又开口，两句一起答', async () => {
  const p = await phone()
  await idle(p)
  ai.queue.push({ text: '好的。' })
  p.talk(400, '帮我订一个，', '帮我订一个，明天七点的位子')
  await nap(1100)
  assert.ok(!p.last('you'), '听着没说完，先不回')
  p.talk(400)
  assert.equal((await p.seen('you')).text, '帮我订一个，明天七点的位子')
  await until(() => spoken.includes('好的。'))
  await idle(p)

  // 它还没开口，你又补了一句
  ai.queue.push({ text: '一二三四五六七八九十', slow: 200 }, { text: '两句都听到了。' })
  p.talk(400, '找一家日料。', '要安静一点的。')
  await p.seen('you', (m) => m.text === '找一家日料。')
  p.talk(400)
  await until(() => spoken.includes('两句都听到了。'))
  assert.match(system().at(-2)!, /找一家日料/)
  assert.match(system().at(-1)!, /要安静一点的/)
  await p.bye()
})

test('嘴上说「可以」不算点头；说「不用了」就不做；「停」只是闭嘴，不用问 AI', async () => {
  const p = await phone()
  await idle(p)
  ai.queue.push({ calls: [['create_reminder', { text: '喝水', at: '2030-01-01T10:00' }]] }, { text: '定好了。' })
  p.talk(400, '提醒我喝水')
  await until(() => spoken.includes('定好了。'))
  await idle(p)
  ai.queue.push({ calls: [['pc_look', {}]] })
  p.talk(400, '看看我的电脑')
  await until(() => spoken.some((x) => /点了我就去做/.test(x)), '连接卡片也说一声')
  await idle(p)
  await s.api('POST', '/v1/run/stop')
  await s.idle()

  // 选了 Ask，打开新网站要点头
  await s.api('PATCH', '/v1/prefs', { mode: 'ask' })
  const id = await (async () => {
    ai.queue.push({ calls: [['web_read', { url: 'https://unseen.example/a?q=abc123' }]] })
    p.talk(400, '打开那个网页')
    return (await s.card('approval', 'waiting')).id
  })()
  await until(() => spoken.some((x) => /看一下屏幕/.test(x)))
  await idle(p)
  const asked = ai.got.length
  p.talk(400, '可以。')
  await until(() => spoken.some((x) => /嘴上说的不算/.test(x)))
  assert.equal(s.hub.cardOf(id, 'approval')!.status, 'waiting')
  assert.equal(ai.got.length, asked, '不用为这个问 AI')
  await idle(p)
  ai.queue.push({ text: '那就先放着，还有别的事要办吗，我可以帮你看看明天的安排和邮件。' })
  p.talk(400, '不用了')
  await until(() => s.hub.cardOf(id, 'approval')!.status === 'denied')
  await p.seen('me', (m) => /先放着/.test(m.text))
  const n = ai.got.length
  p.talk(300, '停。')
  await p.seen('flush')
  await nap(300)
  assert.equal(ai.got.length, n)
  await s.api('PATCH', '/v1/prefs', { mode: 'auto' })
  await p.bye()
})

test('自己的回声：听到的是自己刚说的，就当没听见', async () => {
  const p = await phone()
  await idle(p)
  ai.queue.push({ text: '明天上午十点在三楼开会，记得带电脑，会议大概一个小时。' })
  p.talk(400, '明天有什么事？')
  await p.seen('me', (m) => /三楼/.test(m.text))
  await nap(500)
  p.talk(900, '在三楼开会', '在三楼开会记得')
  await p.seen('duck', (m) => m.on)
  await p.seen('duck', (m) => !m.on)
  await idle(p)
  assert.ok(!p.last('flush'))
  assert.equal(p.got.filter((m) => m.t === 'you').length, 1)
  assert.equal(ai.got.length, 1)
  await p.bye()
})

test('它快念完时你就开口，用的是它刚说过的词：不当成回声', async () => {
  const p = await phone()
  await idle(p)
  ai.queue.push({ text: '两件事撞了，牙医那边是挪到下午还是挪到明天上午？' }, { text: '好，挪好了。' })
  p.talk(400, '明天有什么')
  await p.seen('me', (m) => /牙医/.test(m.text))
  await nap(2150)
  p.talk(1500, '挪到下午', '挪到下午', '挪到下午')
  await until(() => p.got.filter((m) => m.t === 'you').length === 2)
  await until(() => spoken.includes('好，挪好了。'))
  await idle(p)
  words.length = 0
  await p.bye()
})

test('重复它刚才更早说过的话，不是回声；有声音但听不出话，不会打断它', async () => {
  const p = await phone()
  await idle(p)
  ai.queue.push({ text: '明天上午十点在三楼开会。记得带电脑和合同，还有上次的报价单，路上可能会堵车，早一点出门比较好。' })
  p.talk(400, '明天有什么事？')
  await p.seen('me', (m) => /报价单/.test(m.text))
  await nap(1200)
  ai.queue.push({ text: '对，三楼的大会议室。' })
  p.talk(900, '在三楼开会', '在三楼开会')
  await p.seen('flush')
  await until(() => spoken.includes('对，三楼的大会议室。'))
  await idle(p)

  const n = p.got.length
  ai.queue.push({ text: '第一件事是过方案，地点在三楼的大会议室，记得带上电脑和合同，还有上次的报价单，下午还要去看牙医。' })
  p.talk(400, '还有呢？')
  await until(() => p.got.slice(n).some((m) => m.t === 'me' && /第一件/.test(m.text)))
  p.talk(3400, '', '', '', '', '')
  await nap(3600)
  assert.ok(!p.got.slice(n).some((m) => m.t === 'flush'))
  assert.equal(p.last('duck').on, false, '声音放回来')
  words.length = 0
  await p.bye()
})

test('断线时念到一半：接上以后从那一句接着念，不会从头来，也不会就这么没了', async () => {
  const p = await phone()
  await idle(p)
  ai.queue.push({ text: '第一句话在这里。第二句话说的是会议室在三楼。第三句话说的是记得带电脑。' })
  p.talk(400, '说三句')
  await p.seen('me', (m) => /第二句/.test(m.text))
  p.ws.terminate()
  await nap(200)
  spoken.length = 0
  const q = await phone()
  await q.seen('flush')
  await until(() => spoken.length)
  assert.match(spoken[0]!, /^第二句.*第三句/)
  await q.seen('me', (m) => /第三句/.test(m.text))
  await idle(q)
  await q.bye()
})

test('回答到一半被打断，后面的新回答不会和旧的半句连在一起；念字的那边卡住会换一条线', async () => {
  const p = await phone()
  await idle(p)
  ai.queue.push({ text: '这半句还没有标点所以还没念', slow: 300 }, { text: '新的回答。' })
  p.talk(400, '问题一。')
  await p.seen('you', (m) => m.text === '问题一。')
  await until(() => ai.got.length === 1)
  p.send({ t: 'text', text: '问题二' })
  await until(() => spoken.some((x) => /新的回答/.test(x)))
  assert.ok(!spoken.some((x) => /半句/.test(x)), spoken.join('|'))
  await idle(p)
  const { patience } = await import('../src/voice/mouth.ts')
  patience.stuck = 300
  tts.mute = 1
  ai.queue.push({ text: '换了一条线。' })
  p.talk(400, '喂')
  await p.seen('me', (m) => /换了一条线/.test(m.text))
  patience.stuck = 8000
  await p.bye()
})

test('没配对的人乱连、连到一半断开、发坏数据，服务器都不会停', async () => {
  const { connect } = await import('node:net')
  const port = Number(new URL(s.url).port)
  const raw = (token: string, after: (c: import('node:net').Socket) => void) =>
    new Promise<void>((ok) => {
      const c = connect(port, '127.0.0.1', () => {
        c.write(`GET /v1/voice?kind=talk HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nAuthorization: Bearer ${token}\r\n\r\n`)
        after(c)
      })
      c.on('error', () => {})
      c.on('close', () => ok())
    })
  await Promise.all(Array.from({ length: 20 }, () => raw('wrong', (c) => c.resetAndDestroy())))
  await Promise.all(Array.from({ length: 5 }, (_, i) => raw('wrong', (c) => setTimeout(() => c.resetAndDestroy(), i * 3))))
  await raw('test-token', (c) => c.once('data', () => c.write(Buffer.from([0xff, 0xff, 0xff, 0xff, 1, 2, 3]))))
  await nap(100)
  assert.ok((await s.state()).items)
})

test('视频：开着摄像头时，每句话带上现在的画面；不进对话；关了就不带', async () => {
  const p = await phone()
  await idle(p)
  p.send({ t: 'video', on: 'camera' })
  p.ws.send(Buffer.concat([Buffer.from([1]), Buffer.from('ffd8ffe000104a464946', 'hex')]))
  ai.queue.push({ text: '是一盆绿萝。' }, { text: '好。' })
  p.talk(400, '这是什么？')
  await until(() => spoken.includes('是一盆绿萝。'))
  const c = ai.got[0].messages.at(-1).content
  assert.deepEqual(c.find((x: any) => x.type === 'image_url').image_url.detail, 'low')
  assert.match(c.find((x: any) => x.type === 'text').text, /这是什么？\n（图片是用户摄像头现在拍到的）/)
  assert.ok(!(await s.state()).items.some((i) => i.files))
  await idle(p)
  p.send({ t: 'video', on: 'off' })
  p.talk(400, '谢谢')
  await until(() => spoken.includes('好。'))
  assert.equal(typeof ai.got[1].messages.at(-1).content, 'string')
  await p.bye()
})

test('听写一时不行就再试一次，还不行说一声；念字的线路断了换一条；断线 10 秒内接着说', async () => {
  const p = await phone()
  await idle(p)
  p.talk(400, 503, 503)
  assert.match((await p.seen('error')).message, /再说一遍/)
  await idle(p)
  tts.bad = 1
  ai.queue.push({ text: '听到了。' })
  p.talk(400, 429, '喂')
  await until(() => spoken.includes('听到了。'))
  await idle(p)
  p.ws.terminate()
  await nap(100)
  const q = await phone()
  await q.seen('state', (m) => m.state === 'listening')
  ai.queue.push({ text: '还在。' })
  q.talk(400, '还在吗？')
  await until(() => spoken.includes('还在。'))
  assert.equal(spoken.filter((x) => x === '我在，你说。').length, 1, '重连不用再打招呼')
  // 另一台设备打进来，这台就让开
  const r = await phone()
  assert.match((await q.seen('end')).reason, /另一台设备/)
  await r.bye()
})

test('吵的地方：很快习惯一直有的声音，人说话还是听得出来；一直说也不会被当成噪音', async () => {
  const { Gate } = await import('../src/voice/sound.ts')
  const g = new Gate()
  const noise = () => -38 + Math.random() * 2
  for (let i = 0; i < 150; i++) g.loud(noise(), false)
  assert.equal(Array.from({ length: 100 }, () => g.loud(noise(), false)).filter(Boolean).length, 0)
  // 说话：每 12 格里有 3 格换气
  const said = Array.from({ length: 1000 }, (_, i) => (i % 12 < 9 ? g.loud(-22, false) : (g.loud(noise(), false), true)))
  assert.ok(said.every(Boolean))
})
