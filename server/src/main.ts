import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { recover } from './agent/engine.ts'
import { browser } from './browser/index.ts'
import { DATA, HOST, localUrl, PORT, PUBLIC_URL, TOKEN, VERSION } from './config.ts'
import { recoverLinks } from './connectors/index.ts'
import { start as startTelegram } from './connectors/telegram.ts'
import { closeDb } from './db.ts'
import { lanUrl, makeServer, pairCode } from './http.ts'
import { hub } from './hub.ts'
import './push.ts'
import { startReminders } from './reminders.ts'
import { sync } from './agent/self.ts'
import { L } from './lang.ts'

if (process.argv.includes('--demo')) hub.setDemo(true)

const server = makeServer()
server.on('error', (e: NodeJS.ErrnoException) => {
  console.error(e.code === 'EADDRINUSE' ? L(`端口 ${PORT} 已经被占用，可能已经开着一个了。换端口就设置 PORT。`, `Port ${PORT} is already in use. One may be running already. Set PORT to use another port.`) : e)
  process.exit(1)
})
server.listen(PORT, HOST, () => {
  // 同一台电脑上的 Windows 客户端靠它找到服务器
  writeFileSync(join(DATA, 'local.json'), JSON.stringify({ url: localUrl, token: TOKEN }), { mode: 0o600 })
  sync()
  recoverLinks()
  recover()
  startTelegram()
  const stopReminders = startReminders()
  console.log(L(`OpenSync ${VERSION} 已启动：${localUrl}${hub.demo ? '（演示模式）' : ''}`, `OpenSync ${VERSION} is running: ${localUrl}${hub.demo ? ' (demo mode)' : ''}`))
  if (PUBLIC_URL) console.log(L(`手机配对：在 App 里填 ${PUBLIC_URL}，配对码 ${pairCode()}，10 分钟内有效`, `Pair a phone: enter ${PUBLIC_URL} in the app, pairing code ${pairCode()}, good for 10 minutes`))
  else console.log(L(`手机配对：在这台电脑上打开 ${localUrl}/pair${HOST === '127.0.0.1' ? '（现在只允许本机访问）' : `，手机连 ${lanUrl()}`}`, `Pair a phone: open ${localUrl}/pair on this computer${HOST === '127.0.0.1' ? ' (only this computer can connect right now)' : `, the phone connects to ${lanUrl()}`}`))

  const quit = () => {
    stopReminders()
    void browser.quit()
    server.closeAllConnections()
    server.close(() => {
      closeDb()
      process.exit(0)
    })
    setTimeout(() => process.exit(0), 2000).unref()
  }
  process.on('SIGINT', quit)
  process.on('SIGTERM', quit)
})
// 一个请求出错不能让整个助理停掉，提醒还要照常响
process.on('unhandledRejection', (e) => console.error('[没处理的错误]', e))
