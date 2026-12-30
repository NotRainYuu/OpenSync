import { readFile, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { FILES } from '../config.ts'
import { setMeta } from '../db.ts'
import { Friendly, hub, uid } from '../hub.ts'
import { L } from '../lang.ts'
import type { FileRef } from '../protocol.ts'
import { isPicture, sniff } from '../util.ts'

const MOST = 8_000_000

/** 它的头像。另存一份：原来那张图还在对话里，换头像、去掉头像都不能碰到它 */
export async function setAvatar(data: Buffer) {
  // 看文件开头认格式，不信别人说的类型
  const mime = sniff(data)
  if (!mime || mime === 'image/gif') throw new Friendly(L('头像要用 JPG、PNG 或 WebP 图片。', 'The picture has to be a JPG, PNG or WebP image.'))
  if (data.length > MOST) throw new Friendly(L('这张图太大了，头像要小于 8 MB。', 'That picture is too big. It has to be under 8 MB.'))
  const id = uid('f')
  await writeFile(join(FILES, id), data)
  setMeta('file:' + id, { id, name: 'avatar', mime, size: data.length, url: '/v1/files/' + id })
  await forget()
  hub.setPersona({ avatar: '/v1/files/' + id })
}
export async function clearAvatar() {
  await forget()
  hub.setPersona({ avatar: undefined })
}
async function forget() {
  const id = hub.persona.avatar?.split('/').pop()
  if (!id) return
  setMeta('file:' + id, undefined)
  await rm(join(FILES, id), { force: true })
}

/** 你在对话里发过的图片，最近的在前面。从对话里找，不看它还记不记得 */
export const yourPictures = (): FileRef[] =>
  hub.db.items.last(1000).filter((i) => i.kind === 'user').reverse().flatMap((i) => (i.files ?? []).filter((f) => isPicture(f.mime)))
export const readPicture = (f: FileRef) =>
  readFile(join(FILES, f.id)).catch(() => {
    throw new Friendly(L('那张图片已经不在了，请用户再发一次。', 'That picture isn’t there anymore. Send it again.'))
  })
