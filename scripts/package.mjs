// 打包 Windows 版。做好的在 dist/：
//   OpenSync-Setup.exe     安装程序，装了会自己更新
//   OpenSync-Portable.exe  一个文件，不用装，不更新，数据放在它旁边
//   update.json            签过名的更新信息，装过的 OpenSync 来看这个
//   SHA256SUMS.txt
// 用法：node scripts/package.mjs
// 没有签名的私钥也能打包，只是那样做出来的不会自己更新。
import { execFileSync } from 'node:child_process'
import { createHash, createPrivateKey, createPublicKey, sign } from 'node:crypto'
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join, relative, resolve } from 'node:path'
import { constants, zstdCompressSync } from 'node:zlib'

const root = resolve(import.meta.dirname, '..')
const version = JSON.parse(readFileSync(join(root, 'server/package.json'), 'utf8')).version
const same = [/^version = "(.+?)"/m.exec(readFileSync(join(root, 'windows/Cargo.toml'), 'utf8'))[1], /VERSION = '(.+?)'/.exec(readFileSync(join(root, 'server/src/config.ts'), 'utf8'))[1]]
if (same.some((v) => v !== version)) throw new Error(`The versions differ: ${version}, ${same.join(', ')}`)
if (!process.version.startsWith('v24.') || process.arch !== 'x64') throw new Error(`Run this with 64-bit Node 24, not ${process.version} ${process.arch}: it goes into the package.`)
/** 改了什么，中英文各一句，新版好了的时候显示。写在 CHANGELOG.md 那一版的头两行 */
export const notes = (() => {
  const part = readFileSync(join(root, 'CHANGELOG.md'), 'utf8').split(/^## /m).find((p) => p.startsWith(version + '\n'))
  const [en, zh] = [...(part ?? '').matchAll(/^> (.+)$/gm)].map((m) => m[1])
  if (!en || !zh) throw new Error(`CHANGELOG.md has no summary lines for ${version}`)
  return { en, zh }
})()

const keyFile = process.env.OPENSYNC_KEY || join(root, '发布密钥/update-key.pem')
const key = existsSync(keyFile) ? createPrivateKey(readFileSync(keyFile)) : undefined
if (key && createPublicKey(key).export({ type: 'spki', format: 'der' }).subarray(-32).toString('hex') !== readFileSync(join(root, 'windows/assets/update-key.pub'), 'utf8').trim()) throw new Error('The signing key does not match windows/assets/update-key.pub')

// 程序里会留下源文件的位置（出错时显示用），不带上这台电脑的文件夹名字。两条都对得上时，后面的算数
const flags = [[homedir(), '~'], [root, 'opensync']].map(([from, to]) => `--remap-path-prefix=${from}=${to}`)
const cargo = (args, more = {}) => execFileSync('cargo', ['build', '--release', '--locked', ...args], { cwd: join(root, 'windows'), stdio: 'inherit', env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join('\x1f'), ...more } })
const built = (name) => scrub(readFileSync(join(root, 'windows/target/release', name)))
/** 同一份代码，编译成安装程序、便携版或卸载程序 */
const shell = (kind, more = {}) => (cargo(['-p', 'opensync-setup'], { OPENSYNC_KIND: kind, ...more }), built('opensync-setup.exe'))

const dist = join(root, 'dist')
const app = join(dist, 'app')
// 只清掉这个脚本自己做的，dist/ 里别的东西不动
for (const f of ['app', 'payload.zst', 'OpenSync-Setup.exe', 'OpenSync-Portable.exe', 'SHA256SUMS.txt', 'update.json', 'notes.md']) rmSync(join(dist, f), { recursive: true, force: true })
mkdirSync(join(app, 'runtime'), { recursive: true })
cargo(['-p', 'opensync'], key ? { OPENSYNC_OFFICIAL: '1' } : {})
writeFileSync(join(app, 'OpenSync.exe'), built('OpenSync.exe'))
writeFileSync(join(app, 'Uninstall.exe'), shell('uninstall'))
cpSync(process.execPath, join(app, 'runtime/node.exe'))
for (const f of ['package.json', 'package-lock.json', 'src', 'deploy']) cpSync(join(root, 'server', f), join(app, 'server', f), { recursive: true })
execFileSync('npm ci --omit=dev --no-audit --no-fund', { cwd: join(app, 'server'), stdio: 'inherit', shell: true })
cpSync(join(root, 'LICENSE'), join(app, 'LICENSE.txt'))
writeFileSync(join(app, 'README.txt'), readme(), 'utf8')
writeFileSync(join(app, 'THIRD-PARTY.txt'), notices(), 'utf8')

// 压成一块：先是目录的长度和目录，后面是一个接一个的文件。setup/src/files.rs 解开它
const list = readdirSync(app, { recursive: true, withFileTypes: true }).filter((f) => f.isFile()).map((f) => join(f.parentPath, f.name)).sort()
const data = list.map((f) => readFileSync(f))
const index = Buffer.from(JSON.stringify({ version, files: list.map((f, i) => [relative(app, f).replaceAll('\\', '/'), data[i].length]) }))
const head = Buffer.alloc(4)
head.writeUInt32LE(index.length)
const whole = Buffer.concat([head, index, ...data])
const payload = join(dist, 'payload.zst')
writeFileSync(payload, zstdCompressSync(whole, { pledgedSrcSize: whole.length, params: { [constants.ZSTD_c_compressionLevel]: 19, [constants.ZSTD_c_windowLog]: 25, [constants.ZSTD_c_checksumFlag]: 1 } }))
const build = createHash('sha256').update(whole).digest('hex').slice(0, 16)
const sums = []
for (const [kind, name] of [['setup', 'OpenSync-Setup.exe'], ['portable', 'OpenSync-Portable.exe']]) {
  const exe = shell(kind, { OPENSYNC_PAYLOAD: payload, OPENSYNC_BUILD: build })
  writeFileSync(join(dist, name), exe)
  sums.push([name, exe.length, createHash('sha256').update(exe).digest('hex')])
}
rmSync(payload)
writeFileSync(join(dist, 'SHA256SUMS.txt'), sums.map(([name, , sum]) => `${sum}  ${name}\n`).join(''))
if (key) {
  const [name, size, sha256] = sums[0]
  const signed = JSON.stringify({ version, url: `https://github.com/NotRainYuu/OpenSync/releases/download/v${version}/${name}`, size, sha256, notes })
  writeFileSync(join(dist, 'update.json'), JSON.stringify({ signed, sig: sign(null, Buffer.from(signed), key).toString('hex') }) + '\n')
}
for (const [name, size, sum] of sums) console.log(`${name}  ${(size / 1e6).toFixed(1)} MB  ${sum}`)
console.log(key ? 'update.json is signed' : 'No signing key: this build will not update itself')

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
  return `OpenSync ${version}\r\n\r\nOpen OpenSync.exe, then go to Settings > AI and add your API key.\r\nInstalled version: your data is in %LOCALAPPDATA%\\PersonalAgent. Portable version: it is in OpenSync-Data\\user, next to OpenSync-Portable.exe.\r\n\r\n打开 OpenSync.exe，到 设置 > AI 填上密钥。\r\n安装版的数据在 %LOCALAPPDATA%\\PersonalAgent。便携版的在 OpenSync-Portable.exe 旁边的 OpenSync-Data\\user。\r\n\r\nhttps://github.com/NotRainYuu/OpenSync\r\n`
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
  for (const [path, p] of Object.entries(lock)) if (path && !p.dev && existsSync(join(app, 'server', path))) add(`${path.replace(/^.*node_modules\//, '')} ${p.version}`, p.license, join(app, 'server', path))
  const list = [...texts].map(([body, who]) => `${who.sort().join('\n')}\n\n${body}\n`)
  return [`OpenSync is made with the following open-source packages.\n\nrustc and the Rust standard library (MIT OR Apache-2.0), https://github.com/rust-lang/rust\nNode.js ${process.version}: MIT and others, https://github.com/nodejs/node/blob/${process.version}/LICENSE\n`, ...list].join('\n' + '='.repeat(80) + '\n\n').replaceAll(homedir(), '~')
}
