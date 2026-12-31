/** 给 tests/account_real.rs 用：真的服务器。在 server 目录里跑，令牌是 uitest。第一行印出地址 */
import { boot, env } from '../../server/test/helpers.ts'

env({ AGENT_TOKEN: 'uitest' })
const { url } = await boot()
setInterval(() => {}, 1000)
console.log(url)
