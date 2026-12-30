import { hub } from '../hub.ts'
import type { LinkItem } from '../protocol.ts'
import { decodeHtml, fetchPublic } from '../util.ts'
import { keepShot } from './shots.ts'

/** 推荐的视频、店、酒店：给每一个找一张封面。只打开查到过的网址，图存到自己这里，客户端不用去连别人的网站 */

/** 测试时换掉 */
export const net = { get: fetchPublic, wait: 5000 }
const MAX = 1_500_000

/** 一张图先要像图，才存 */
export function mimeOf(b: Buffer): string {
  if (b.length < 200) return ''
  if (b[0] === 0xff && b[1] === 0xd8) return 'image/jpeg'
  if (b.subarray(0, 4).toString('latin1') === '\x89PNG') return 'image/png'
  if (b.subarray(0, 4).toString('latin1') === 'RIFF' && b.subarray(8, 12).toString('latin1') === 'WEBP') return 'image/webp'
  return ''
}

/** 从文件头读出宽和高。很小的文件也能写着几万像素宽，客户端一解开就占满内存 */
export function sizeOf(b: Buffer): [number, number] {
  try {
    const kind = mimeOf(b)
    if (kind === 'image/png') return [b.readUInt32BE(16), b.readUInt32BE(20)]
    if (kind === 'image/webp') {
      const k = b.subarray(12, 16).toString('latin1')
      if (k === 'VP8X') return [b.readUIntLE(24, 3) + 1, b.readUIntLE(27, 3) + 1]
      if (k === 'VP8L') return [(b.readUInt32LE(21) & 0x3fff) + 1, ((b.readUInt32LE(21) >>> 14) & 0x3fff) + 1]
      if (k === 'VP8 ') return [b.readUInt16LE(26) & 0x3fff, b.readUInt16LE(28) & 0x3fff]
    }
    if (kind === 'image/jpeg')
      for (let i = 2; i + 9 < b.length; ) {
        if (b[i] !== 0xff) break
        const m = b[i + 1]!
        if (m === 0xff) i++
        else if (m >= 0xc0 && m <= 0xcf && m !== 0xc4 && m !== 0xc8 && m !== 0xcc) return [b.readUInt16BE(i + 7), b.readUInt16BE(i + 5)]
        else i += 2 + b.readUInt16BE(i + 2)
      }
  } catch {}
  return [0, 0]
}
const fits = (b: Buffer) => {
  const [w, h] = sizeOf(b)
  return w > 0 && h > 0 && w <= 4096 && h <= 4096 && w * h <= 12_000_000
}

export function videoId(address: string): string {
  try {
    const u = new URL(address)
    const host = u.hostname.replace(/^(www|m|music)\./, '')
    const id = host === 'youtu.be' ? u.pathname.slice(1) : host === 'youtube.com' ? (u.searchParams.get('v') ?? /^\/(?:shorts|live|embed)\/([^/]+)/.exec(u.pathname)?.[1] ?? '') : ''
    return /^[\w-]{11}$/.test(id) ? id : ''
  } catch {
    return ''
  }
}

/** 网页自己写明的封面 */
export function coverOf(html: string, base: string): string {
  const found = new Map<string, string>()
  for (const [tag] of html.slice(0, 600_000).matchAll(/<meta\s[^>]{1,2000}>/gi)) {
    const at = (name: string) => new RegExp(`\\s${name}\\s*=\\s*(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`, 'i').exec(tag)
    const name = at('property') ?? at('name') ?? at('itemprop')
    const content = at('content')
    if (name && content) found.set((name[1] ?? name[2] ?? name[3]!).toLowerCase(), decodeHtml(content[1] ?? content[2] ?? content[3]!))
  }
  for (const k of ['og:image:secure_url', 'og:image', 'og:image:url', 'twitter:image', 'twitter:image:src', 'image']) {
    const v = found.get(k)?.trim()
    if (!v) continue
    try {
      const u = new URL(v, base)
      if (/^https?:$/.test(u.protocol) && !/\.svg($|\?)/i.test(u.href)) return u.href
    } catch {}
  }
  return ''
}

/** 找到就存好，返回自己这里的地址；没有就是空的 */
export async function cover(url: string, signal: AbortSignal): Promise<string> {
  const id = videoId(url)
  let from = id ? `https://i.ytimg.com/vi/${id}/hqdefault.jpg` : ''
  if (!from) {
    const p = await net.get(url, signal, 800_000)
    if (p.status >= 400 || !/html/i.test(p.type)) return ''
    from = coverOf(p.body.toString('utf8'), p.url)
  }
  if (!from) return ''
  const p = await net.get(from, signal, MAX + 1)
  const mime = p.status < 400 && p.body.length <= MAX && fits(p.body) ? mimeOf(p.body) : ''
  return mime ? keepShot(p.body, 'cover', mime) : ''
}

/** 等一小会儿图；来晚的之后再补到卡片上 */
export async function covers(items: LinkItem[], may: (url: string) => boolean, signal: AbortSignal): Promise<(itemId: string) => void> {
  const over = AbortSignal.any([signal, AbortSignal.timeout(net.wait * 3)])
  let shown = ''
  const jobs = items.map(async (i) => {
    if (!may(i.url)) return
    const image = await cover(i.url, over).catch(() => '')
    if (!image) return
    i.image = image
    if (shown) hub.patchCard(shown, 'links', { items: items.map((x) => ({ ...x })) })
  })
  let timer: NodeJS.Timeout | undefined
  await Promise.race([Promise.all(jobs), new Promise((r) => (timer = setTimeout(r, net.wait)))])
  clearTimeout(timer)
  return (id) => void (shown = id)
}
