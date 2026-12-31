import { type ChildProcess, spawn } from 'node:child_process'
import { createInterface } from 'node:readline'

/**
 * 假装是电脑上的 Windows 程序：等服务器派事，替它开官方程序，把说的话传来传去。
 * run 决定开什么：测试里是假的官方程序，手动对接口时是真的。
 */
export function fakePc(url: string, run: (a: any) => { cmd: string; args: string[]; env?: NodeJS.ProcessEnv; cwd?: string } | undefined, check: () => object[] = () => [], login: (id: string) => object = () => ({ state: 'in' })) {
  const headers = { authorization: 'Bearer test-token' }
  const kids = new Map<string, ChildProcess>()
  const opened: any[] = []
  const said: any[] = []
  const post = (path: string, b: object) => fetch(url + path, { method: 'POST', headers, body: JSON.stringify(b) }).catch(() => {})
  const off = new AbortController()
  const ready = (async () => {
    const r = await fetch(url + '/v1/pc/jobs?name=TEST&allow=0', { headers, signal: off.signal })
    void (async () => {
      for await (const l of createInterface({ input: (await import('node:stream')).Readable.fromWeb(r.body as never) })) {
        if (!l.trim()) continue
        const o = JSON.parse(l)
        const ok = (value: object) => post('/v1/pc/result', { id: o.id, ok: true, value })
        if (o.op === 'acc_check') void ok({ accounts: check() })
        else if (o.op === 'acc_login') void ok(login(o.args.account))
        else if (o.op === 'acc_say') {
          said.push(o.args.line)
          kids.get(o.id)?.stdin!.write(JSON.stringify(o.args.line) + '\n')
        } else if (o.op === 'acc_close') kids.get(o.id)?.kill()
        else if (o.op === 'acc_open') {
          opened.push(o.args)
          const how = run(o.args)
          if (!how) {
            void post('/v1/pc/result', { id: o.id, ok: false, code: 'missing', message: '没装' })
            continue
          }
          const pipe = o.args.pipe
          const p = spawn(how.cmd, how.args, { env: how.env, cwd: how.cwd, windowsHide: true })
          kids.set(pipe, p)
          p.stdin!.on('error', () => {})
          let seq = 0
          let line = Promise.resolve<unknown>(0)
          const tell = (b: object) => (line = line.then(() => post('/v1/pc/pipe', { pipe, seq: ++seq, ...b })))
          createInterface({ input: p.stdout! }).on('line', (l) => tell({ lines: [l] }))
          p.stderr!.on('data', (d) => process.env.SHOW && console.error(String(d)))
          p.on('exit', () => (kids.delete(pipe), tell({ end: '' })))
          void ok({})
        }
      }
    })().catch(() => {})
  })()
  return { ready, opened, said, kids, close: () => (off.abort(), kids.forEach((k) => k.kill())) }
}
