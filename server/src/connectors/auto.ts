import { linkState, tell } from '../agent/engine.ts'
import { onEnd } from '../agent/hooks.ts'
import { dropPass, grantPass, type Pass } from '../agent/pass.ts'
import { Friendly, hub } from '../hub.ts'
import type { ConnectResult } from '../protocol.ts'
import { PUBLIC_URL } from '../config.ts'
import { away, host } from '../pc.ts'
import { ENABLE, PERSONAL } from '../catalog.ts'
import * as oauth from './oauth.ts'
import * as telegram from './telegram.ts'
import { L } from '../lang.ts'

/**
 * 「同意，让它自己连」：你点一下，它去对方网站把要的密钥建好、填好、连上。
 * 只有登录密码、验证码、手机上的确认要你来。没弄成就说清楚，你还可以自己填。
 */
interface Recipe {
  /** 弹窗里告诉你它会做什么 */
  says: () => string[]
  pages: RegExp[]
  keys: RegExp[]
  sends?: Pass['sends']
  steps: () => string
}
const GOOGLE = [/^https:\/\/accounts\.google\.com\//]
/** 「个人」模式：一页就把项目和客户端一起建好。只有自己的账号能用，不用审核，没有警告，也不会 7 天过期 */
const google: Recipe = {
  says: () =>
    L(
      ['在你的 Google 账号里登记一个只有你能用的应用，打开邮件、日历和云盘的接口。只弄这一次', '碰到 Google 的条款会停下来，由你自己勾', '弄好就弹出 Google 的授权页，你点「允许」就连上'],
      ['Register an app in your Google account that only you can use, and turn on the APIs for email, calendar and Drive. This is done only once', 'Stop at Google’s terms, so you can tick them yourself', 'Open Google’s permission page at the end. Choose “Allow” and it is connected'],
    ),
  pages: [...GOOGLE, /^https:\/\/console\.cloud\.google\.com\/(projectcreate|projectselector2|apis|auth|welcome|cloud-resource-manager|home|flows\/enableapi)?(\/|$)/],
  keys: [/\bGOCSPX-[\w-]{20,}/g],
  steps: () => `要的是一个 OAuth 客户端的 ID 和密钥，用 Google 的「个人」模式，一页就能建好。
1. 打开 ${PERSONAL} 。有好几个 Google 账号时，选用户常用的那个，不知道就问。第一次用 Google Cloud 会先弹一个欢迎页，里面的条款也由用户自己勾。
2. 项目留着它给的新项目（已经有个人模式的项目就选它），记住项目的名字。应用类型选${PUBLIC_URL ? `「Web 应用」，已获授权的重定向 URI 加一条 ${PUBLIC_URL}/oauth/callback ，一个字都不能差，填进网页的格子里，不要按回车。这是授权完跳回来的地址，围栏让填；记得以前被拦下过也照样填，那次已经改好了` : '「桌面应用」'}。别的选项不用动。
3. **服务条款由用户自己同意**：不要替用户勾。先说一句「勾上条款，再点继续」，再用 pc_wait 等，until 填结果窗口里会有的字，例如「客户端密钥」（英文页面是 Client secret）。
4. 弹出来的窗口里有客户端 ID 和密钥，密钥只显示这一次。你看到的是代号，记住它，两样都看到了再离开这一页。
5. 打开 ${ENABLE} ，左上角的项目要和刚才的是同一个，不是就换过去，一路点到启用。这一页打不开，就到 https://console.cloud.google.com/apis/library 里逐个启用 Gmail API、Google Calendar API、Google Drive API。
6. connect_finish，fields 填 clientId（客户端 ID）和 clientSecret（填代号）。授权页会自己在用户的浏览器里打开，由用户点「允许」。
不要开通结算，不要填付款方式。`,
}
const APPPASS = /^https:\/\/myaccount\.google\.com\/(u\/\d+\/)?(apppasswords|signinoptions\/twosv)(\/|$)/
/** 应用专用密码：授权页跳不回这台服务器时用，登记走不通时也用 */
const byPassword = `1. 打开 https://myaccount.google.com/apppasswords 。有好几个 Google 账号时，选你记得的那个常用 Gmail；不知道选哪个就问用户。
2. 在「应用名称」里填 OpenSync，点「创建」。
3. 页面会给出 16 个字母的密码，你看到的是代号，例如 〔密钥1〕。
4. connect_finish，fields 填 email（这个 Google 账号的 Gmail 地址，头像按钮的名字里写着）和 password（填代号）。
页面说「您的账号无法使用此设置」：是没开两步验证。告诉用户要先开，给出 https://myaccount.google.com/signinoptions/twosv ，由用户自己开；不要替用户开。`
/** 授权页跳得回来：有公网地址，或者服务器就在这台电脑上 */
const web = () => !!PUBLIC_URL || !away()
const RECIPES: Record<string, Recipe> = {
  gmail: {
    says: () =>
      web()
        ? google.says()
        : L(
            ['打开 Google 的「应用专用密码」页', '建一个只给它用的密码，填回来连上', '不想用了，在 Google 账号里删掉这个密码，它就连不上了'],
            ['Open Google’s “App passwords” page', 'Create a password only it uses, and connect with that', 'To end it later, delete that password in your Google Account'],
          ),
    get pages() {
      return web() ? [...google.pages, APPPASS] : [...GOOGLE, APPPASS]
    },
    keys: google.keys,
    steps: () => (web() ? `${google.steps()}

**登记实在走不通时**，还有一条路。先用一句话告诉用户卡在哪里，建议回答给「改用应用专用密码」，用户同意了才走：
${byPassword}` : byPassword),
  },
  googlecalendar: google,
  googledrive: google,
  github: {
    says: () => L(['先问你想让它看哪些仓库', '在 GitHub 新建一个只有这些权限的访问令牌', '填回来连上'], ['Ask you which repositories it may see', 'Create an access token on GitHub with only those permissions', 'Bring it back and connect']),
    pages: [/^https:\/\/github\.com\/(login|sessions|settings\/personal-access-tokens)(\/|$)/],
    keys: [/\bgithub_pat_\w{20,}/g],
    steps: () => `1. 先问用户：全部仓库，还是哪几个（给建议回答「全部仓库」「我来说几个」）。
2. 打开 https://github.com/settings/personal-access-tokens/new ：名字填 OpenSync，有效期选最长的，仓库照用户说的选；权限只加 Contents 只读、Issues 和 Pull requests 读写，别的都不加。
3. 点 Generate token，新的令牌你看到的是代号。
4. connect_finish，fields 填 token（填代号）。`,
  },
  elevenlabs: {
    says: () => L(['打开 ElevenLabs 的 API 密钥页', '建一个只能念字和读声音列表的密钥', '填回来连上'], ['Open the API keys page on ElevenLabs', 'Create a key that can only speak text and list voices', 'Bring it back and connect']),
    pages: [/^https:\/\/elevenlabs\.io\/app\/(sign-in|developers|settings)(\/|$)/],
    keys: [/\bsk_[A-Za-z0-9]{20,}/g],
    steps: () => `1. 打开 https://elevenlabs.io/app/developers/api-keys 。
2. 新建一个密钥，名字填 OpenSync，只打开「Text to Speech」和「Voices」的读取权限，别的都不开。不要升级套餐。
3. 密钥只显示一次，你看到的是代号。
4. connect_finish，fields 填 key（填代号）。`,
  },
  spotify: {
    says: () => L(['在 Spotify 开发者网站建一个只给你自己用的应用', '把 Client ID 填回来', '最后在 Spotify 的同意页上点同意'], ['Create an app only for you on the Spotify developer site', 'Bring back the Client ID', 'Agree on Spotify’s permission page at the end']),
    pages: [/^https:\/\/developer\.spotify\.com\/(dashboard|login)(\/|$)/, /^https:\/\/accounts\.spotify\.com\//],
    keys: [],
    steps: () => `照连接页写的几步做：
${hub.setupFor(hub.entry('spotify')!)?.steps.map((x, i) => `${i + 1}. ${x}`).join('\n')}
新建的网址是 https://developer.spotify.com/dashboard/create ，名字填 OpenSync，接口勾 Web API。要同意开发者条款时，请用户自己勾。
最后：connect_finish，fields 填 clientId。`,
  },
  telegram: {
    says: () => L(['在网页版 Telegram 里找 @BotFather', '发 /newbot 建一个你自己的机器人，拿到它的 token', '填回来，再打开机器人，点一下「开始」'], ['Find @BotFather in Telegram on the web', 'Send /newbot to create a bot of your own, and get its token', 'Bring it back, open the bot and choose “Start”']),
    pages: [/^https:\/\/web\.telegram\.org\//],
    keys: [/\b\d{8,11}:[\w-]{30,}/g],
    // 只有和 BotFather 说的这几句不用问；发给别人的照样要你点头
    sends: (text, url) => /#@?(BotFather|93372553)$/i.test(url) && (/^\/(newbot|cancel|start)$/.test(text.trim()) || /^[\p{L}\p{N}_ ]{1,40}$/u.test(text.trim())),
    steps: () => `1. 打开 https://web.telegram.org/k/#@BotFather 。没登录就请用户用手机扫码登录。
2. 发 /newbot，它先问显示的名字，填「${hub.persona.name || 'OpenSync'}」；再问用户名，要以 bot 结尾、没人用过的，例如加上几个数字。
3. 它回的 token 你看到的是代号。
4. connect_finish，fields 填 token（填代号）。它会给你一个打开机器人的网址，打开它，点「开始」。`,
  },
}
export const onPc = () => !!host() && hub.isOn('pc') && !!hub.connector('pc')?.granted.includes('write')
/** 登录完要跳回这台服务器的，得跳得回来：有公网地址，或者就在你这台电脑的浏览器里做 */
const reach = (id: string) => (isGoogle(id) ? onPc() && (id === 'gmail' || web()) : hub.entry(id)?.auth !== 'oauth' || !!PUBLIC_URL || (!away() && onPc()))
/** Google 不让在它自己的浏览器里登录，只能在你平常用的浏览器里弄 */
const isGoogle = (id: string) => RECIPES[id]!.pages.includes(GOOGLE[0]!)
export const autoSays = (id: string) => (RECIPES[id] && reach(id) ? RECIPES[id].says() : undefined)

// 有的只能在电脑上弄：电脑一连上、一断开，那几个弹窗里的「同意」跟着有、跟着没
let shown = ''
hub.onPc = () => {
  const now = Object.keys(RECIPES).filter(isGoogle)
  const key = String(onPc())
  if (key === shown) return
  shown = key
  for (const id of now) hub.emit({ type: 'connector', connector: hub.connector(id)! })
}

/** 最多弄多久 */
const LONG = 20 * 60_000
let timer: NodeJS.Timeout | undefined
/** 没弄成：卡片和弹窗上写明原因，你可以自己填，或者再让它试 */
export function giveUp(id: string, why: string) {
  if (hub.linking !== id) return
  oauth.forget(id)
  if (id === 'telegram' && hub.connector(id)?.status === 'connecting') telegram.telegramForget()
  // 先写明原因，再说停了：客户端看到停了的时候，原因已经在那里
  const c = hub.connector(id)
  hub.setLink(id, { error: why, ...(c?.status === 'connecting' ? { status: c.since ? 'expired' : 'off' } : {}) })
  autoDone(id, true)
  linkState(id, { status: 'failed', error: why })
}

export function startAuto(id: string, granted: string[]): ConnectResult {
  const r = RECIPES[id]
  const e = hub.entry(id)
  if (!r || !e) throw new Friendly(L('这个服务它还不会自己连，要你照着填一下。', 'It cannot connect this service by itself yet. Follow the steps and fill it in.'))
  const pc = onPc()
  if (isGoogle(id) && !pc) throw new Friendly(L('Google 只让在你平常用的浏览器里登录。先打开电脑上的 OpenSync，再点一次；或者点「自己填」。', 'Google only allows signing in from the browser you normally use. Open OpenSync on your PC and try again, or fill it in yourself.'))
  if (!reach(id)) throw new Friendly(L('登录完要跳回这台服务器，它自己的浏览器跳不回来。先连上「这台电脑」，或者点「自己填」。', 'Signing in has to lead back to this server, and its own browser cannot do that. Connect “This PC” first, or fill it in yourself.'))
  if (hub.linking && hub.linking !== id) giveUp(hub.linking, L('去连别的了，这个先放下。', 'It moved on to another connection, so this one was set aside.'))
  hub.linking = id
  grantPass({ id, granted, pages: r.pages, keys: r.keys, sends: r.sends, until: Date.now() + LONG, got: new Map() })
  clearTimeout(timer)
  timer = setTimeout(() => giveUp(id, L('等了二十分钟还没连好，先停了。可以再试一次，或者自己填。', 'It was not connected after twenty minutes, so it stopped. Try again, or fill it in yourself.')), LONG)
  timer.unref()
  hub.setLink(id, { status: hub.connector(id)?.status === 'on' ? 'on' : 'connecting', error: undefined })
  linkState(id, { status: 'connecting', connectorId: id, error: undefined })
  hub.log({ kind: 'perm', title: L(`你同意它自己去连${/^[A-Za-z]/.test(e.name) ? ' ' : ''}${e.name}`, `You let it connect ${e.name} by itself`), connectorId: id })
  tell(`用户在「连接 ${e.name}」上点了「同意，你来连」。现在就去连，自己做完，不要让用户照着步骤做，也不要先问要不要开始。先说一句你要去做什么，再动手。

${pc ? `**在哪里做**：用 pc_open 在用户电脑平常用的浏览器里打开，那里多半已经登录着；再用 pc_look 和 pc_act。碰到要输密码、验证码，或者要在手机上确认，用 pc_wait 等用户弄好，弄好会自动接着。${isGoogle(id) ? 'Google 不让在你自己的浏览器里登录，这件事只能在用户的电脑上做，选的是「云端」也一样，不要换到 browser_open。' : '电脑上实在不行，再换你自己的浏览器（browser_open）。'}` : '**在哪里做**：用你自己的浏览器（browser_open、browser_act）。碰到登录，用 browser_ask 请用户登录，弄好会自动接着。对方说这个浏览器不安全、不让登录的，就不要再试，用 connect_finish 填 failed。'}

**怎么做**：
${r.steps()}

这几个网页上的填写和点击，用户已经同意过，不会再问。只做连接要用的这几步，别的设置都不要动。用户的登录密码不要问，也不要替用户输。
同一步试了三次还不行，就用 connect_finish 填 failed 写明卡在哪里，用户会自己填。连好以后说一句就行，原来等着的事会自动接着做。`)
  return { ok: true, status: 'connecting' }
}
/** 连上了、你自己填好了、取消了：不管怎样，那张「同意」到这里就用完了 */
export function autoDone(id: string, off = false) {
  if (hub.linking !== id) return
  hub.linking = undefined
  clearTimeout(timer)
  dropPass(off)
  hub.setLink(id, {})
}
onEnd.push((why) => {
  if (why !== 'idle' && hub.linking) giveUp(hub.linking, L('你按了停止，还没连好。', 'You stopped it before it was connected.'))
})
