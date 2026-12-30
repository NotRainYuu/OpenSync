import { rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { FILES } from '../config.ts'
import { setMeta } from '../db.ts'
import { hub, uid } from '../hub.ts'

/** 卡片上的小图：网页的，电脑窗口的。换一张就删掉旧的，不越攒越多。也用来存它发给你的文件 */
export async function keepShot(data: Buffer, name = 'page.jpg', mime = 'image/jpeg'): Promise<string> {
  const f = uid('f')
  await writeFile(join(FILES, f), data)
  const url = '/v1/files/' + f
  setMeta('file:' + f, { id: f, name, mime, size: data.length, url })
  return url
}
/** 晚一点删，别的设备可能正在取 */
export function dropShot(shot: string, wait = 15_000) {
  const f = shot.split('/').pop()!
  const now = () => {
    setMeta('file:' + f, undefined)
    void rm(join(FILES, f), { force: true }).catch(() => {})
  }
  if (wait) setTimeout(now, wait).unref()
  else now()
}
/** 清空对话时，小图也一起删掉 */
export function dropShots() {
  for (const { card: c } of hub.db.items.all()) {
    if ((c?.type === 'browser' || c?.type === 'pc') && c.shot) dropShot(c.shot, 0)
    if (c?.type === 'links') for (const i of c.items) if (i.image) dropShot(i.image, 0)
  }
}
