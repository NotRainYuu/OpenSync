import { lang } from '../lang.ts'

/** 念出来之前和听完之后，对文字做的事 */

const LINK = { zh: '链接', en: 'the link', th: 'ลิงก์', ja: 'リンク' }
/** 念出来的话里不能有符号和网址 */
export function speakable(s: string): string {
  const link = LINK[langOf(s.replace(/https?:\S+/g, ''))]
  return s
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/https?:\/\/[^\s，。）)]+/g, link)
    .replace(/^\s*(?:[-*•]|\d+[.)、])\s+/gm, '')
    .replace(/^#+\s*/gm, '')
    .replace(/[*_`~|<>]{1,3}/g, '')
    .replace(/[\p{Extended_Pictographic}\u200d\ufe0f]/gu, '')
    .replace(/[ \t]+/g, ' ')
    .trim()
}

/** 可以先念的有多长。第一段短一点就念，开口快；后面的等一句说完整 */
export function ready(buf: string, first: boolean): number {
  let cut = 0
  for (const m of buf.matchAll(/[。！？!?；;…\n]+["'”’」）)]*|\.(?=\s)/g)) cut = m.index + m[0].length
  if (cut) return cut
  if (first || buf.length > 60) for (const m of buf.matchAll(/[，、：]|[,:](?=\s)/g)) if (m.index >= 4) cut = m.index + 1
  return cut
}

/** 念起来有多长：一个汉字算 1，字母和数字算得少 */
export const weight = (s: string) => [...s].reduce((n, c) => n + (/[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af]/.test(c) ? 1 : /[\p{L}\p{N}]/u.test(c) ? 0.33 : /[。！？!?，,；;：:]/.test(c) ? 0.8 : 0.1), 0)

/** 念到这么长时，念到了哪个字 */
export function upTo(s: string, w: number): string {
  let i = 0
  for (const c of s) {
    w -= weight(c)
    if (w < 0) break
    i += c.length
  }
  return s.slice(0, i)
}

const plain = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')
/** 听到的是不是它自己刚说的：喇叭的声音又进了麦克风 */
export function echoes(heard: string, said: string): boolean {
  const [a, b] = [plain(heard), plain(said)]
  if (a.length < 4) return false
  if (b.includes(a)) return true
  const pairs = [...a].slice(1).map((c, i) => a[i] + c)
  return pairs.filter((p) => b.includes(p)).length / pairs.length >= 0.75
}

/** 「嗯」「对」这种是在听，不是要插话 */
export const nodding = (s: string) => /^(嗯+|啊|哦+|噢|呃|唔|对+|是的?|好的?|行|嗯哼|m+|mm-?hmm|uh[- ]?huh|hmm+|um+|uh+|yeah|yep|right|ok(ay)?|ครับ|ค่ะ|อืม)$/i.test(s.replace(/[\s，。,.!！~～]/g, ''))

/** 听着还没说完，多等一会儿 */
export const unfinished = (s: string) =>
  /[，、,：:]$|(然后|还有|就是|那个|这个|因为|所以|但是|不过|如果|比如|帮我|我想|和|跟|把|给|在|的话|嗯|呃)[。.…]*$|\b(and|but|so|or|the|a|to|for|with|um|uh|because|if|my|at|in|of)[.…]*$/i.test(s.trim())

/** 只是让它别说了 */
export const hush = (s: string) => /^(停|停下|停一下|停下来|别说了|别念了|不用说了|够了|好了好了|安静|stop|stop it|be quiet|shut up|enough)$/i.test(s.replace(/[。.!！，,]/g, '').trim())

/** 用户现在说的是哪种话，看不出来就是界面的语言。只用来挑程序自己说的那几句 */
export type Lang = 'zh' | 'en' | 'th' | 'ja'
export const langOf = (s: string): Lang => (/[\u3040-\u30ff]/.test(s) ? 'ja' : /[\u4e00-\u9fff]/.test(s) ? 'zh' : /[\u0e00-\u0e7f]/.test(s) ? 'th' : /[a-z]{3}/i.test(s) ? 'en' : lang())
