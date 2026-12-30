import assert from 'node:assert/strict'
import { test } from 'node:test'
import { ai, open, page, s, skip } from './browser-kit.ts'
const { dropPass, grantPass, real } = await import('../src/agent/pass.ts')

/** 用真的 Chrome 看：密码在网页上不管怎么排，AI 都只看到代号 */
const SHAPES: [string, string][] = [
  ['一段', '<strong><div dir="ltr">abcd efgh ijkl mnop</div></strong>'],
  ['四格', '<div><span>abcd</span><span>&nbsp;</span><span>efgh</span><span>&nbsp;</span><span>ijkl</span><span>&nbsp;</span><span>mnop</span></div>'],
  ['一个字母一格', `<div dir="ltr">${[...'abcd efgh ijkl mnop'].map((c) => `<span>${c === ' ' ? '&nbsp;' : c}</span>`).join('')}</div>`],
  ['两行', '<div>abcd efgh</div><div>ijkl mnop</div>'],
  ['四行', '<div>abcd</div><div>efgh</div><div>ijkl</div><div>mnop</div>'],
  ['和说明在一起', '<div><span>您的设备专用密码：</span> <b>abcd efgh ijkl mnop</b></div>'],
  ['夹在英文里', '<p>Your app password abcd efgh ijkl mnop How to use it</p>'],
  ['在按钮里', '<button>abcd efgh ijkl mnop</button>'],
  ['在格子里', '<input readonly value="abcd efgh ijkl mnop" aria-label="结果">'],
]
for (const [name, body] of SHAPES)
  test(`${name}的密码：换成代号，也不拍下来`, { skip }, async () => {
    grantPass({ id: 'gmail', granted: [], pages: [], keys: [], until: Date.now() + 60_000, got: new Map() })
    page('/key', `<h1>应用专用密码</h1>${body}<p>this page will help you with your apps</p>`)
    ai.queue.push(open('/key'), { calls: [['browser_read', {}]] }, { calls: [['browser_read', { find: 'efgh abcd 密码' }]] }, { text: '好' })
    await s.say('看看')
    const st = await s.until((x) => x.run.state === 'idle' && !ai.queue.length && x)
    const all = JSON.stringify(ai.got.map((g) => g.messages.filter((m: any) => m.role === 'tool')))
    assert.ok(all.includes('〔密钥1〕'), all)
    assert.equal(real('〔密钥1〕'), 'abcdefghijklmnop')
    assert.ok(!/abcd|efgh|mnop|a b c d/.test(all), all)
    assert.ok(all.includes('this page will help you'))
    assert.equal((st.items.findLast((i) => i.card?.type === 'browser')!.card as any).shot, undefined)
    dropPass()
    // 连好以后页面还开着：照样看不到
    ai.got.length = 0
    ai.queue.push({ calls: [['browser_read', {}]] }, { text: '好' })
    await s.say('再看看')
    await s.until((x) => x.run.state === 'idle' && !ai.queue.length && x)
    const later = ai.got.at(-1).messages.at(-1).content as string
    assert.match(later, /已隐藏/)
    assert.ok(!/abcd|efgh|mnop|a b c d/.test(later), later)
  })
