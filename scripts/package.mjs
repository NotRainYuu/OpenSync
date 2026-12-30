// 打包 Windows 版：编译程序，加上服务器和一份 Node，压成一个 zip。
// 用法：node scripts/package.mjs        做好的在 dist/
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '..')
const version = JSON.parse(readFileSync(join(root, 'server/package.json'), 'utf8')).version
const exe = join(root, 'windows/target/release/OpenSync.exe')
if (!process.version.startsWith('v24.') || process.arch !== 'x64') throw new Error(`Run this with 64-bit Node 24, not ${process.version} ${process.arch}: it goes into the package.`)

// 程序里会留下源文件的位置（出错时显示用），不带上这台电脑的文件夹名字。两条都对得上时，后面的算数
const flags = [[homedir(), '~'], [root, 'opensync']].map(([from, to]) => `--remap-path-prefix=${from}=${to}`)
execFileSync('cargo', ['build', '--release', '--locked'], { cwd: join(root, 'windows'), stdio: 'inherit', env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f') } })

const name = `OpenSync-${version}-windows-x64`
const out = join(root, 'dist', name)
rmSync(out, { recursive: true, force: true })
mkdirSync(join(out, 'runtime'), { recursive: true })
writeFileSync(join(out, 'OpenSync.exe'), scrub(readFileSync(exe)))
cpSync(process.execPath, join(out, 'runtime/node.exe'))
for (const f of ['package.json', 'package-lock.json', 'src', 'deploy']) cpSync(join(root, 'server', f), join(out, 'server', f), { recursive: true })
execFileSync('npm ci --omit=dev --no-audit --no-fund', { cwd: join(out, 'server'), stdio: 'inherit', shell: true })
cpSync(join(root, 'LICENSE'), join(out, 'LICENSE.txt'))
writeFileSync(join(out, 'README.txt'), readme(), 'utf8')
writeFileSync(join(out, 'THIRD-PARTY.txt'), notices(), 'utf8')

const zip = join(root, 'dist', name + '.zip')
rmSync(zip, { force: true })
// Windows 自带的 tar 会写 zip
execFileSync('C:\\Windows\\System32\\tar.exe', ['-a', '-c', '-f', zip, '-C', join(root, 'dist'), name], { stdio: 'inherit' })
const sum = createHash('sha256').update(readFileSync(zip)).digest('hex')
writeFileSync(zip + '.sha256', `${sum}  ${name}.zip\n`)
console.log(`${zip}\n${(statSync(zip).size / 1e6).toFixed(1)} MB\nSHA-256 ${sum}`)

/** C 写的库不听上面那两条，编译完再把用户名盖掉。长度不变，程序照常用 */
function scrub(exe) {
  const user = homedir().split('\\').at(-1)
  for (const code of ['utf8', 'utf16le']) for (const tail of ['\\', '/']) {
    const find = Buffer.from('\\Users\\' + user + tail, code)
    const put = Buffer.from('\\Users\\' + 'x'.repeat(Buffer.byteLength(user, code) / (code === 'utf8' ? 1 : 2)) + tail, code)
    for (let i = exe.indexOf(find); i >= 0; i = exe.indexOf(find, i + find.length)) put.copy(exe, i)
  }
  return exe
}
function readme() {
  return `OpenSync ${version}\r\n\r\nOpen OpenSync.exe. Keep the files in this folder together.\r\nThen go to Settings > AI and add your API key.\r\nYour data is in %LOCALAPPDATA%\\PersonalAgent and stays there when you replace this folder with a newer version.\r\n\r\n打开 OpenSync.exe，这个文件夹里的东西要放在一起。\r\n然后到 设置 > AI 填上密钥。\r\n你的数据在 %LOCALAPPDATA%\\PersonalAgent，换新版时不会丢。\r\n\r\nhttps://github.com/NotRainYuu/OpenSync\r\n`
}
/** 用到的别人的代码，和它们的许可全文。一样的全文只写一次 */
function notices() {
  const texts = new Map()
  const add = (id, license, dir) => {
    const files = existsSync(dir) ? readdirSync(dir).filter((f) => /^(licen[cs]e|copying|notice|unlicense)/i.test(f) && statSync(join(dir, f)).isFile()) : []
    const body = files.map((f) => readFileSync(join(dir, f), 'utf8').trim()).join('\n\n') || `(${license || 'license not stated'}; no license file in the package)`
    texts.set(body, [...(texts.get(body) ?? []), `${id}${license ? ` (${license})` : ''}`])
  }
  const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-msvc', '--locked'], { cwd: join(root, 'windows'), maxBuffer: 1 << 28 }))
  const used = new Set()
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]))
  const walk = (id) => {
    if (used.has(id)) return
    used.add(id)
    // 只在编译时用的不在程序里
    for (const d of nodes.get(id)?.deps ?? []) if (d.dep_kinds.some((k) => k.kind === null)) walk(d.pkg)
  }
  walk(meta.resolve.root)
  for (const p of meta.packages) if (used.has(p.id) && p.source) add(`${p.name} ${p.version}`, p.license, resolve(p.manifest_path, '..'))
  const lock = JSON.parse(readFileSync(join(root, 'server/package-lock.json'), 'utf8')).packages
  for (const [path, p] of Object.entries(lock)) if (path && !p.dev && existsSync(join(out, 'server', path))) add(`${path.replace(/^.*node_modules\//, '')} ${p.version}`, p.license, join(out, 'server', path))
  const list = [...texts].map(([body, who]) => `${who.sort().join('\n')}\n\n${body}\n`)
  return [`OpenSync is made with the following open-source packages.\n\nrustc and the Rust standard library (MIT OR Apache-2.0), https://github.com/rust-lang/rust\nNode.js ${process.version}: MIT and others, https://github.com/nodejs/node/blob/${process.version}/LICENSE\n`, ...list].join('\n' + '='.repeat(80) + '\n\n').replaceAll(homedir(), '~')
}
