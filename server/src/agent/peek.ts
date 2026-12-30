/**
 * 哪些 PowerShell 命令只看不改，可以不问就在后台跑。
 * 一段一段地认：每一段都得是认识的、只看的命令，有一点看不懂就当作要问。电脑那边还会再看一遍它读的是哪里。
 */
const LOOKS = new Set(
  `get-childitem gci ls dir get-item gi get-process gps ps get-service gsv get-date get-location gl pwd get-computerinfo get-ciminstance gcim
  get-volume get-psdrive gdr get-disk get-partition get-physicaldisk get-netadapter get-netipaddress get-nettcpconnection get-netipconfiguration gip get-netroute
  test-path measure-object measure sort-object sort select-object select where-object where format-table ft format-list fl format-wide fw out-string
  group-object group compare-object diff get-filehash get-command gcm get-help get-alias get-package get-appxpackage get-hotfix get-winevent get-eventlog
  get-startapps get-printer get-pnpdevice get-culture get-timezone get-uptime get-counter get-scheduledtask get-host get-variable get-module get-executionpolicy
  resolve-path split-path join-path convertto-json convertto-csv write-output echo write-host set-location cd sl push-location pop-location
  ipconfig systeminfo whoami hostname tasklist netstat tree driverquery where.exe nvidia-smi`.split(/\s+/),
)
/** 会把文件里的字念出来的。只准指名道姓地读一个文件，不能一片一片地读 */
const READS = new Set('get-content gc cat type select-string sls findstr'.split(' '))
/** 别的程序：只有这几种用法是看 */
const TOOLS: RegExp[] = [
  /^git (-C \S+ )?(--no-pager )?(status|log|show|diff|blame|describe|rev-parse|ls-files|shortlog|branch( (-a|-r|-v|-vv|--list|--all))*$|remote( -v)?$|tag( (-l|--list))?$|stash list|config (--get|--list|-l))\b/,
  /^(node|npm|pnpm|yarn|bun|python|py|pip|pip3|cargo|rustc|rustup|go|java|javac|dotnet|docker|git|gh|code|ffmpeg|adb|flutter|deno|uv) (-v|-V|--version|version|-version)$/,
  /^(npm|pnpm|yarn) (ls|list|outdated|view|why)\b/i,
  /^pip3? (list|show|freeze|check)\b/i,
  /^cargo (tree|metadata)\b/i,
  /^docker (ps|images|stats --no-stream|logs|inspect|version|info)\b/i,
  /^docker compose (ps|logs|ls)\b/i,
  /^winget (list|search|show)\b/i,
  /^adb (devices|version)\b/i,
  /^gh (pr|issue|run|repo|release) (list|view|status|checks)\b/i,
  /^dotnet --(info|list-sdks|list-runtimes)$/i,
]
/** 用在算式里、不会改动东西的 */
const METHODS = /\.(add(days|hours|minutes|months|years|seconds)|tostring|substring|split|trim|trimstart|trimend|tolower|toupper|replace|startswith|endswith|contains|indexof|padleft|padright|gettype)\(/gi

export function peeks(command: string): boolean {
  // 续行、反引号能把字拆开；网络地址会连出去；流写进文件就是改动
  if (/`|\\\\|https?:|env:|-(computername|cimsession|session|credential|online|wait|outvariable|pipelinevariable|asjob)\b/i.test(command)) return false
  if (command.length > 1500) return false
  let c = command.replace(/2>\s*(&1|\$null)/g, ' ')
  // 单引号里的是字，双引号里可能还有命令
  if (/"[^"]*\$\([^"]*"/.test(c)) return false
  c = c.replace(/'[^'\n]*'/g, 'Q').replace(/"[^"\n]*"/g, 'Q').replace(/#[^\n]*/g, '')
  if (/['"]/.test(c)) return false
  c = c.replace(METHODS, '(').replace(/\[(math|datetime|timespan|int|int64|long|double|string|version)\](::\w+)?/gi, ' ')
  if (/>|<|&|::|\[|\]|\.\w+\s*\(|(^|[\s;|({])\.\s/.test(c)) return false
  let first = true
  const parts = c.split(/([|;\n{}()])/)
  for (let i = 0; i < parts.length; i += 2) {
    const piped = parts[i - 1] === '|'
    let s = parts[i]!.trim().replace(/^[$@,]+$/, '').replace(/[@$]$/, '').trim()
    // $x = 后面的
    s = s.replace(/^\$\w+\s*=(?!=)\s*/, '')
    if (!s) continue
    const word = s.split(/\s+/)[0]!.toLowerCase()
    // 条件和算式：$_.CPU -gt 10、-First 5、1MB、Q
    if (/^(\$|-|\.\w|\d[\d.]*\w*($|[\s,/*+-])|q\b|,|\/|\*|\+|%\s*\d)/i.test(s)) {
      // 任何写回去的都不算只看
      if (/=/.test(s) || /\+\+|--/.test(s)) return false
      continue
    }
    if (/^(n|name|l|label|e|expression|width|alignment|format|formatstring|ascending|descending|logname|providername|id|level|starttime|endtime|path)\s*=/i.test(s)) {
      // @{n=...;e=...} 里等号后面还可以是一条命令
      const rest = s.replace(/^\w+\s*=\s*/, '').trim()
      if (rest && !/^(q|\$|[\d.])/i.test(rest)) return false
      continue
    }
    // 「% Delete」会叫每个文件自己去删，所以只认后面跟着花括号的
    if (['%', 'foreach-object', 'foreach', '?'].includes(word)) {
      if (word === '?' ? false : s.toLowerCase() !== word || parts[i + 1] !== '{') return false
      first = false
      continue
    }
    if (READS.has(word)) {
      if (piped || /[*?]|\s-(recurse|include|filter|exclude)\b/i.test(s) || !/\s\S/.test(s)) return false
    } else if (!LOOKS.has(word)) {
      if (!TOOLS.some((re) => re.test(s)) || /\s(-o|--output|--ext-diff|--textconv|-O\S*)\b/.test(s)) return false
    } else if (/^ipconfig\b.*\/(release|renew|flush|register|setclassid)/i.test(s) || (word === 'netstat' && /\s-?\d+$/.test(s))) return false
    first = false
  }
  return !first
}

/** 「以后都允许」只给这几种：在自己的项目里常用、做错了也回得来的，而且只有这一条命令 */
const DAILY = /^(git (add|commit|fetch|pull|switch|checkout|stash|merge)|(npm|pnpm|yarn|bun) (test|run [\w:.-]+|start)|cargo (build|test|check|run|clippy|fmt)|go (build|test|vet|run)|(pytest|python -m pytest)|dotnet (build|test|run)|make|flutter (build|test|run))(?=\s|$)/i
export function daily(command: string): string | undefined {
  const c = command.trim()
  if (/[;|&\n<>`$(){}]/.test(c)) return
  return DAILY.exec(c)?.[0].toLowerCase()
}
