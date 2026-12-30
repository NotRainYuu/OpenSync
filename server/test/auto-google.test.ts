import assert from 'node:assert/strict'
import { before, test } from 'node:test'
import { boot, env, fakeAI } from './helpers.ts'

/** 服务器有公网地址时连 Google：真的服务器、假的 AI、假的电脑、假的 Google */
const ai = await fakeAI()
env({ AI_PRESET: 'custom', AI_BASE_URL: ai.url, AI_MODEL: 'fake-1', AI_API_KEY: 'k', PUBLIC_URL: 'https://agent.example.test' })

let s: Awaited<ReturnType<typeof boot>>
let title = ''
let nodes: any[] = []
const did: string[] = []
const page = (t: string, url: string, ...more: any[]) => {
  title = `${t} - Google Chrome`
  nodes = [{ ref: 'e1', role: '网页', name: t, value: url, depth: 0 }, ...more]
}
const win = () => ({ id: 'w1', title, app: 'Google Chrome', exe: 'chrome.exe', active: true })
const ops: Record<string, (a: any) => unknown> = {
  allow: () => ({ allowed: true }),
  windows: () => ({ windows: [win()], idle: 0, locked: false }),
  look: () => ({ window: win(), kind: 'uia', nodes }),
  aim: (a) => ({ node: nodes.find((n) => n.ref === a.ref), window: win(), around: '', real: true, place: title }),
  open: (a) => (did.push('打开 ' + a.url), {}),
  step: (a) => (did.push(`${a.do} ${a.ref}`), {}),
}
before(async () => {
  s = await boot()
  const { WAIT } = await import('../src/tools/pc.ts')
  WAIT.every = 40
  const r = await fetch(`${s.url}/v1/pc/jobs?name=${encodeURIComponent('书房的电脑')}&allow=1`, { headers: { authorization: 'Bearer test-token' } })
  void (async () => {
    let left = ''
    for await (const c of r.body!.pipeThrough(new TextDecoderStream())) {
      const lines = (left + c).split('\n')
      left = lines.pop()!
      for (const l of lines.filter(Boolean)) {
        const j = JSON.parse(l)
        if (!j.cancel) await s.api('POST', '/v1/pc/result', { id: j.id, ok: true, value: (ops[j.op] ?? (() => ({})))(j.args) })
      }
    }
  })().catch(() => {})
  await s.api('POST', '/v1/connectors/pc/connect', { granted: ['read', 'write', 'run'] })
})
const link = async (id: string) => (await s.state()).connectors.find((c) => c.id === id)!

test('Gmail：登记一次自己的应用，条款你来勾，授权页自己弹出来，你点允许就连上；以后日历直接弹授权', async () => {
  const PERSONAL = 'https://console.cloud.google.com/auth/overview/personal'
  const KEY = 'GOCSPX-' + 'a1B2c3D4e5F6g7H8i9J0kLmN'
  const ID = '123-abc.apps.googleusercontent.com'
  assert.match((await link('gmail')).setup!.auto!.join(), /授权页/)
  const real = globalThis.fetch
  globalThis.fetch = (async (u: any, o: any) => {
    const url = String(u)
    if (url.startsWith('https://oauth2.googleapis.com/token')) {
      assert.equal(new URLSearchParams(o.body).get('client_secret'), KEY)
      return Response.json({ access_token: 'at', refresh_token: 'rt', expires_in: 3600 })
    }
    if (url.includes('googleapis.com')) return Response.json(url.includes('userinfo') ? { email: 'yu@gmail.com' } : {})
    return real(u, o)
  }) as typeof fetch
  try {
    page('个人模式', PERSONAL, { ref: 'e2', role: '单选', name: 'Web 应用', depth: 1 }, { ref: 'e3', role: '复选框', name: '我同意服务条款', depth: 1 }, { ref: 'e6', role: '按钮', name: '继续', depth: 1 })
    let brief = ''
    ai.queue.push(
      (b) => ((brief = b.messages.at(-1).content), { calls: [['pc_look', {}], ['pc_act', { goal: '登记', steps: [{ do: 'click', ref: 'e2' }] }]] }),
      // 它自己去勾条款：程序不让
      { calls: [['pc_act', { goal: '登记', steps: [{ do: 'click', ref: 'e3' }] }]] },
      (b) => (assert.match(b.messages.at(-1).content, /只能用户自己同意/), { text: '勾上条款，再点继续。', calls: [['pc_wait', { what: '勾条款，点继续', until: '客户端密钥' }]] }),
      (b) => {
        assert.match(b.messages.at(-1).content, /〔密钥1〕/)
        return { calls: [['connect_finish', { service: 'gmail', fields: [{ id: 'clientId', value: ID }, { id: 'clientSecret', value: '〔密钥1〕' }] }]] }
      },
      { text: '在打开的页面点「允许」就好。' },
    )
    assert.deepEqual(await s.api('POST', '/v1/connectors/gmail/connect', { auto: true, granted: ['read', 'write'] }), { ok: true, status: 'connecting' })
    await s.until((x) => x.run.state === 'tool' && did.includes('click e2'))
    await new Promise((r) => setTimeout(r, 200))
    assert.ok(brief.includes(PERSONAL) && /不要替用户勾/.test(brief) && brief.includes('https://agent.example.test/oauth/callback') && /围栏让填/.test(brief), brief)
    assert.ok(!did.includes('click e3') && !did.some((x) => x.startsWith('打开')))
    // 你勾好、点了继续：同一页上弹出来一个小窗口
    nodes = [...nodes, { ref: 'e10', role: '文字', name: '客户端 ID', depth: 1 }, { ref: 'e11', role: '文字', name: ID, depth: 1 }, { ref: 'e12', role: '文字', name: '客户端密钥', depth: 1 }, { ref: 'e13', role: '文字', name: KEY, depth: 1 }]
    await s.until((x) => x.run.state === 'idle' && !ai.queue.length)
    const url = new URL(did.find((x) => x.startsWith('打开'))!.slice(3))
    assert.equal(url.origin + url.pathname, 'https://accounts.google.com/o/oauth2/v2/auth')
    assert.deepEqual([url.searchParams.get('client_id'), url.searchParams.get('redirect_uri')], [ID, 'https://agent.example.test/oauth/callback'])
    assert.ok(!url.href.includes(KEY) && !JSON.stringify(ai.got).includes(KEY), 'AI 没见过密钥')
    assert.equal((await link('gmail')).status, 'connecting', '等你点允许')
    const back = await real(`${s.url}/oauth/callback?state=${url.searchParams.get('state')}&code=c`)
    assert.equal(back.status, 200)
    const g = await link('gmail')
    assert.deepEqual([g.status, g.account, g.linking, g.setup], ['on', 'yu@gmail.com', undefined, undefined])
    // 登记过了：别的 Google 服务不用再弄，点连接直接就是授权页
    const cal = await link('googlecalendar')
    assert.equal(cal.setup, undefined)
    const r: any = await s.api('POST', '/v1/connectors/googlecalendar/connect', { granted: ['read'] })
    assert.equal(new URL(r.authUrl).searchParams.get('client_id'), ID)
    await s.api('POST', '/v1/connectors/googlecalendar/cancel')
  } finally {
    globalThis.fetch = real
  }
})
