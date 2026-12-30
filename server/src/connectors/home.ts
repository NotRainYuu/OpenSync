import { getSecret } from '../db.ts'
import { Friendly } from '../hub.ts'
import { noAnswer } from '../util.ts'
import { LIMITS, tokenKey } from './oauth.ts'
import { L, lang } from '../lang.ts'

export interface Home {
  url: string
  token: string
}
export interface Device {
  id: string
  name: string
  state: string
  /** 对方原来的写法，例如 unavailable */
  raw?: string
  detail: string
  /** Home Assistant 标的种类，例如 garage */
  kind?: string
}

export async function homeFetch<T>(h: Home, path: string, body?: unknown): Promise<T> {
  let r: Response
  try {
    r = await fetch(h.url.replace(/\/+$/, '') + path, { method: body ? 'POST' : 'GET', headers: { authorization: `Bearer ${h.token}`, 'content-type': 'application/json' }, ...(body ? { body: JSON.stringify(body) } : {}), signal: AbortSignal.timeout(LIMITS.home) })
  } catch (e) {
    const x = noAnswer(e, 'Home Assistant')
    if (body && x.code === 'unsure') throw x
    throw new Friendly(L('连不上 Home Assistant，看看地址对不对、服务器能不能访问到它。', 'Home Assistant cannot be reached. Check the address, and that the server can get to it.'), 'url')
  }
  if (r.status === 401) throw new Friendly(L('Home Assistant 没有接受这个令牌。', 'Home Assistant did not accept this token.'), 'token')
  if (r.status === 404 && path.startsWith('/api/states/')) throw new Friendly(L('没有这个编号的设备。先用 home_devices 找。', 'There is no device with this ID. Look it up with home_devices first.'))
  if (!r.ok) throw new Friendly(L(`Home Assistant 返回 ${r.status}：${(await r.text()).slice(0, 200)}`, `Home Assistant answered ${r.status}: ${(await r.text()).slice(0, 200)}`))
  return r.json() as Promise<T>
}
const saved = () => {
  const h = getSecret<Home>(tokenKey('homeassistant'))
  if (!h) throw new Friendly(L('还没连接。', 'Not connected yet.'), 'expired')
  return h
}

interface State {
  entity_id: string
  state: string
  attributes: Record<string, any>
}
const USEFUL = /^(light|switch|climate|cover|lock|fan|media_player|scene|script|vacuum|humidifier|water_heater|alarm_control_panel|sensor|binary_sensor|input_boolean|weather|person|valve)\./
const WORDS: Record<string, string> = { on: '开着', off: '关着', open: '开着', closed: '关着', locked: '锁着', unlocked: '没锁', unavailable: '离线', playing: '在播放', paused: '暂停', home: '在家', not_home: '不在家', heat: '制热', cool: '制冷', opening: '正在打开', closing: '正在关上', locking: '正在上锁', unlocking: '正在开锁', jammed: '卡住了', unknown: '状态不明' }
/** 英文和 Home Assistant 自己的说法一样，只换这几个 */
const ENGLISH: Record<string, string> = { not_home: 'away', heat: 'heating', cool: 'cooling', unavailable: 'offline' }
const said = (s: string) => (lang() === 'en' ? ENGLISH[s] ?? s : WORDS[s] ?? s)

const toDevice = (s: State): Device => {
  const a = s.attributes
  const detail = [a.current_temperature !== undefined && L(`现在 ${a.current_temperature}°`, `now ${a.current_temperature}°`), a.temperature !== undefined && L(`设定 ${a.temperature}°`, `set to ${a.temperature}°`), a.brightness !== undefined && a.brightness !== null && L(`亮度 ${Math.round(a.brightness / 2.55)}%`, `brightness ${Math.round(a.brightness / 2.55)}%`), a.media_title].filter(Boolean).join(L('，', ', '))
  return { id: s.entity_id, name: a.friendly_name ?? s.entity_id, raw: s.state, state: said(s.state) + (a.unit_of_measurement ? ' ' + a.unit_of_measurement : ''), detail, ...(a.device_class ? { kind: a.device_class } : {}) }
}
export async function devices(query = ''): Promise<Device[]> {
  const all = (await homeFetch<State[]>(saved(), '/api/states')).filter((s) => USEFUL.test(s.entity_id)).map(toDevice)
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  const hit = words.length ? all.filter((d) => words.some((w) => (d.name + d.id).toLowerCase().includes(w))) : all
  // 没找到就全给它，让它自己认：用户说「客厅灯」，设备可能叫 living_room_main
  return (hit.length ? hit : all).slice(0, 150)
}
export const device = async (id: string) => toDevice(await homeFetch<State>(saved(), '/api/states/' + encodeURIComponent(id)))

export const ACTIONS = ['on', 'off', 'toggle', 'set_temperature', 'set_brightness', 'set_position', 'open', 'close', 'lock', 'unlock', 'play', 'pause'] as const
/** 说「打开门锁」就是开锁 */
export const verb = (id: string, action: string) => (id.startsWith('lock.') ? ({ open: 'unlock', on: 'unlock', close: 'lock', off: 'lock' }[action] ?? action) : action)
export async function control(id: string, asked: string, value?: number): Promise<Device> {
  const domain = id.split('.')[0]!
  const action = verb(id, asked)
  const known: Record<string, [string, Record<string, unknown>?]> = {
    on: domain === 'scene' || domain === 'script' ? ['turn_on'] : domain === 'cover' ? ['open_cover'] : ['turn_on'],
    off: domain === 'cover' ? ['close_cover'] : ['turn_off'],
    toggle: ['toggle'],
    set_temperature: ['set_temperature', { temperature: value }],
    set_brightness: ['turn_on', { brightness_pct: value }],
    set_position: ['set_cover_position', { position: value }],
    open: domain === 'valve' ? ['open_valve'] : ['open_cover'],
    close: domain === 'valve' ? ['close_valve'] : ['close_cover'],
    lock: ['lock'],
    unlock: ['unlock'],
    play: ['media_play'],
    pause: ['media_pause'],
  }
  const s = known[action]
  if (!s) throw new Friendly(L('不认识这个操作。', 'This action is not known.'))
  if (action.startsWith('set_') && value === undefined) throw new Friendly(L('少了 value，要设成多少？', 'The value is missing. What should it be set to?'))
  await homeFetch(saved(), `/api/services/${domain}/${s[0]}`, { entity_id: id, ...s[1] })
  await new Promise((r) => setTimeout(r, 700))
  return device(id).catch((e: Error) => {
    throw new Friendly(L(`指令已经发出，但没读到现在的状态（${e.message}），不确定有没有做成。先用 home_devices 查一下，不要直接重做。`, `The command was sent, but the current state could not be read (${e.message}), so it may or may not have worked. Check with home_devices before doing it again.`), 'unsure')
  })
}
/** 看到它真的变了没有。有的设备过几秒才报上来，没看到不等于没做成；说不清该变成什么的不管 */
export function arrived(d: Device, asked: string): boolean {
  const domain = d.id.split('.')[0]!
  const moves = domain === 'cover' || domain === 'valve'
  const action = moves ? ({ on: 'open', off: 'close' }[asked] ?? asked) : verb(d.id, asked)
  const want = { open: 'open', close: 'closed', lock: 'locked', unlock: 'unlocked' }[action]
  if (want) return d.raw === want || (action === 'unlock' && d.raw === 'open')
  if (!/^(light|switch|fan|input_boolean|humidifier|climate)$/.test(domain)) return true
  return action === 'on' ? d.raw !== 'off' : action === 'off' ? d.raw === 'off' : true
}
/** 门锁、车库门、大门、报警器：每次都要问。名字和类型都看，因为编号里只有拼音或型号 */
export function risky(d: Device, action: string): boolean {
  if (/^(lock|alarm_control_panel|valve)\./.test(d.id)) return true
  if (!/^(cover|switch|script|scene|button|input_boolean)\./.test(d.id) || action === 'close' || (action === 'off' && !d.id.startsWith('switch.'))) return false
  return /^(garage|gate|door)$/.test(d.kind ?? '') || /garage|\bgate\b|(?<!in|out)door(?!bell)|unlock|智能锁|报警|警报|(车库|大门|门锁|开门|院门|房门|门禁)(?!帘|口|铃|灯)|门$/i.test(d.id.replace(/_/g, ' ') + ' ' + d.name)
}
/** 场景和脚本里面可能什么都有，所以「以后不用问」只对这一个有效 */
export const grantFor = (d: Device) =>
  /^(scene|script)\./.test(d.id) ? { key: 'home.control:' + d.id, label: L(`以后执行「${d.name}」不用问我`, `Run “${d.name}” without asking me`) } : { key: 'home.control', label: L('以后开关设备不用问我（门锁除外）', 'Control devices without asking me (except door locks)') }
