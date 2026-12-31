import { randomBytes } from 'node:crypto'
import { chmodSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '..')
if (existsSync(join(root, '.env'))) process.loadEnvFile(join(root, '.env'))
const env = process.env

export const VERSION = '1.1.1'
export const DATA = resolve(env.AGENT_DATA || join(root, 'data'))
export const FILES = join(DATA, 'files')
mkdirSync(FILES, { recursive: true })

export const PORT = Number(env.PORT || 8787)
/** 默认同一个局域网里的手机也能连（要先配对）。只想本机用就设成 127.0.0.1 */
export const HOST = env.HOST || '0.0.0.0'
/** 公网地址，例如 https://agent.example.com。授权回调和打电话要用 */
export const PUBLIC_URL = (env.PUBLIC_URL || '').replace(/\/+$/, '')
export const START_DEMO = env.AGENT_DEMO === '1' || process.argv.includes('--demo')

function secretFile(name: string, make: () => string) {
  const f = join(DATA, name)
  if (existsSync(f)) return readFileSync(f, 'utf8').trim()
  const v = make()
  writeFileSync(f, v, { mode: 0o600 })
  try {
    chmodSync(f, 0o600)
  } catch {}
  return v
}

/** 主令牌：本机客户端用；配对的手机各有自己的令牌 */
export const TOKEN = env.AGENT_TOKEN || secretFile('token', () => randomBytes(24).toString('base64url'))
/** 加密密钥和授权信息用 */
export const SECRET = Buffer.from(secretFile('secret.key', () => randomBytes(32).toString('hex')), 'hex')

export const localUrl = `http://127.0.0.1:${PORT}`
