import { PUBLIC_URL } from '../config.ts'
import { getSecret, setSecret } from '../db.ts'
import { Friendly, hub } from '../hub.ts'
import { noAnswer } from '../util.ts'
import { access, begin, pkce, requestToken, tokenKey } from './oauth.ts'
import { L } from '../lang.ts'

const ACCOUNTS = process.env.SPOTIFY_ACCOUNTS_URL || 'https://accounts.spotify.com'
const API = process.env.SPOTIFY_API_URL || 'https://api.spotify.com/v1'
const READ = ['user-read-playback-state', 'user-read-currently-playing', 'playlist-read-private']
const WRITE = ['user-modify-playback-state', 'playlist-modify-private']

export const spotifyApp = () => getSecret<{ clientId: string; ok?: string }>('app:spotify')

export function spotifyLogin(granted: string[], redirect: string, app: boolean): string {
  const { clientId } = spotifyApp()!
  const { verifier, challenge } = pkce()
  const scope = [...READ, ...(granted.includes('write') ? WRITE : [])].join(' ')
  const state = begin({
    id: 'spotify',
    redirect,
    granted,
    app,
    async complete(code) {
      setSecret(tokenKey('spotify'), await requestToken(ACCOUNTS + '/api/token', { grant_type: 'authorization_code', code, client_id: clientId, redirect_uri: redirect, code_verifier: verifier }))
      setSecret('app:spotify', { clientId, ok: PUBLIC_URL || 'local' })
      const me = await call<{ display_name?: string }>('/me').catch(() => undefined)
      return me?.display_name
    },
  })
  return `${ACCOUNTS}/authorize?` + new URLSearchParams({ client_id: clientId, response_type: 'code', redirect_uri: redirect, scope, state, code_challenge: challenge, code_challenge_method: 'S256' })
}

async function call<T>(path: string, method = 'GET', body?: unknown): Promise<T> {
  const token = await access('spotify', (refresh) => requestToken(ACCOUNTS + '/api/token', { grant_type: 'refresh_token', refresh_token: refresh, client_id: spotifyApp()?.clientId ?? '' }).catch((e: Friendly) => {
    if (e.code !== 'client') throw e
    // 应用在 Spotify 那边删掉了：重新连接时要能重新填
    const a = spotifyApp()
    if (a) setSecret('app:spotify', { clientId: a.clientId })
    hub.appChanged('spotify')
    throw new Friendly(L('Spotify 的 Client ID 失效了。', 'The Spotify Client ID no longer works.'), 'expired')
  }))
  const r = await fetch(API + path, { method, headers: { authorization: `Bearer ${token}`, ...(body ? { 'content-type': 'application/json' } : {}) }, ...(body ? { body: JSON.stringify(body) } : {}), signal: AbortSignal.timeout(15_000) }).catch((e) => {
    throw method === 'GET' ? new Friendly(L('连不上 Spotify，过一会儿再试。', 'Spotify cannot be reached. Try again in a moment.'), 'network') : noAnswer(e, 'Spotify')
  })
  const text = await r.text()
  if (r.status === 401) throw new Friendly(L('登录过期了。', 'The sign-in has expired.'), 'expired')
  if (!r.ok) {
    if (/PREMIUM_REQUIRED/i.test(text)) throw new Friendly(L('控制播放要有 Spotify Premium。', 'Controlling playback needs Spotify Premium.'))
    if (/NO_ACTIVE_DEVICE/i.test(text) || (r.status === 404 && path.startsWith('/me/player'))) throw new Friendly(L('没有正在用的 Spotify 设备。让用户先在手机或电脑上打开 Spotify。', 'No device has Spotify open. Spotify has to be opened on a phone or PC first.'))
    let m = text
    try {
      m = JSON.parse(text).error.message
    } catch {}
    throw new Friendly(L(`Spotify 返回：${m.slice(0, 200)}`, `Spotify answered: ${m.slice(0, 200)}`))
  }
  try {
    return JSON.parse(text) as T
  } catch {
    return undefined as T
  }
}

interface Track {
  uri: string
  name: string
  artists: { name: string }[]
}
const label = (t: Track) => `${t.name} - ${t.artists.map((a) => a.name).join('、')}`

async function deviceId(): Promise<string> {
  const { devices } = await call<{ devices: { id: string; is_active: boolean; name: string }[] }>('/me/player/devices')
  const d = devices.find((d) => d.is_active) ?? devices[0]
  if (!d) throw new Friendly(L('没有正在用的 Spotify 设备。让用户先在手机或电脑上打开 Spotify。', 'No device has Spotify open. Spotify has to be opened on a phone or PC first.'))
  return d.id
}

export const spotify = {
  async play(query: string, kind: string): Promise<string> {
    const type = ['track', 'album', 'artist', 'playlist'].includes(kind) ? kind : 'track'
    const r = await call<Record<string, { items: (any | null)[] }>>('/search?' + new URLSearchParams({ q: query, type, limit: '10' }))
    const items = (r[type + 's']?.items ?? []).filter(Boolean)
    if (!items.length) throw new Friendly(L(`没找到「${query}」。`, `“${query}” was not found.`))
    const device = await deviceId()
    await call('/me/player/play?device_id=' + device, 'PUT', type === 'track' ? { uris: items.map((t) => t.uri) } : { context_uri: items[0].uri })
    return '正在放：' + (type === 'track' ? label(items[0]) : items[0].name)
  },
  async control(action: string): Promise<string> {
    if (action === 'status') {
      const s = await call<{ is_playing: boolean; item?: Track; device?: { name: string } } | undefined>('/me/player')
      return s?.item ? `${s.is_playing ? '正在放' : '暂停在'}：${label(s.item)}，设备 ${s.device?.name}` : '现在没有在放歌。'
    }
    const d = '?device_id=' + (await deviceId())
    if (action === 'pause') await call('/me/player/pause' + d, 'PUT')
    else if (action === 'resume') await call('/me/player/play' + d, 'PUT')
    else await call(`/me/player/${action === 'next' ? 'next' : 'previous'}${d}`, 'POST')
    return '好了。'
  },
  async playlist(name: string, songs: string[]): Promise<string> {
    const found = await Promise.all(songs.slice(0, 50).map((q) => call<{ tracks: { items: Track[] } }>('/search?' + new URLSearchParams({ q, type: 'track', limit: '1' })).then((r) => r.tracks.items[0])))
    const tracks = found.filter((t): t is Track => !!t)
    if (!tracks.length) throw new Friendly(L('这些歌一首都没找到。', 'None of these songs were found.'))
    const p = await call<{ id: string; external_urls?: { spotify?: string } }>('/me/playlists', 'POST', { name, public: false })
    await call(`/playlists/${p.id}/items`, 'POST', { uris: tracks.map((t) => t.uri) })
    const missing = songs.filter((_, i) => !found[i])
    return `建好了歌单「${name}」，${tracks.length} 首：${tracks.map(label).join('；')}。${missing.length ? `没找到：${missing.join('、')}。` : ''}${p.external_urls?.spotify ?? ''}`
  },
}
