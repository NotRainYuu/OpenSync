import { createCipheriv, createDecipheriv, randomBytes } from 'node:crypto'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { DATA, SECRET } from './config.ts'

const db = new DatabaseSync(join(DATA, 'agent.db'))
db.exec(`
  PRAGMA journal_mode = WAL;
  PRAGMA synchronous = NORMAL;
  CREATE TABLE IF NOT EXISTS docs (
    space TEXT NOT NULL, kind TEXT NOT NULL, id TEXT NOT NULL, n INTEGER NOT NULL, json TEXT NOT NULL,
    PRIMARY KEY (space, kind, id)
  );
  CREATE INDEX IF NOT EXISTS docs_n ON docs (space, kind, n);
  CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, json TEXT NOT NULL);
`)

/** 演示和真实的内容分开放，互不影响 */
export type Space = 'main' | 'demo'

const q = {
  put: db.prepare(`INSERT INTO docs (space, kind, id, n, json) VALUES (?, ?, ?, ?, ?)
    ON CONFLICT (space, kind, id) DO UPDATE SET json = excluded.json`),
  get: db.prepare('SELECT json FROM docs WHERE space = ? AND kind = ? AND id = ?'),
  all: db.prepare('SELECT json FROM docs WHERE space = ? AND kind = ? ORDER BY n'),
  last: db.prepare('SELECT json FROM docs WHERE space = ? AND kind = ? ORDER BY n DESC LIMIT ?'),
  before: db.prepare(`SELECT json FROM docs WHERE space = ?1 AND kind = ?2
    AND n < (SELECT n FROM docs WHERE space = ?1 AND kind = ?2 AND id = ?3) ORDER BY n DESC LIMIT ?4`),
  del: db.prepare('DELETE FROM docs WHERE space = ? AND kind = ? AND id = ?'),
  clear: db.prepare('DELETE FROM docs WHERE space = ? AND kind = ?'),
  max: db.prepare('SELECT coalesce(max(n), 0) AS n FROM docs'),
  getMeta: db.prepare('SELECT json FROM meta WHERE key = ?'),
  putMeta: db.prepare('INSERT INTO meta (key, json) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET json = excluded.json'),
  secrets: db.prepare("SELECT key FROM meta WHERE key LIKE 'secret:%'"),
  delMeta: db.prepare('DELETE FROM meta WHERE key = ?'),
}
let counter = Number((q.max.get() as { n: number }).n)

const rows = <T>(r: unknown[]) => (r as { json: string }[]).map((x) => JSON.parse(x.json) as T)

/** 一类带 id 的内容，例如消息、提醒 */
export class Docs<T extends { id: string }> {
  kind: string
  space: Space
  constructor(space: Space, kind: string) {
    this.space = space
    this.kind = kind
  }
  put(v: T) {
    q.put.run(this.space, this.kind, v.id, ++counter, JSON.stringify(v))
    return v
  }
  get(id: string): T | undefined {
    const r = q.get.get(this.space, this.kind, id) as { json: string } | undefined
    return r && (JSON.parse(r.json) as T)
  }
  all(): T[] {
    return rows<T>(q.all.all(this.space, this.kind))
  }
  last(n: number): T[] {
    return rows<T>(q.last.all(this.space, this.kind, n)).reverse()
  }
  before(id: string, n: number): T[] {
    return rows<T>(q.before.all(this.space, this.kind, id, n)).reverse()
  }
  delete(id: string) {
    q.del.run(this.space, this.kind, id)
  }
  clear() {
    q.clear.run(this.space, this.kind)
  }
}

export function getMeta<T>(key: string, fallback: T): T {
  const r = q.getMeta.get(key) as { json: string } | undefined
  return r ? (JSON.parse(r.json) as T) : fallback
}
export function setMeta(key: string, v: unknown) {
  if (v === undefined) q.delMeta.run(key)
  else q.putMeta.run(key, JSON.stringify(v))
}

/** 密钥和授权信息加密后再存 */
export function setSecret(key: string, v: unknown) {
  if (v === undefined) return setMeta('secret:' + key, undefined)
  const iv = randomBytes(12)
  const c = createCipheriv('aes-256-gcm', SECRET, iv)
  const body = Buffer.concat([c.update(JSON.stringify(v), 'utf8'), c.final()])
  setMeta('secret:' + key, Buffer.concat([iv, c.getAuthTag(), body]).toString('base64'))
}
export function getSecret<T>(key: string): T | undefined {
  const s = getMeta<string | null>('secret:' + key, null)
  if (!s) return undefined
  try {
    const b = Buffer.from(s, 'base64')
    const d = createDecipheriv('aes-256-gcm', SECRET, b.subarray(0, 12))
    d.setAuthTag(b.subarray(12, 28))
    return JSON.parse(Buffer.concat([d.update(b.subarray(28)), d.final()]).toString('utf8')) as T
  } catch {
    // 换过密钥文件就读不出来了，当作没存过
    return undefined
  }
}

/** 全部存着的密钥，给围栏比对用 */
export const allSecrets = () => (q.secrets.all() as { key: string }[]).map((r) => getSecret<unknown>(r.key.slice(7)))

export function transaction<T>(f: () => T): T {
  db.exec('BEGIN')
  try {
    const r = f()
    db.exec('COMMIT')
    return r
  } catch (e) {
    db.exec('ROLLBACK')
    throw e
  }
}
export const closeDb = () => db.close()
