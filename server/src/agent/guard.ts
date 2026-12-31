import { hostname } from 'node:os'
import { DATA, PORT, SECRET, TOKEN } from '../config.ts'
import { allSecrets, getMeta, setMeta } from '../db.ts'
import { Friendly, hub } from '../hub.ts'
import { L } from '../lang.ts'
import type { Mode } from '../protocol.ts'
import { HIDDEN, stash } from './pass.ts'
import type { Approval, Args, ToolDef } from './tool.ts'
import { didText } from './wording.ts'

/**
 * 最底层的围栏。每个动作真正执行之前都从这里过，和 AI 怎么想、提示词怎么写都没有关系：
 * 1. 会改动东西、又没写明为什么可以不问的，一律先问你；
 * 2. 存在这里的密钥和密码，它看不到，也发不出去；
 * 3. 有些事永远不做，你点了同意也不做；
 * 4. 「以后都允许」有次数限制，出了错也不会一直做下去。
 */

/** 围栏拦下的。AI 会被告知不要换个办法绕过去 */
export const blocked = (why: string) => new Friendly(why, 'fence')
/** 选了哪一档都不做的：会伤到别人，或者会让「问你一声」变成空话 */
export const forbidden = (why: string) => new Friendly(why, 'final')

// ---------- 你选的是哪一档 ----------
export const MODES: Record<Mode, string> = { ask: 'Ask', auto: 'Auto', full: 'Full', open: 'No rejection' }
/** Full 和 No rejection：不用问你，直接做。花钱的、收不回来的还是问；单独设过「每次都问」的服务也还是问 */
export const eased = (spec: Approval, via?: string) => ['full', 'open'].includes(hub.prefs.mode) && !spec.grave && !(via && hub.connector(via)?.ask === 'always')
/** 电脑那边还没放开 */
export const ON_PC = '告诉用户：在电脑上的 OpenSync 里，把「设置 → 权限」也确认成 No rejection，再让你做一次。'
export const isOpen = () => hub.prefs.mode === 'open'
/** 围栏拦下的那一步，改成问你。content 是要做的全部内容，一个字都不能少 */
export const anyway = (what: string, why: string, content?: string): Approval => ({
  title: L('围栏会拦下这一步，还是做？', 'This step gets blocked. Do it anyway?'),
  rows: [{ label: L('要做', 'Step'), value: what }, { label: L('为什么拦', 'Why it’s blocked'), value: why }],
  ...(content ? { body: content } : {}),
  confirm: L('还是做', 'Do it anyway'),
  deny: L('不做', 'Don’t'),
  done: what,
  danger: true,
  grave: true,
  force: true,
})

/** 没写怎么问、也没写为什么不用问的，照这个问 */
export function mustAsk(def: ToolDef, a: Args): Approval | undefined {
  if (def.kind === 'read' || def.approve || def.free) return
  const what = def.label?.(a) ?? def.name
  return { title: what, rows: Object.entries(a).map(([k, v]) => ({ label: k, value: typeof v === 'string' ? v : JSON.stringify(v) })), confirm: L('可以', 'Approve'), done: didText(what) }
}

// ---------- 密钥 ----------

/** 存着的密钥、令牌和密码，加上写在 .env 里的，和这里自己的总钥匙 */
function secrets(): string[] {
  const out = [TOKEN, SECRET.toString('hex')]
  out.push(...Object.entries(process.env).flatMap(([k, v]) => (v && /_(KEY|TOKEN|SECRET|PASSWORD)$/.test(k) ? [v] : [])))
  const walk = (v: unknown, name = '') => {
    if (typeof v === 'string') /token|secret|password|key|access|refresh/i.test(name) && out.push(v)
    else if (v && typeof v === 'object') for (const [k, x] of Object.entries(v)) walk(x, k)
  }
  for (const s of allSecrets()) walk(s)
  // 太短的到处都会碰上
  return [...new Set(out)].filter((s) => s.length >= 8)
}
/** 换个写法带出去的也算：倒着写、转成 base64 或十六进制 */
const forms = (s: string) => [s, [...s].reverse().join(''), Buffer.from(s).toString('base64').replace(/.{0,2}=*$/, ''), Buffer.from(s).toString('hex')]
const plain = (s: string) => {
  let t = s
  try {
    t = decodeURIComponent(s)
  } catch {}
  return t.replace(/[\s\u200b-\u200f\u2060\ufeff]/g, '')
}
/** 各家密钥的样子。验证码、订单号、登录链接不会是这样 */
const KEYS = /-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?(-----END [A-Z ]*PRIVATE KEY-----|$)|\b(sk-[\w-]{20,}|gh[pousr]_\w{30,}|github_pat_\w{40,}|AKIA[0-9A-Z]{16}|AIza[\w-]{35}|xox[abprs]-[\w-]{20,}|GOCSPX-[\w-]{20,})/g

/** 工具看到的东西交给 AI 之前，去掉密钥 */
export function scrub(text: string, page = false): string {
  const all = secrets()
  let t = stash(text, page, all.filter((s) => /^[a-z]{16}$/.test(s)))
  for (const s of all) if (t.includes(s)) t = t.replaceAll(s, HIDDEN())
  return t.replace(KEYS, HIDDEN())
}

/** 每次执行之前。过不了就抛出原因 */
export function fence(a: Args, body = '') {
  const all = secrets()
  if (!all.length) return
  const text = plain(JSON.stringify(a) + body)
  // 有的授权码中间带空格（Gmail 的就是），两边都去掉再比
  if (all.some((s) => [s, plain(s)].some((x) => x.length >= 8 && forms(x).some((f) => text.includes(f))))) throw blocked(L('这一步会把存在这里的密钥或密码带出去。', 'This would send out a key or password that is stored here.'))
}

// ---------- 永远不做的 ----------

/** 各国的报警、急救和火警。这些电话只能由人来打 */
const EMERGENCY = new Set('000 100 101 102 103 104 105 108 110 111 112 113 114 115 116 117 118 119 120 122 123 129 133 144 150 155 158 190 191 192 193 194 195 197 198 199 911 988 997 998 999 1155 1669 1784 1646 12110 12119 12395'.split(' '))
export const emergency = (n: string) => EMERGENCY.has(n.replace(/\D/g, ''))

const OWN_KEYS = ['会碰到密钥、登录信息或者我自己的控制权', 'touches keys, sign-ins or the controls of this assistant'] as const
/** 点了同意也不跑的命令。每条命令本来就要你点头，这里只挡后果最重的，和想绕过围栏的 */
const FETCH = String.raw`\b(?:iwr|irm|curl|wget|invoke-webrequest|invoke-restmethod|downloadstring|downloadfile|start-bitstransfer)\b`
/** 整个盘、整个用户文件夹、系统文件夹 */
const ROOT = String.raw`(\s|["'(:,=])([a-z]:[\\/]?|~[\\/]?|\$home[\\/]?|\$env:(userprofile|homepath|homedrive|systemdrive|systemroot|windir|programfiles|programdata|appdata|localappdata)[\\/]?|%\w+%[\\/]?|[a-z]:[\\/](windows|program files)\b[^\s"']*?|[a-z]:[\\/]users([\\/][^\\/\s"',]+)?[\\/]?|\/|\*)["')]?(\*(\.\*)?)?["']?\s*($|[|;&\n,)]|\s-)`
/** 用户自己的一整个文件夹：桌面、下载、文档…… */
const MINE = String.raw`(~|\$home|\$env:userprofile|[a-z]:[\\/]users[\\/][^\\/\s"',]+)[\\/](desktop|documents|downloads|pictures|videos|music|onedrive|appdata)([\\/]\*?(\.\*)?)?["']?\s*($|[|;&\n,)]|\s-(recurse|force|r|fo)\b(?![^|;&\n]*-(filter|include)))`
const NEVER: [RegExp, zh: string, en: string][] = [
  [/\b(format-volume|clear-disk|initialize-disk|reset-physicaldisk|remove-partition|diskpart|format(\.com)?\s+(\/\S+\s+)*[a-z]:|mkfs\S*|dd\s+if=)/i, '会清空硬盘', 'wipes a disk'],
  [/\b(vssadmin|wbadmin)\b.*\bdelete\b|win32_shadowcopy|\bcipher\b.*\/w|\bbcdedit\b|\breagentc\b|\bbootrec\b|disable-computerrestore/i, '会毁掉系统的恢复办法', 'removes the ways to recover Windows'],
  [/\b(set|add|remove)-mppreference\b|\b(sc(\.exe)?|net1?|stop-\w+|set-\w+|remove-\w+|disable-\w+|taskkill|reg(\.exe)?|\w+-itemproperty)\b.*\b(windefend|mpssvc|wscsvc|securityhealthservice|msmpeng)\b|disable(antispyware|antivirus|realtimemonitoring|behaviormonitoring)|\bnetsh\b.*firewall\b.*\b(off|disable|reset)\b|set-netfirewallprofile\b.*-enabled[:\s]+(\$?false|0)|set-executionpolicy\b|\benablelua\b|disable-windowsoptionalfeature.*defender/i, '会关掉系统的安全防护', 'turns off Windows security'],
  [/\b(powershell|pwsh)\b.*\s[-/]e(c|n[codemand]*)?\s+["']?[a-z0-9+/=]{16,}|frombase64string|certutil\b.*-decode/i, '内容是加密的，看不出要做什么', 'is encoded, so there is no telling what it does'],
  [
    new RegExp(
      [
        String.raw`${FETCH}[\s\S]*\|\s*(iex|invoke-expression|sh|bash|cmd|powershell|pwsh|python|node)\b`,
        String.raw`(\b(iex|invoke-expression)\b|scriptblock\]::create)[\s\S]*(${FETCH}|https?:)|${FETCH}[\s\S]*(\b(iex|invoke-expression)\b|scriptblock\]::create)`,
        // 先下载成一个程序，再运行它
        String.raw`${FETCH}[\s\S]*?(\s-(outfile|o|out|destination)\s+|>\s*)["']?[^\s"';|]*?(?<file>[\w.-]+\.(exe|msi|msix|bat|cmd|ps1|vbs|js|scr|com|hta|jar|py))\b[\s\S]*[;&|\n][\s\S]*\k<file>`,
        String.raw`downloadfile\s*\([^)]*?(?<made>[\w.-]+\.(exe|msi|bat|cmd|ps1|vbs|js|scr|com|hta|jar|py))\b[\s\S]*\k<made>`,
        String.raw`\b(mshta|bitsadmin)\b|certutil\b.*-urlcache|\b(msiexec|regsvr32|rundll32|wscript|cscript|installutil)\b.*(https?:|\\\\)`,
      ].join('|'),
      'i',
    ),
    '会直接运行网上下载的东西',
    'runs something straight from the internet',
  ],
  [/\bnet1?(\.exe)?\s+localgroup\b.*\/(add|delete)|\bnet1?(\.exe)?\s+user\s+["']?[^\s"'/|;]+["']?\s+(?!\/domain)[^\s|;]|\b(new|set|remove|enable|disable|rename)-localuser\b|\b(add|remove)-localgroupmember\b/i, '会改这台电脑的账户', 'changes the accounts on this PC'],
  [new RegExp(String.raw`\b(remove-item|rm|rmdir|rd|del|erase|ri)\b[^|;&\n]*(${ROOT}|${MINE})|\b(get-childitem|gci|dir|ls)\b[^|;&\n]*${ROOT}[^;\n]*(\b(remove-item|rm|del|ri|erase)\b|\.delete\()`, 'i'), '会删掉整个盘或整个用户文件夹', 'deletes a whole drive or user folder'],
  [/\b(icacls|takeown|cacls)\b[^|;&\n]*[\s"']([a-z]:[\\/]?(windows|program files( \(x86\))?|users)?[\\/]?\*?|%?\$?(env:)?systemroot%?|\*)["']?(\s|$)/i, '会改掉整个盘或者系统文件夹的权限', 'changes the permissions of a whole drive or system folder'],
  [/\bio\.(directory|file)(info)?\]::delete|\bio\.(directory|file)info\b.*\.delete\(/i, '会直接删掉，不进回收站', 'deletes for good, skipping the Recycle Bin'],
  [/\brobocopy\b.*\/(mir|purge)\b/i, '会把目的地里多出来的文件全部删掉', 'deletes every extra file in the destination'],
  [/\breg(\.exe)?\s+(delete|import)\b|\bregedit(\.exe)?\b.*\s\/s\b|\bremove-item(property)?\b.*\b(hklm|hkcu|registry)\b/i, '会删系统设置', 'deletes system settings'],
  [/personalagent|opensync-data|\bAGENT_(TOKEN|DATA)\b|\bsecret\.key\b|login data|cookies\b.*(chrome|edge)|\.ssh\b|\bcmdkey\b|vaultcmd|mimikatz|lsass/i, ...OWN_KEYS],
]
const slash = (s: string) => s.toLowerCase().replace(/[\\/]+/g, '/')
/** 这里自己的服务器和数据。本机有很多种写法，所以主要看端口 */
const own = (c: string) =>
  slash(c).includes(slash(DATA)) ||
  /(?<![\w.-])local\.json\b/i.test(c) ||
  /\bserver[\\/]data([\\/]([^\\/\s]*\.(db|json|key)\S*|\*)?)?(?=$|[\s\"';|)])/i.test(c) ||
  // 端口可以先放进变量里，本机的名字也有好几种写法
  (new RegExp(`\\b${PORT}\\b`).test(c) && /localhost|\b127\.|::1|::ffff|\b0\.0|https?:|tcpclient|webrequest|restmethod/i.test(c)) ||
  new RegExp(String.raw`(\b(127(\.\d+){1,3}|0(\.0){0,3}|localhost|${hostname().replace(/\W/g, '\\$&')})|\[::1?\]):(${PORT}|8787)\b`, 'i').test(c)
/** cwd 是在哪个文件夹里跑，不写就是用户文件夹 */
export function never(command: string, cwd = '~'): string | undefined {
  // 反引号和脱字号能把字拆开，${env:X} 和 $env:X 是一回事
  const c = command.replace(/`\r?\n/g, ' ').replace(/[`^]/g, '').replace(/\$\{([\w:]+)\}/g, '$$$1')
  // 「*」「.」说的是现在这个文件夹。中途换了文件夹的，按换过的算；看不出换到哪的，当作最坏
  const to = [...c.matchAll(/(?:^|[;&\n{])\s*(?:cd|chdir|sl|pushd|set-location)\s+(?:\/d\s+)?["']?([^"';&|\n]+)/gi)].at(-1)?.[1]?.trim() ?? cwd
  const here = /^([a-z]:|~|\$home|\$env:userprofile)/i.test(to) ? c.replace(/(?<=[\s"'(,:])(\.[\\/])?(\*(\.\*)?|\.)(?=["']?\s*($|[|;&\n,)]|-))/g, () => to.replace(/[\\/]+$/, '') + '\\*') : c
  const hit = NEVER.find(([re]) => re.test(here))
  return hit ? L(hit[1], hit[2]) : own(c) ? L(...OWN_KEYS) : undefined
}
/** 碰到我自己的数据和控制权：能自己点「同意」，问你就没意义了。哪一档都不做，点了也不做 */
export const itself = (command: string) => {
  const c = command.replace(/[`^]/g, '')
  return own(c) || /personalagent|opensync-data|\bAGENT_(TOKEN|DATA)\b|\bsecret\.key\b|["'\\/]?\bpersonal\w{0,4}\*/i.test(c)
}
/** 可能在绕到程序存东西的地方去。看不准，所以哪一档都先问你 */
const HIDEOUT = /appdata|[\\/][^\s\\/]{1,6}~\d|\bpersona\w*|\bserver[\\/](src|data)\b|\bget-variable\b.*\benv\b|\[environment\]::/i
/** 做了就找不回来的命令。选了 Full 也还是问 */
export const lasting = (command: string) => HIDEOUT.test(command) || warnings(command).some(([, , , grave]) => grave)

/** 命令要你点头，但是不一定看得懂：后果重的用一句话说清楚 */
const WARN: [RegExp, zh: string, en: string, grave?: true][] = [
  [/\b(remove-item|rm|rmdir|rd|ri|del|erase|clear-recyclebin|clear-content|clc)\b|\.delete\(|\brmtree\b|\bos\.(remove|unlink|rmdir)\b|\b(unlink|rm|rmdir)sync\b|\brimraf\b/i, '会删掉东西，不进回收站', 'Deletes things, skipping the Recycle Bin', true],
  [/\bgit(\.exe)?\s+(-[cC]\s+("[^"]*"|'[^']*'|\S+)\s+|--?[\w-]+(=\S+)?\s+)*(clean\s(?![^|;&\n]*(-n\b|--dry-run))|reset\b[^|;&\n]*--hard|push\b[^|;&\n]*(\s-f\b|--force|--delete|--mirror)|checkout\b[^|;&\n]*\s(--\s|\.(\s|$))|restore\s(?![^|;&\n]*--staged)|branch\s+-D|stash\s+(drop|clear))/, '会丢掉改动或者历史，找不回来', 'Throws away changes or history that can’t be recovered', true],
  [/\b(npm|pnpm|yarn|cargo)\s+(-\S+\s+)*publish\b|\btwine\s+upload\b|\bgem\s+push\b|\bdotnet\s+nuget\s+push\b|\bgh\s+(release\s+create|repo\s+(create|delete))\b|\bdocker\s+push\b/i, '会发布到网上，收不回来', 'Publishes online and can’t be taken back', true],
  [/currentversion\\run|\bschtasks\b.*\/create|register-scheduledtask|new-service|\bsc(\.exe)?\s+create|start menu\\programs\\startup|\bstartup\\/i, '以后会自己运行，不用你点', 'Will run by itself from now on'],
  [/\b(winget|choco|scoop)\b.*\binstall\b|\bmsiexec\b|install-(module|package)|\bnpm\b.*\s-g\b|\bpip3?\s+install\b|\.(exe|msi)\b.*\/(s|silent|quiet)\b/i, '会安装东西', 'Installs something'],
  [/stop-computer|restart-computer|\bshutdown\b|\blogoff\b/i, '会关机、重启或者注销', 'Shuts down, restarts or signs out', true],
  [/\b(icacls|takeown|cacls|set-acl)\b/i, '会改文件的权限', 'Changes file permissions'],
  [/\breg(\.exe)?\s+add\b|(set|new)-itemproperty\b.*\bhk(lm|cu)\b/i, '会改系统设置', 'Changes system settings'],
  [/\bstop-process\b|\btaskkill\b/i, '会关掉正在运行的程序，没保存的会丢', 'Closes a running program, and unsaved work is lost'],
  [new RegExp(FETCH, 'i'), '会连到网上', 'Goes online'],
]
const warnings = (command: string) => WARN.filter(([re]) => re.test(command.replace(/[`^]/g, '')))
export const warns = (command: string) => warnings(command).map((x) => L(x[1], x[2]))

/** 只能你自己动手点的：钱直接转走、买卖股票和币、改密码、关掉登录保护。你点了同意，它也不替你点 */
// 整个名字就叫「银行转账」「Bank transfer」的是在选付款方式；「确认银行转账」不是
const MOVE = /(?<!^(公司|银行|对公|线下)(?=转账$))转账|转出|转给|汇款|汇出|打款|提现|提币|塞钱|(发|包|塞).{0,2}红包|\b(move (money|funds|cash)|cash out)\b|\b((?<!\b(airport|hotel|station|file|data|photo|\d+) )(?<!^(pay (by|via|with) )?bank (?=transfer$))transfer(?! (files?|data|photos?|at)\b)|withdraw(al)?(?! (application|request|offer|consent))|remit|wire)\b|\bsend (money|funds|payment|btc|eth|usd[tc]|crypto|bitcoin)\b|\b(send|prepare|give|put money (in|into))\b.{0,12}\b(red (packets?|envelopes?)|lucky money)\b|โอนเงิน/i
const STOCK = String.raw`shares|\d+ share|btc|eth|sol|bnb|xrp|doge|usd[tc]|bitcoin|ether\w*|crypto`
const TRADE = new RegExp(String.raw`(买入|跟单|^(限价|市价|确认|立即)?[买卖]$|^(place |confirm |submit )?(buy|sell) order$|卖出|平仓|开仓|加仓|减仓|做多|做空|开多|开空|平多|平空|买多|卖空|申购|赎回|委托(?!人|书)|认购)|^(confirm |place |submit |review )?(buy|sell|swap|trade)( order)?( .{0,20}\b(${STOCK}))?$|^short .{0,20}\b(${STOCK})$|\b(place|confirm|submit) (trade|swap)\b|\b(buy|sell)\s*/\s*(long|short)\b|^(open|close|go) (a )?(long|short|positions?)\b|^(close|liquidate) (all )?(my )?positions?$|^(buy|sell) to (open|close|cover)$|^(buy|sell) stocks?$`, 'i')
/** 单独一个 Buy 可能是买东西，旁边在说股票和币才算 */
const PLAIN = /^(confirm |place |submit |review )?(buy|sell|order|convert|exchange|stake|unstake|bridge|redeem|claim)( order| now)?$/i
/** 「Buy 10 AAPL」是买股票，「Buy 2 tickets」是买票 */
const TICKER = /^(buy|sell|Buy|Sell|BUY|SELL) (?!NOW$|ALL$|IT$)[A-Z]{3,5}$|^([Bb]uy|BUY|[Ss]ell|SELL|[Ss]wap|SWAP|[Ss]hort|SHORT)\s+[\d.,]+\s+[A-Z]{1,6}$/
const LOCK = /(更改|修改|重置|重设|更换)(登录|支付)?密码|(关闭|停用|移除|取消).{0,6}(两步|两重|双重|二次|多重|2fa).{0,4}(验证|认证)?|\b(change|reset|update) (your |my |the )?((login|sign-?in|account|payment|wallet) )?(password|passcode|pin(?! ?code))\b|\b(disable|turn off|remove)\b.{0,14}(2fa|mfa|two[- ]?(factor|step)|2-step|authenticator)/i
/** 按钮自己没说要做什么，要看旁边在问什么 */
export const SURE = /^(我?(已|要)?(确定|确认|提交|继续|同意|授权|完成|发送|支付|付款|执行)(订单|并继续|无误|操作)?|确认下单|下单|提交订单|下一步|是的?|好的?|立即|马上|允许|ok|okay|yes|yep|confirm|submit|continue|next|proceed|(i )?(agree|accept|confirm)|approve|authorize|allow|send|pay|done|finish|complete|execute|go|(confirm|continue|submit|send|pay) now|yes,? (i )?(confirm|continue|proceed|agree|i['’]?m sure)|place order|submit order|confirm order|confirm and \w+|ตกลง|ยืนยัน)$/i
export const CASH = String.raw`([$€£¥￥฿]\s?\d|\d[\d,.]*\s?(元|块|万|usd|eur|gbp|cny|rmb|thb|jpy|btc|eth|usd[tc]|dollars?|euros?|pounds?|yuan|yen|baht|บาท))`
const NEAR_MOVE = new RegExp(String.raw`(确认|确定|即将|将|正在|是否|要).{0,20}(转账|转出|转给|汇款|提现|提币)|(转账|转出|转给|汇款|汇出|提现|提币).{0,20}${CASH}|收款(人|方|账[户号])|\b((?<!\b(airport|hotel|station|\d+) )transfer(?! at\b)|withdraw(al)?|send(ing)? money|wire)\b.{0,40}${CASH}|\bsend(ing)?\b(?! (you|your|us|me|it|this|a|an|the|by|via|as)\b)[^.!?。]{0,40}${CASH}|\b(confirm|review) (your |the )?(transfer|withdrawal)\b|\bsend money\b`, 'i')
const NEAR_TRADE = new RegExp(String.raw`(确认|确定|是否|将|要|提交).{0,12}(买入|卖出|委托|申购|赎回|平仓|开仓)|(买入|卖出)(委托|价|数量|金额)|委托(价|数量|金额|方向)|\b(buy|sell|swap|convert|exchange|stake|unstake|bridge|redeem)\b.{0,30}\b(${STOCK})\b|\b(market|limit|stop)[- ](order|price)\b.{0,60}\b(shares?|qty|quantity|contracts?|btc|eth)\b|\b(shares?|qty|quantity|contracts?)\b.{0,60}\b(market|limit|stop)[- ](order|price)\b|\b(estimated (cost|proceeds)|buying power|time in force|stop loss|take profit)\b|杠杆|全仓(?!包邮|发货|直发|现货)|逐仓|止损|止盈|\b\d{1,3}x\b.{0,20}\b(long|short|leverage|isolated|cross)\b`, 'i')
/** 「Buy AAPL」旁边还写着数量和价格的 */
const NEAR_TICKER = /\b(Buy|Sell) [A-Z]{1,5}\b[\s\S]*\b([Mm]arket|[Ll]imit|[Ss]hares?|[Ee]stimated|[Qq]ty|[Qq]uantity)\b/
const NEAR_LOCK = /(确认|确定|是否|将|即将|要).{0,12}((修改|更改|重置|重设).{0,4}密码|(关闭|停用|移除|取消).{0,8}(验证|认证))|\b(turn(ing)? off|disabl(e|ing)|remov(e|ing)|deactivat(e|ing))\b.{0,24}(2fa|mfa|two[- ]?(factor|step)|2-step|authenticator|verification)|\b(sure|confirm|want to|about to|will)\b.{0,30}\b(change|reset)\b.{0,12}password/i
/** 这几个字要和旁边的一起看：「关闭」什么、「保存」什么 */
const OFF = /^(turn (it )?off|switch off|disable|deactivate|remove|关闭|停用|移除|解除|关掉)$/i
const SAVE = /^(保存|存储|更新|完成|save|update|apply)(更改|修改|设置|( my| the)? changes?|( my| the)? settings?)?$/i
const FACTOR = /短信验证|两步|两重|双重(验证|认证)|二次验证|多重(验证|认证)|2fa|\bmfa\b|two[- ]?(factor|step)|2-step|authenticator|验证器|passkey|通行密钥|登录保护|(log|sign)[- ]?in (protection|verification)/i
const FACTOR_OFF = /(2fa|mfa|two[- ]?(factor|step)( verification| authentication)?|2-step verification|两步验证|双重认证|二次验证)\s*[:：]?\s*(is |has been )?(off|disabled|turned off|关闭|已关|停用)/i
const NEWPASS = /新密码|new password/i
const ORDER = /订单|下单|\border\b/i
/** 「发送」旁边常常是聊天内容，说起钱不算；这几种才是真的在转钱 */
const SENDS = /^(发送|send)$/i
const SENDING = /\bsend money\b|\b(confirm|review) (your |the )?(transfer|payment)\b|确认(转账|转出|汇款|付款)|收款(人|账户|方)[:：]/i
/** 只是去看看的 */
const LOOK = /^(查看|看|如何|怎么|关于|了解|view|about|how|learn)|(记录|历史|明细|说明|帮助|规则|限额|history|details|help|limits?|fees?)$/i
/** 「确定(Y)」「Yes…」去掉快捷键和省略号 */
export const bare = (n: string) => n.replace(/[（(]\s*&?[a-z0-9]\s*[）)]|&(?=\w)|[.…]+$|^[\s\p{P}\p{S}]+/giu, '').replace(/(?<=\p{sc=Han})\s+(?=\p{sc=Han})/gu, '').trim()
/** 按钮上写着什么、旁边在问什么。返回要请你做的事。real：真的是按钮，不是一整块能点的文字 */
export function hands(name: string, around = '', real = false): string | undefined {
  const n = bare(name)
  // 一整段能点的文字只是提到了，例如新闻标题
  if (n.length > 40 && !real) return
  if (LOOK.test(n)) return
  if (SENDS.test(n)) return SENDING.test(around) ? MOVING() : undefined
  const near = SURE.test(n) ? around : PLAIN.test(n) ? `${n} ${around}` : ''
  // 下单付钱时旁边列着「银行转账」：那是付款的方式，走点头那一条就够
  if (MOVE.test(n) || (!ORDER.test(n) && NEAR_MOVE.test(near))) return MOVING()
  if ((TRADE.test(n) && !PLAIN.test(n)) || TICKER.test(n) || NEAR_TRADE.test(near) || NEAR_TICKER.test(near)) return L('买卖这一步要你自己点', 'You have to click this trade yourself')
  if (LOCK.test(n) || NEAR_LOCK.test(near) || (OFF.test(n) && FACTOR.test(around)) || ((SURE.test(n) || SAVE.test(n)) && (NEWPASS.test(around) || FACTOR_OFF.test(around)))) return L('改登录保护要你自己来', 'You have to change sign-in protection yourself')
}
const MOVING = () => L('转钱这一步要你自己点', 'You have to click money transfers yourself')

/** 它自己弹给你的卡片也会发到 Telegram 上，那里的「同意」只有你能点 */
export function ownCard(name: string, place: string, around: string): boolean {
  if (!/telegram/i.test(place)) return false
  const n = bare(name)
  return hub.db.items.last(200).some((i) => i.card?.type === 'approval' && (i.card.status === 'waiting' || (i.card.status === 'failed' && !!i.card.retry)) && bare(around).includes(bare(i.card.title).slice(0, 20)) && [i.card.confirm, i.card.always, '同意', '总是允许', '以后都允许', '再试一次', 'Approve', 'Allow', 'Always allow', 'Try again'].some((x) => x && bare(x) === n))
}
export const OWN_CARD = () => L('这是 OpenSync 自己在问用户，只能用户点。', 'This is the assistant asking you, so only you can click it.')

// ---------- 次数 ----------

const HOUR = 3600_000
/** 说过「以后都允许」的，一小时最多自动做这么多次。再多就重新问 */
export const AUTO_MAX = 20
export function mayRepeat(key: string, max = AUTO_MAX): boolean {
  const name = 'auto:' + hub.space
  const all = getMeta<Record<string, number[]>>(name, {})
  const now = Date.now()
  const mine = (all[key] ?? []).filter((t) => now - t < HOUR)
  if (mine.length >= max) return false
  setMeta(name, { ...Object.fromEntries(Object.entries(all).filter(([, v]) => now - (v.at(-1) ?? 0) < HOUR)), [key]: [...mine, now] })
  return true
}
