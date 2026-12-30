import { getMeta, setMeta } from '../db.ts'
import { hub, uid } from '../hub.ts'
import { L, lang } from '../lang.ts'
import { dateText } from '../util.ts'
import { onEnd } from './hooks.ts'
import { secretish } from './secret.ts'

/**
 * 你随口说出来的邮箱和电话，它有时忙着办事忘了记。
 * 这里不问 AI：一轮结束时看一眼你说过的话，明说是「我的」、它又没记的，补上。
 */
const WHICH = '(?:常用|工作|个人|私人|公司|学校|备用|主要?|另一个|新)?的?'
const IS = '\\s*(?:就?是|为|[:：=]|\\bis\\b)?\\s*'
const MAIL = '([\\w.+-]+@[\\w-]+(?:\\.[\\w-]+)+)'
const PHONE = '(\\+?\\d[\\d\\s()-]{6,16}\\d)(?![\\d@.])'
/** 「帮我邮件 boss@…」「告诉我电话 081…是谁的」说的是别人的 */
const MINE = '(?:我的|(?<!帮|替|告诉|教)我)'
const FINDS: [RegExp, string][] = [
  [new RegExp(`${MINE}\\s*(${WHICH}\\s*(?:邮箱|邮件|电邮|gmail|e-?mail)(?:地址)?)${IS}${MAIL}`, 'giu'), '邮箱'],
  [new RegExp(`我的\\s*()${MAIL}`, 'giu'), '邮箱'],
  [new RegExp(`\\bmy\\s+((?:work|personal|main|school|other|new)?\\s*(?:e-?mail|gmail)(?:\\s+address)?)${IS}${MAIL}`, 'giu'), '邮箱'],
  [new RegExp(`${MINE}\\s*(${WHICH}\\s*(?:手机号码?|电话号码?|手机|电话|号码))${IS}${PHONE}`, 'giu'), '电话'],
  [new RegExp(`\\bmy\\s+((?:work|personal|main|other|new|home)?\\s*(?:(?:phone|mobile|cell(?:\\s*phone)?)(?:\\s+number)?|number))${IS}${PHONE}`, 'giu'), '电话'],
  [new RegExp(`\\bmy\\s+()${MAIL}`, 'giu'), '邮箱'],
]
/** 哪一个：两种语言的说法对着写，记的时候用现在的语言 */
const KINDS: [RegExp, zh: string, en: string][] = [
  [/^常用|^main/i, '常用', 'main '], [/^工作|^work/i, '工作', 'work '], [/^个人|^personal/i, '个人', 'personal '], [/^私人/, '私人', 'personal '], [/^公司/, '公司', 'work '],
  [/^学校|^school/i, '学校', 'school '], [/^备用/, '备用', 'backup '], [/^主要/, '主要', 'main '], [/^主/, '主', 'main '], [/^另一个|^other/i, '另一个', 'other '],
]
const bare = (s: string) => (s.includes('@') ? s.toLowerCase() : s.replace(/\D/g, '').slice(-8))
const has = (text: string, value: string) => (value.includes('@') ? text.toLowerCase().includes(value.toLowerCase()) : text.replace(/[\s()+-]/g, '').includes(bare(value)))

export function mentioned(text: string): { label: string; value: string }[] {
  const out: { label: string; value: string }[] = []
  for (const [re, plain] of FINDS)
    for (const m of text.matchAll(re)) {
      const value = m[2]!.trim()
      const [before, after] = [text.slice(0, m.index), text.slice(m.index + m[0].length, m.index + m[0].length + 14)]
      // 说错了改口的、不用了的；替别人翻译、回信时引用的
      if (/不对|不是|错了|不用了|作废|以前|旧的|no longer|wrong|not anymore|isn['’]?t right|outdated|used to be/i.test(after) || /翻译|回复|回(一下)?(这|他|她|信)|这[封段句]|转发|改写|润色|写一?封|translate|reply|rewrite|proofread|polish|\bforward\b|\b(write|draft) (an?|the|this|him|her|them)\b|["“「『\n]/i.test(before)) continue
      // 八位的多半是日期或别的编号
      if (secretish(value) || (!value.includes('@') && value.replace(/\D/g, '').length < 9) || out.some((x) => bare(x.value) === bare(value))) continue
      const said = m[1]!.trim()
      const kind = KINDS.find(([re]) => re.test(said))
      // 中文界面里，用英文说的不写是哪一个，和以前一样
      out.push({ label: lang() === 'en' ? (kind?.[2] ?? '') + (plain === '邮箱' ? 'email' : 'phone number') : (kind && !/^[a-z]/i.test(said) ? kind[1] : '') + plain, value })
    }
  return out
}

/** 补上的写成这样，以后它自己记了更完整的，就换掉这一条 */
const written = (label: string, value: string) => L(`用户的${label}：${value}`, `User’s ${label}: ${value}`)
/** 记的时候和现在可能不是同一种语言，两种都认 */
const OWN = /^(?:用户的.{0,4}(?:邮箱|电话)：|User’s (?:\w+ )?(?:email|phone number): )(\S.*)$/
export const madeByMe = (text: string) =>
  /^(我|用户)?的?.{0,4}(邮箱|电话|手机|e-?mail|phone)|^(the )?(my |user['’]?s? )?(\w+ )?(e-?mail|phone|mobile|cell|number)\b/i.test(text) ? hub.db.memories.all().find((m) => { const v = OWN.exec(m.text)?.[1]; return !!v && has(text, v) })?.id : undefined

export function catchFacts() {
  if (hub.demo) return
  const key = 'facts:' + hub.space
  const seen = getMeta<string[]>(key, [])
  const more: string[] = []
  const gone = getMeta<{ text: string }[]>('gone:' + hub.space, [])
  for (const { msg: m, tainted } of hub.db.messages.all()) {
    if (m.role !== 'user' || m.hidden || tainted) continue
    for (const { label, value } of mentioned(m.content.replace(/^\[[^\]]*\]/, '').trim())) {
      const id = bare(value)
      // 一个只看一次：你后来换掉、删掉的，不会又写回来
      if (seen.includes(id) || more.includes(id)) continue
      more.push(id)
      if ([...hub.db.memories.all(), ...gone].some((x) => has(x.text, value))) continue
      hub.putMemory({ id: uid('n'), text: written(label, value), from: L(`你在 ${dateText(Date.now())}说的`, `You said this on ${dateText(Date.now())}`), at: Date.now() }, true)
      hub.log({ kind: 'write', title: L(`记住了你的${label}`, `Remembered your ${label}`) })
    }
  }
  if (more.length) setMeta(key, [...seen, ...more].slice(-200))
}
onEnd.push((why) => {
  if (why !== 'halt') catchFacts()
})
