/** 在服务器上运行 npm run pair，显示给手机用的配对码 */
import { localUrl, TOKEN } from './config.ts'
import { L, setLang } from './lang.ts'

const ask = async <T>(method: string, path: string): Promise<T | undefined> => {
  const r = await fetch(localUrl + path, { method, headers: { authorization: `Bearer ${TOKEN}` } }).catch(() => undefined)
  return r?.ok ? ((await r.json()) as T) : undefined
}
// 这里是另一个程序，语言要去问服务器
setLang(process.env.AGENT_LANG === 'en' ? 'en' : undefined)
setLang((await ask<{ lang?: 'zh' | 'en' }>('GET', '/v1/prefs'))?.lang)
const got = await ask<{ code: string; url: string }>('POST', '/v1/pair/code')
if (!got) console.log(L('服务器没有在运行。先运行 npm start。', 'The server is not running. Run npm start first.'))
else
  console.log(
    L(
      `在 App 里填：\n  服务器地址  ${got.url}\n  配对码      ${got.code}\n10 分钟内有效，只能用一次。`,
      `Enter this in the app:\n  Server address  ${got.url}\n  Pairing code    ${got.code}\nIt works once, within 10 minutes.`,
    ),
  )
