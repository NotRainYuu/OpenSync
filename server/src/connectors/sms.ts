import { randomBytes, timingSafeEqual } from 'node:crypto'
import { received } from '../agent/codes.ts'
import { onSms } from '../agent/hooks.ts'
import { getSecret, setSecret } from '../db.ts'
import { HOUR, MIN } from '../util.ts'
import { L } from '../lang.ts'

/** iPhone 上的短信验证码：「快捷指令」里的一个自动化把它发到这里来。这个地址只能送短信进来，别的什么都做不了 */
const KEY = 'sms:key'
const key = () => {
  let k = getSecret<string>(KEY)
  if (!k) setSecret(KEY, (k = randomBytes(24).toString('base64url')))
  return k
}
export const forgetSms = () => setSecret(KEY, undefined)

/** 教你怎么设的那个网页，只开一小时。上面有钥匙，所以不能一直能打开 */
let guide: { code: string; until: number } | undefined
export function smsGuide(): string {
  guide = { code: randomBytes(12).toString('base64url'), until: Date.now() + HOUR }
  return '/sms/how/' + guide.code
}
export const smsAddress = (code: string): string | undefined => (guide && guide.code === code && guide.until > Date.now() ? '/sms/' + key() : undefined)

const same = (a: string, b: string) => {
  const [x, y] = [Buffer.from(a), Buffer.from(b)]
  return x.length === y.length && timingSafeEqual(x, y)
}
let recent: number[] = []
/** 收到一条。钥匙不对返回假 */
export function smsTake(k: string, raw: string, type: string): boolean {
  const mine = getSecret<string>(KEY)
  if (!mine || !same(k, mine)) return false
  recent = recent.filter((t) => Date.now() - t < MIN)
  if (recent.push(Date.now()) > 30) return true
  let text = raw
  let from = ''
  try {
    if (/json/i.test(type) || /^\s*\{/.test(raw)) {
      const j = JSON.parse(raw)
      text = String(j.text ?? Object.values(j).find((v) => typeof v === 'string') ?? '')
      from = String(j.from ?? '')
    } else if (/form-urlencoded/i.test(type)) {
      const q = new URLSearchParams(raw)
      text = q.get('text') ?? [...q.values()][0] ?? ''
    } else if (/multipart/i.test(type)) text = /\r\n\r\n([\s\S]*?)\r\n--/.exec(raw)?.[1] ?? ''
  } catch {}
  received(L('短信', 'Text message'), from.slice(0, 60), text.slice(0, 2000))
  for (const f of onSms) f()
  return true
}
