import { spawn } from 'node:child_process'
import { randomBytes, timingSafeEqual } from 'node:crypto'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { findChrome } from '../browser/chrome.ts'
import { FILES, PUBLIC_URL } from '../config.ts'
import { Friendly, hub, publicMade, uid, type StoredMade } from '../hub.ts'
import { L } from '../lang.ts'
import type { FileRef, Made } from '../protocol.ts'
import { setMeta } from '../db.ts'

// 它做好的文件和小工具。文件存在数据目录里，能在 App 里下载；小工具是一个网页，带钥匙的链接打开。
const MOST = 500
const MIME: Record<string, string> = {
  pdf: 'application/pdf',
  docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
  xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  wav: 'audio/wav',
  html: 'text/html; charset=utf-8',
  json: 'application/json; charset=utf-8',
}
/** Windows 和手机都能用的文件名 */
const nameOf = (title: string, ext: string) => (title.replace(/[\\/:*?"<>|\x00-\x1f]/g, ' ').replace(/\s+/g, ' ').trim().replace(/^\.+|[. ]+$/g, '').slice(0, 80) || L('文件', 'File')) + '.' + ext

export const allMade = () => hub.db.made.all().sort((a, b) => b.at - a.at).map(publicMade)
export function madeOf(id: string): StoredMade {
  const m = hub.db.made.get(id)
  if (!m) throw new Friendly(L('没有这个，可能已经删掉了。', 'That isn’t there anymore.'), 'gone', 404)
  return m
}
async function store(data: Buffer, title: string, ext: string): Promise<FileRef> {
  const id = uid('f')
  const f: FileRef = { id, name: nameOf(title, ext), mime: MIME[ext] ?? 'text/plain; charset=utf-8', size: data.length, url: '/v1/files/' + id }
  await writeFile(join(FILES, id), data)
  setMeta('file:' + id, f)
  return f
}
const dropFile = (id: string) => {
  setMeta('file:' + id, undefined)
  void rm(join(FILES, id), { force: true }).catch(() => {})
}

export async function keep(kind: Made['kind'], title: string, ext: string, data: Buffer, note?: string): Promise<StoredMade> {
  if (hub.db.made.all().length >= MOST) throw new Friendly('做过的东西太多了，先在资料库里删掉一些。')
  const id = uid('m')
  const key = kind === 'app' ? randomBytes(24).toString('base64url') : undefined
  return hub.putMade({ id, kind, title, ...(note ? { note } : {}), file: await store(data, title, ext), ...(key ? { key, link: `/a/${id}/${key}` } : {}), at: Date.now() })
}
/** 改一个小工具：链接和里面存的内容都不变 */
export async function change(m: StoredMade, html: string, title = m.title, note = m.note): Promise<StoredMade> {
  const file = await store(Buffer.from(html), title, 'html')
  // 正在存的时候别的设备可能刚写了内容，用最新的那份
  const now = madeOf(m.id)
  dropFile(now.file.id)
  return hub.putMade({ ...now, title, ...(note ? { note } : {}), file, at: Date.now(), turn: (now.turn ?? 0) + 1 })
}
export function drop(id: string) {
  dropFile(madeOf(id).file.id)
  hub.deleteMade(id)
}
export const textOf = async (m: StoredMade) => readFile(join(FILES, m.file.id), 'utf8')

// ---------- PDF ----------
/** 用 Chrome 打印。单独开一个用完就关的，不碰它自己上网用的那个；不连网，网页自己也写明了不许运行脚本 */
export async function pdf(html: string): Promise<Buffer> {
  const exe = findChrome()
  if (!exe) throw new Friendly('服务器上没有 Chrome，做不了 PDF。换成 Word 可以。', 'no_browser')
  const dir = await mkdtemp(join(tmpdir(), 'agent-pdf-'))
  try {
    const [from, to] = [join(dir, 'a.html'), join(dir, 'a.pdf')]
    await writeFile(from, html)
    await new Promise<void>((ok, no) => {
      const p = spawn(exe, ['--headless=new', '--disable-gpu', '--no-first-run', '--disable-extensions', '--disable-background-networking', '--disable-component-update', '--host-resolver-rules=MAP * ~NOTFOUND', `--user-data-dir=${join(dir, 'p')}`, '--no-pdf-header-footer', `--print-to-pdf=${to}`, ...(process.env.BROWSER_NO_SANDBOX === '1' ? ['--no-sandbox'] : []), pathToFileURL(from).href], { stdio: 'ignore', windowsHide: true })
      const late = setTimeout(() => (p.kill(), no(new Friendly('PDF 做了太久，没做出来。再试一次，或者换成 Word。'))), 40_000)
      p.on('error', no).on('exit', () => (clearTimeout(late), ok()))
    })
    return await readFile(to).catch(() => {
      throw new Friendly('PDF 没做出来。再试一次，或者换成 Word。')
    })
  } finally {
    // Windows 上 Chrome 退出后还会占着一会儿
    void rm(dir, { recursive: true, force: true, maxRetries: 8, retryDelay: 500 }).catch(() => {})
  }
}

/** 念好的声音存成 wav，哪里都能放 */
export function wav(pcm: Buffer, rate: number): Buffer {
  const h = Buffer.alloc(44)
  h.write('RIFF', 0)
  h.writeUInt32LE(36 + pcm.length, 4)
  h.write('WAVEfmt ', 8)
  h.writeUInt32LE(16, 16)
  h.writeUInt16LE(1, 20)
  h.writeUInt16LE(1, 22)
  h.writeUInt32LE(rate, 24)
  h.writeUInt32LE(rate * 2, 28)
  h.writeUInt16LE(2, 32)
  h.writeUInt16LE(16, 34)
  h.write('data', 36)
  h.writeUInt32LE(pcm.length, 40)
  return Buffer.concat([h, pcm])
}

// ---------- 小工具 ----------
const same = (a: string, b: string) => a.length === b.length && timingSafeEqual(Buffer.from(a), Buffer.from(b))
/** 钥匙对才给。换到演示模式时，你真的那些照样打得开 */
export function appAt(id: string, key: string): StoredMade | undefined {
  const m = hub.madeAnywhere(id)
  return m?.key && same(key, m.key) ? m : undefined
}
const LIMIT = 600_000
export function saveData(m: StoredMade, b: { set?: unknown; del?: unknown; clear?: unknown; turn?: unknown }): number {
  // 别的设备刚写过：这边还是旧的，写下去会把那边的盖掉
  if (typeof b.turn === 'number' && b.turn !== (m.turn ?? 0)) throw new Friendly(L('别的设备刚改过。', 'Another device just changed it.'), 'stale', 409)
  const data: Record<string, string> = Object.assign(Object.create(null), b.clear === true ? {} : m.data)
  for (const k of Array.isArray(b.del) ? b.del : []) delete data[String(k)]
  for (const [k, v] of Object.entries(b.set && typeof b.set === 'object' ? b.set : {})) data[k.slice(0, 200)] = String(v)
  if (Object.keys(data).length > 2000 || JSON.stringify(data).length > LIMIT) throw new Friendly(L('存的内容太多了，存不下。', 'There’s too much saved in it to add more.'), 'full', 413)
  const turn = (m.turn ?? 0) + 1
  hub.saveMade({ ...m, data: { ...data }, turn })
  return turn
}
export const linkOf = (m: Made) => (m.link ? (PUBLIC_URL || '') + m.link : '')

const json = (v: unknown) => JSON.stringify(v).replace(/</g, '\\u003c').replace(/\u2028|\u2029/g, '')
/**
 * 放在小工具最前面的一小段。里面的网页连不了网，也没有自己的存储，
 * 所以把 localStorage 换成会存到服务器上的：写法和平常一样，几台设备看到的是同一份。
 */
export const inner = (m: StoredMade, html: string) => {
  // 垫在最底下的几条样式，它自己写的都能盖过去：按钮的字不折行，手机上点得准，字不会被系统放大
  const boot = `<style>*{box-sizing:border-box}html{scrollbar-width:thin;-webkit-text-size-adjust:100%}body{font-family:system-ui,-apple-system,"PingFang SC","Microsoft YaHei",sans-serif;line-height:1.5;overflow-wrap:anywhere}button,input,select,textarea{font:inherit}button{white-space:nowrap;flex-shrink:0;touch-action:manipulation}[hidden]{display:none!important}</style><script>(()=>{for(const k of['RTCPeerConnection','webkitRTCPeerConnection','RTCDataChannel','WebTransport','WebSocket','EventSource'])try{delete window[k];Object.defineProperty(window,k,{value:undefined})}catch{}
const d=new Map(Object.entries(${json(m.data ?? {})}));let set={},del=new Set,wipe=false,t;const flush=()=>{t=0;parent.postMessage({app:1,set,del:[...del],clear:wipe},'*');set={};del=new Set;wipe=false};const later=()=>{t||=setTimeout(flush,250)};
const s={getItem:k=>d.has(k=String(k))?d.get(k):null,setItem:(k,v)=>{k=String(k);v=String(v);if(d.get(k)===v)return;d.set(k,v);set[k]=v;del.delete(k);later()},removeItem:k=>{k=String(k);if(d.delete(k)){delete set[k];del.add(k);later()}},clear:()=>{d.clear();set={};del.clear();wipe=true;later()},key:i=>[...d.keys()][i]??null,get length(){return d.size}};
const p=new Proxy(s,{get:(o,k)=>k in o?o[k]:typeof k==='string'&&d.has(k)?d.get(k):undefined,set:(o,k,v)=>(s.setItem(k,v),true),deleteProperty:(o,k)=>(s.removeItem(k),true),ownKeys:()=>[...d.keys()],getOwnPropertyDescriptor:(o,k)=>d.has(k)?{value:d.get(k),enumerable:true,configurable:true}:undefined});
const temp=new Map;for(const[n,v]of[['localStorage',p],['sessionStorage',{getItem:k=>temp.get(String(k))??null,setItem:(k,v)=>void temp.set(String(k),String(v)),removeItem:k=>void temp.delete(String(k)),clear:()=>temp.clear(),key:i=>[...temp.keys()][i]??null,get length(){return temp.size}}]])Object.defineProperty(window,n,{value:v,configurable:true});
addEventListener('pagehide',()=>t&&flush());addEventListener('visibilitychange',()=>document.hidden&&t&&(clearTimeout(t),flush()));
addEventListener('click',e=>{const a=e.target.closest?.('a[href]');if(a&&/^(https?:|mailto:|tel:)/i.test(a.href)){e.preventDefault();parent.postMessage({app:1,open:a.href},'*')}},true)})()</script>`
  // 要排在它自己的脚本前面，又不能挤到 doctype 前面，不然排版会乱
  const at = /<head[^>]*>/i.exec(html) ?? /<html[^>]*>/i.exec(html) ?? /<!doctype[^>]*>/i.exec(html)
  const meta = /<meta[^>]+viewport/i.test(html) ? '' : '<meta name="viewport" content="width=device-width,initial-scale=1">'
  return at ? html.slice(0, at.index + at[0].length) + meta + boot + html.slice(at.index + at[0].length) : `<!doctype html><meta charset="utf-8">${meta}${boot}${html}`
}
/** 里面那层：不能加载、不能请求、不能跳走、不能打开窗口、碰不到这个服务器别的东西。挡不住的只有一样：浏览器会去查一个域名的地址 */
export const INNER_CSP = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; form-action 'none'; base-uri 'none'; frame-ancestors 'self'; webrtc 'block'; sandbox allow-scripts allow-forms allow-modals allow-downloads"
/** 外面那层的脚本：替里面存东西。换了设备或 AI 改过，回来时重新打开 */
export const outer = (turn: number) => {
  const t = L(
    { moved: '别的设备刚改过，已经换成最新的。刚才那一下再做一次', gone: '这个小工具已经删掉了', full: '存的内容太多了，刚才那一下没存上', again: '没连上，正在重新存…', lost: '没存上。看看网络，再改一次', open: '打开这个链接？' },
    { moved: 'Another device just changed this, so it was refreshed. Do that last step again', gone: 'This mini app has been deleted', full: 'Too much is saved here, so that last change wasn’t stored', again: 'Not connected, saving again…', lost: 'Not saved. Check the connection and change it again', open: 'Open this link?' },
  )
  return `let turn=${turn},busy=0,bad=0;const f=document.querySelector('iframe'),n=document.getElementById('n'),at=location.pathname;
const say=t=>{n.textContent=t;n.hidden=!t};
let line=Promise.resolve();
const send=(b,left=6)=>{const s=JSON.stringify({...b,turn});return fetch(at+'/data',{method:'POST',body:s,keepalive:new Blob([s]).size<60000}).then(async r=>{if(r.status===409){say('${t.moved}');setTimeout(()=>say(''),5000);turn=(await(await fetch(at+'/data')).json()).turn;f.src=at+'/page?'+turn;return}if(r.status===404)return say('${t.gone}');if(r.status===413)return say('${t.full}');if(!r.ok)throw 0;turn=(await r.json()).turn;say('')}).catch(async()=>{say('${t.again}');if(!left)return say('${t.lost}');await new Promise(r=>setTimeout(r,2500));return send(b,left-1)})};
addEventListener('message',e=>{if(e.source!==f.contentWindow||!e.data||e.data.app!==1)return;const d=e.data;
if(d.open){let u;try{u=new URL(d.open)}catch{return}if(/^(https?|mailto|tel):$/.test(u.protocol)&&confirm('${t.open}\\n'+u.href.slice(0,300)))window.open(u.href,'_blank','noopener,noreferrer');return}
busy++;line=line.then(()=>send({set:d.set,del:d.del,clear:d.clear})).finally(()=>busy--)});
addEventListener('visibilitychange',async()=>{if(document.hidden||busy)return;const r=await fetch(at+'/data').catch(()=>0);if(!r)return;if(r.status===404)return say('${t.gone}');if(!r.ok||busy)return;const j=await r.json();if(j.turn!==turn){turn=j.turn;f.src=at+'/page?'+turn}})`
}
