// 发布新版：装过 OpenSync 的电脑会在几个小时里自己拿到。
// 用法：先改好三处版本号和 CHANGELOG.md，提交并推送，再 node scripts/package.mjs，试过 dist/ 里的，最后运行这个。
// 不带 --yes 只检查，什么都不传。
import { execFileSync } from 'node:child_process'
import { createHash, createPublicKey, verify } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '..')
const dist = (f) => join(root, 'dist', f)
const repo = 'NotRainYuu/OpenSync'
const gh = (...a) => execFileSync('gh', a, { encoding: 'utf8', cwd: root })

const { signed, sig } = JSON.parse(readFileSync(dist('update.json'), 'utf8'))
const r = JSON.parse(signed)
const raw = Buffer.from(readFileSync(join(root, 'windows/assets/update-key.pub'), 'utf8').trim(), 'hex')
const key = createPublicKey({ key: Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), raw]), type: 'spki', format: 'der' })
const setup = readFileSync(dist('OpenSync-Setup.exe'))
const version = JSON.parse(readFileSync(join(root, 'server/package.json'), 'utf8')).version
const check = (ok, why) => {
  if (!ok) throw new Error(why)
}
check(r.version === version, `dist/ has ${r.version}, the code is ${version}. Run scripts/package.mjs again.`)
check(verify(null, Buffer.from(signed), key, Buffer.from(sig, 'hex')), 'update.json is not signed with the right key')
check(setup.length === r.size && createHash('sha256').update(setup).digest('hex') === r.sha256, 'OpenSync-Setup.exe is not the one in update.json')
const now = JSON.parse(gh('release', 'list', '--repo', repo, '--json', 'tagName')).map((x) => x.tagName)
check(!now.includes('v' + version), `v${version} is already published`)
const part = readFileSync(join(root, 'CHANGELOG.md'), 'utf8').split(/^## /m).find((p) => p.startsWith(version + '\n'))
const body = `${part.slice(version.length).trim()}

### Download

- **OpenSync-Setup.exe**: installs for you alone, no administrator rights, and keeps itself up to date.
- **OpenSync-Portable.exe**: one file, nothing to install. It does not update itself, and its data stays next to it.

Windows 10 (2004) or newer, 64-bit. The programs aren't code-signed yet, so Windows may show "Windows protected your PC": choose **More info**, then **Run anyway**.

\`\`\`
${readFileSync(dist('SHA256SUMS.txt'), 'utf8').trim()}
\`\`\`
`
if (!process.argv.includes('--yes')) {
  console.log(`Ready to publish v${version} to ${repo}. Every installed copy will update to it.\n\n${body}\nRun again with --yes to publish.`)
} else {
  writeFileSync(dist('notes.md'), body)
  // 先做成草稿，文件传齐了再公开，不然有人会在传到一半时来看
  gh('release', 'create', 'v' + version, ...['OpenSync-Setup.exe', 'OpenSync-Portable.exe', 'SHA256SUMS.txt', 'update.json'].map(dist), '--repo', repo, '--draft', '--target', 'main', '--title', `OpenSync ${version}`, '--notes-file', dist('notes.md'))
  gh('release', 'edit', 'v' + version, '--repo', repo, '--draft=false', '--latest')
  console.log(`https://github.com/${repo}/releases/tag/v${version}`)
}
