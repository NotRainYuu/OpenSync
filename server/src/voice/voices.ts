import { ai } from '../ai/index.ts'
import { t, type ToolDef } from '../agent/tool.ts'
import { tokenKey } from '../connectors/oauth.ts'
import { getSecret } from '../db.ts'
import { Friendly, hub } from '../hub.ts'
import type { Prefs, Voice, Voices } from '../protocol.ts'
import { Shape } from './shape.ts'
import { langOf, type Lang } from './words.ts'
import { L, lang } from '../lang.ts'

/** 它用什么声音说话：DeepSeek 的两个、你在 ElevenLabs 上的，再加上快慢和高低 */

const DEEPSEEK = process.env.DEEPSEEK_TOOLS_URL || 'https://api.deepseek.com/v1/tools'
const ELEVEN = process.env.ELEVENLABS_URL || 'https://api.elevenlabs.io'
export const MODEL = 'eleven_flash_v2_5'
export const SPEED = [0.7, 1.4] as const
export const PITCH = [-5, 5] as const
const BASE = ['stella', 'tide']
const woman = () => L('女声', 'Female voice')
const man = () => L('男声', 'Male voice')
const styles = (): Voices['styles'] => [
  { name: L('自然', 'Natural'), speed: 1, pitch: 0 },
  { name: L('温和', 'Gentle'), speed: 0.92, pitch: -1 },
  { name: L('活泼', 'Lively'), speed: 1.1, pitch: 1.5 },
  { name: L('沉稳', 'Calm'), speed: 0.92, pitch: -2.5 },
  { name: L('少年感', 'Youthful'), speed: 1.05, pitch: 3 },
]
export const elevenKey = () => (hub.isOn('elevenlabs') ? (getSecret<{ key: string }>(tokenKey('elevenlabs'))?.key ?? '') : '')
const isEleven = (v: string) => /^el:[A-Za-z0-9]{8,40}$/.test(v)
export const okVoice = (v: unknown): v is string => typeof v === 'string' && (BASE.includes(v) || isEleven(v))
const between = (v: number, [lo, hi]: readonly [number, number]) => Math.max(lo, Math.min(hi, v))

/** 你选的声音现在用不了的，先用原来的女声。ElevenLabs 这个模型不会泰语 */
export function voiceFor(text = '', p: Pick<Prefs, 'voice'> = hub.prefs): string {
  if (!isEleven(p.voice)) return BASE.includes(p.voice) ? p.voice : 'stella'
  return elevenKey() && langOf(text) !== 'th' ? p.voice : 'stella'
}
/** ElevenLabs 自己能调快慢，念得更自然；它调不到的再由这边补 */
export function pace(voice: string, speed: number): { native: number; rest: number } {
  const native = isEleven(voice) ? between(speed, [0.7, 1.2]) : 1
  return { native, rest: speed / native }
}

async function eleven<T>(key: string, path: string, body?: unknown): Promise<T> {
  const r = await fetch(ELEVEN + path, {
    method: body ? 'POST' : 'GET',
    headers: { 'xi-api-key': key, ...(body ? { 'content-type': 'application/json' } : {}) },
    ...(body ? { body: JSON.stringify(body) } : {}),
    signal: AbortSignal.timeout(20_000),
  }).catch(() => {
    throw new Friendly(L('连不上 ElevenLabs，过一会儿再试。', 'ElevenLabs cannot be reached. Try again in a moment.'))
  })
  if (r.ok) return (body ? Buffer.from(await r.arrayBuffer()) : await r.json()) as T
  await r.body?.cancel()
  throw new Friendly(r.status === 401 ? L('ElevenLabs 没有接受这个密钥。看看有没有复制全，有没有给它声音和念字的权限。', 'ElevenLabs did not accept this API key. Check that you copied all of it, and that it may use voices and text to speech.') : r.status === 402 || r.status === 403 ? L('这个声音要 ElevenLabs 的付费账号才能用。', 'This voice needs a paid ElevenLabs account.') : r.status === 429 ? L('ElevenLabs 说请求太多，或者额度用完了。', 'ElevenLabs says there were too many requests, or the credit has run out.') : L(`ElevenLabs 返回 ${r.status}。`, `ElevenLabs answered ${r.status}.`), 'key')
}
interface Raw {
  voices?: { voice_id: string; name?: string; category?: string; labels?: Record<string, string> }[]
}
const kind = (k = ''): string | undefined => L<Record<string, string>>({ cloned: '你克隆的', professional: '专业克隆', generated: '你设计的' }, { cloned: 'Cloned by you', professional: 'Professional clone', generated: 'Designed by you' })[k]
let cache: { key: string; at: number; list: Voice[]; lang: string } | undefined
async function mine(key: string): Promise<Voice[]> {
  if (cache?.key === key && cache.lang === lang() && Date.now() - cache.at < 60_000) return cache.list
  const r = await eleven<Raw>(key, '/v2/voices?page_size=100')
  const list = (r.voices ?? [])
    .filter((v) => isEleven('el:' + v.voice_id))
    .map((v) => {
      const note = kind(v.category) ?? (v.labels?.gender === 'female' ? woman() : v.labels?.gender === 'male' ? man() : '')
      return { id: 'el:' + v.voice_id, name: String(v.name ?? L('没有名字', 'No name')).slice(0, 60), ...(note ? { note } : {}) }
    })
  cache = { key, at: Date.now(), list, lang: lang() }
  return list
}
/** 连接时先试一下密钥 */
export const checkEleven = async (key: string) => ((cache = undefined), (await mine(key)).length)

export async function voices(): Promise<Voices> {
  const key = elevenKey()
  let error: string | undefined
  const more = key ? await mine(key).catch((e: Error) => ((error = e.message), [])) : []
  return { voices: [{ id: 'stella', name: woman() }, { id: 'tide', name: man() }, ...more], styles: styles(), ...(error ? { error } : {}) }
}

const HELLO: Record<Lang, (n: string) => string> = {
  zh: (n) => `你好，我是${n}。这样说话，你听着舒服吗？`,
  en: (n) => `Hi, I'm ${n}. How does this voice sound to you?`,
  th: (n) => `สวัสดี ฉันคือ ${n} เสียงแบบนี้ฟังสบายไหม`,
  ja: (n) => `こんにちは、${n}です。この声はどうですか？`,
}
/** 试听。只念一句，不改设置 */
export async function sample(b: Record<string, unknown>): Promise<{ pcm: string; rate: number }> {
  const p = { ...hub.prefs, ...pickPrefs(b) }
  const last = hub.db.items.last(40).findLast((i) => i.kind === 'user' && i.text)
  const pcm = await speak(HELLO[langOf(last?.text || hub.persona.name || '')](hub.persona.name || 'OpenSync'), p)
  return { pcm: pcm.toString('base64'), rate: 24_000 }
}
/** 念一段，回 24000 赫兹的声音 */
export async function speak(text: string, p: Pick<Prefs, 'voice' | 'voiceSpeed' | 'voicePitch'> = hub.prefs, signal?: AbortSignal): Promise<Buffer> {
  if (isEleven(p.voice) && !elevenKey()) throw new Friendly(L('先连接「更多声音」。', 'Connect “More voices” first.'))
  const voice = voiceFor(text, p)
  const { native, rest } = pace(voice, p.voiceSpeed)
  let pcm: Buffer
  if (isEleven(voice)) pcm = await eleven<Buffer>(elevenKey(), `/v1/text-to-speech/${voice.slice(3)}?output_format=pcm_24000`, { text, model_id: MODEL, voice_settings: { speed: native } })
  else {
    if (!ai.deepseekKey()) throw new Friendly(L('念出来要用 DeepSeek 的语音。先在设置的 AI 里填好 DeepSeek 密钥。', 'Speaking uses DeepSeek’s voice service. Add a DeepSeek API key in Settings, under AI, first.'))
    const r = await fetch(DEEPSEEK + '/tts', { method: 'POST', headers: { authorization: 'Bearer ' + ai.deepseekKey(), 'content-type': 'application/json' }, body: JSON.stringify({ text, voice_id: voice, format: 'pcm' }), signal: signal ? AbortSignal.any([signal, AbortSignal.timeout(60_000)]) : AbortSignal.timeout(20_000) }).catch(() => undefined)
    if (!r?.ok) {
      await r?.body?.cancel()
      throw new Friendly(r?.status === 401 ? L('DeepSeek 的密钥用不了，念不了。', 'The DeepSeek API key does not work, so it cannot speak.') : r?.status === 402 ? L('DeepSeek 的余额用完了，念不了。', 'DeepSeek has run out of credit, so it cannot speak.') : L('没念出来，过一会儿再试。', 'It could not be spoken. Try again in a moment.'))
    }
    pcm = Buffer.from(await r.arrayBuffer())
  }
  const s = new Shape(rest, p.voicePitch)
  return Buffer.concat([s.feed(pcm), s.end()])
}

/** 从请求里挑出和声音有关的，写错的不要 */
export function pickPrefs(b: Record<string, unknown>): Partial<Prefs> {
  const p: Partial<Prefs> = {}
  if (okVoice(b.voice)) p.voice = b.voice
  if (typeof b.voiceSpeed === 'number' && Number.isFinite(b.voiceSpeed)) p.voiceSpeed = Math.round(between(b.voiceSpeed, SPEED) * 100) / 100
  if (typeof b.voicePitch === 'number' && Number.isFinite(b.voicePitch)) p.voicePitch = Math.round(between(b.voicePitch, PITCH) * 2) / 2
  return p
}

export const voiceTools: ToolDef[] = [
  {
    name: 'my_voice',
    description: '看或改你自己说话的声音，用户说「换个声音」「说慢一点」「声音低一点」时用。什么都不填就是看现在的样子和有哪些声音。下一句话就生效。',
    parameters: t.obj({ voice: t.str('声音的编号，从这个工具的结果里拿'), speed: t.num('说多快，0.7 到 1.4，平常是 1。慢一点就减 0.1'), pitch: t.num('高低，-5 到 5，平常是 0') }),
    kind: 'write',
    free: L('只改它自己说话的声音，随时能改回来', 'It only changes its own voice, and you can change it back at any time'),
    label: () => L('调一下声音', 'Adjust its voice'),
    async run(a) {
      const all = (await voices()).voices
      if (a.voice !== undefined && !all.some((v) => v.id === a.voice)) throw new Friendly(L('没有这个编号的声音。先不填，看看有哪些。', 'There is no voice with this ID. Leave it out to see which ones there are.'))
      const p = pickPrefs({ voice: a.voice, voiceSpeed: a.speed, voicePitch: a.pitch })
      if (Object.keys(p).length) hub.setPrefs(p)
      const now = hub.prefs
      return JSON.stringify({ now: { voice: now.voice, speed: now.voiceSpeed, pitch: now.voicePitch }, voices: all.slice(0, 40), more: hub.isOn('elevenlabs') ? undefined : '想要更多声音或者用用户自己的声音，可以在设置里连接「更多声音」（ElevenLabs）' })
    },
  },
]
