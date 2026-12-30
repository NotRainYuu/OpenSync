import assert from 'node:assert/strict'
import { before, test } from 'node:test'
import { ai, act, at, browser, input, OK, open, page, ref, result, s, skip, spot } from './browser-kit.ts'

/** 你接管以后，像真的浏览器那样点 */
const b = browser as any
const ev = async (x: string) => (await b.chrome.send('Runtime.evaluate', { expression: x, returnByValue: true }, b.tab.session)).result.value
const till = async (x: string, want: unknown) => {
  let now: unknown
  for (const end = Date.now() + 4000; Date.now() < end; await new Promise((r) => setTimeout(r, 50))) if ((now = await ev(x)) === want) return
  assert.equal(now, want, x)
}
let n = 0
const take = async (p: string) => {
  await s.api('POST', '/v1/browser/control', { to: 'user', w: 1100, h: 700, dpr: 1 })
  await input([{ t: 'goto', url: at(`${p}?n=${++n}`) }])
  await till('location.search + document.readyState', `?n=${n}complete`)
  // 刚打开、还没画出来时，Chrome 不理会点击。人没有这么快
  await new Promise((r) => setTimeout(r, 400))
}

before(() => {
  page('/in', '<select id=i><option>里面一<option>里面二</select>')
  page(
    '/tools',
    `<style>.m{position:relative;display:inline-block;padding:8px}.m div{display:none;position:absolute;top:100%}.m:hover div{display:block}</style>
    <p><select id=a style="width:120px"><option>曼谷<option>清迈<option>普吉岛</select> <select id=many multiple><option>一<option>二</select></p>
    <p><label>出发日期 <input type=date id=d></label> <label>名字 <input id=q></label></p>
    <p id=w onclick="this.dataset.c=(+this.dataset.c||0)+1" ondblclick="this.dataset.d=(+this.dataset.d||0)+1">hello world</p>
    <div class=m>菜单<div id=mm>藏着的</div></div>
    <p><iframe src=/in width=300 height=200></iframe></p>
    <script>window.log=[];for(const e of ['input','change'])document.addEventListener(e,x=>log.push(e+':'+x.target.id+'='+x.target.value))</script>`,
  )
})

test('下拉框：选项画在网页里，看得见、点得到，选完样子还原；嵌在里面的网页也一样', { skip }, async () => {
  await take('/tools')
  const a = await spot('#a')
  const was = await ev('getComputedStyle(a).appearance + a.offsetWidth')
  await input([{ t: 'click', ...a }])
  await till('a.matches(":open") && getComputedStyle(a).appearance', 'base-select')
  assert.equal(await ev('a.offsetWidth'), 120)
  const o = await spot('#a option:nth-child(2)')
  assert.ok(o.y > a.y + 10, '选项在下面')
  await input([{ t: 'click', ...o }])
  await till('a.value', '清迈')
  assert.deepEqual(await ev('log'), ['input:a=清迈', 'change:a=清迈'])
  await till('getComputedStyle(a).appearance + a.offsetWidth', was)
  // 点开又点别处，也还原
  await input([{ t: 'click', ...a }])
  await till('a.matches(":open")', true)
  await input([{ t: 'click', x: 1000, y: 650 }])
  await till('getComputedStyle(a).appearance + a.offsetWidth', was)
  assert.equal(await ev('a.value'), '清迈')
  // 能多选的本来就看得见
  await input([{ t: 'click', ...(await spot('#many option')) }])
  await till('many.selectedOptions.length', 1)
  const f = await ev('(()=>{const f=document.querySelector("iframe").getBoundingClientRect(),i=document.querySelector("iframe").contentDocument.querySelector("#i").getBoundingClientRect();return {x:f.x+i.x+i.width/2,y:f.y+i.y+i.height/2}})()')
  await input([{ t: 'click', ...f }])
  await till('document.querySelector("iframe").contentDocument.querySelector("#i").matches(":open")', true)
  await input([{ t: 'key', k: 'ArrowDown' }, { t: 'key', k: 'Enter' }])
  await till('document.querySelector("iframe").contentDocument.querySelector("#i").value', '里面二')
})

test('悬停的菜单会展开；双击选中一个词；复制的字交给你；不认识的键跳过', { skip }, async () => {
  await take('/tools')
  await input([{ t: 'move', ...(await spot('.m')) }])
  await till('getComputedStyle(mm).display', 'block')
  const w = await ev('(()=>{const r=w.getBoundingClientRect();return {x:r.x+10,y:r.y+r.height/2}})()')
  await input([{ t: 'click', ...w }])
  await input([{ t: 'click', ...w, n: 2 }, { t: 'key', k: 'F13' }])
  await till('w.dataset.c + w.dataset.d + getSelection().toString().trim()', '21hello')
  assert.equal((await input([{ t: 'key', k: 'c', mods: 2 }])).copied.trim(), 'hello')
  await input([{ t: 'click', ...(await spot('#q')) }, { t: 'text', s: '小满' }, { t: 'key', k: 'F13' }, { t: 'key', k: 'a' }])
  await till('q.value', '小满a')
  await input([{ t: 'key', k: 'a', mods: 2 }])
  assert.equal((await input([{ t: 'key', k: 'x', mods: 2 }])).copied, '小满a')
  await till('q.value', '')
  // 按着拖才是拖
  await input([{ t: 'down', ...w }, { t: 'move', x: w.x + 60, y: w.y }, { t: 'up', x: w.x + 60, y: w.y }])
  await till('getSelection().toString().length > 3', true)
})

test('日期：手机上打字就行，写法不一样也认得；AI 也会填', { skip }, async () => {
  await take('/tools')
  const d = await ev('(()=>{const r=d.getBoundingClientRect();return {x:r.x+15,y:r.y+r.height/2}})()')
  await input([{ t: 'click', ...d }])
  await till('document.activeElement.id', 'd')
  await input([{ t: 'fill', s: '2026/1' }])
  await input([{ t: 'fill', s: '2026年12月3日', go: true }])
  await till('d.value', '2026-12-03')
  await till('document.activeElement.id', 'q')
  assert.deepEqual(await ev('log'), ['input:d=2026-12-03', 'change:d=2026-12-03'])
  await s.api('POST', '/v1/browser/control', { to: 'agent' })
  ai.queue.push(open('/tools', '订票'), act(() => [{ do: 'type', ref: ref('出发日期'), text: '2027-01-02' }]), OK)
  await s.say(`打开 ${at('/tools')}`)
  await s.until((x) => x.items.at(-1)?.text === '好了。', 15_000)
  assert.match(ai.got.at(-2).messages.at(-1).content, /出发日期（写成 2026-12-31）/)
  assert.equal(await ev('d.value'), '2027-01-02')
  assert.match(result(), /2027-01-02/)
})
