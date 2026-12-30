import { current, dropPass, real } from '../agent/pass.ts'
import { t, type ToolDef } from '../agent/tool.ts'
import { giveUp, onPc } from '../connectors/auto.ts'
import { connect } from '../connectors/index.ts'
import { linkState } from '../agent/engine.ts'
import { Friendly, hub } from '../hub.ts'
import { L } from '../lang.ts'
import { away, pc } from '../pc.ts'

export const linkTools: ToolDef[] = [
  {
    name: 'connect_finish',
    description: '用户点了「同意，你来连」以后，把在网站上建好的内容填回来，连上那个服务。密钥填你看到的代号，例如 〔密钥1〕。实在连不成，就填 failed 写明卡在哪里。没有收到那个同意时不能用。',
    parameters: t.obj({ service: t.str('服务的编号，例如 gmail'), fields: t.list(t.obj({ id: t.str('哪一格，例如 email、password、token、clientId'), value: t.str('内容，或者代号') }, ['id', 'value']), '要填的每一格'), failed: t.str('没连成时填：卡在哪里，一句话，给用户看') }, ['service']),
    kind: 'write',
    free: '用户刚在连接弹窗里点了同意，只能连那一个服务',
    looks: true,
    label: () => L('连上它', 'Connect it'),
    async run(a) {
      const p = current()
      if (!p || p.id !== a.service) throw new Friendly('用户没有同意你自己去连这个服务，或者已经过了时间。直接用要用的工具，系统会弹出连接卡片。')
      const name = hub.entry(p.id)?.name ?? p.id
      if (a.failed) {
        giveUp(p.id, a.failed.slice(0, 120))
        return '记下了。卡片上已经写明原因，用户可以自己填，也可以让你再试。用一两句话告诉用户卡在哪里。'
      }
      const fields = Object.fromEntries((a.fields ?? []).map((f: { id: string; value: string }) => [f.id, real(f.value)]))
      const r = await connect(p.id, { granted: p.granted, fields }, { origin: '', local: !away(), off: () => !!p.off })
      if (p.off) throw new Friendly('用户停掉了这次连接，没有连。不要再试。')
      if (!r.ok) {
        hub.setLink(p.id, { status: hub.connector(p.id)?.status === 'on' ? 'on' : 'connecting', error: undefined })
        linkState(p.id, { status: 'connecting', error: undefined })
        throw new Friendly(`${r.error}${r.field ? `（${r.field} 这一格）` : ''} 看清楚再试；不行就填 failed。`)
      }
      if (r.authUrl && onPc() && hub.entry(p.id)?.auth === 'oauth') {
        // 要不要给权限，最后一下由用户自己点：程序打开授权页，它的活到这里就完了
        dropPass()
        const opened = await pc('open', { url: r.authUrl }, { ms: 20_000 }).then(() => true, () => false)
        return `填对了。${opened ? '授权页已经在用户的浏览器里打开了' : `授权页没能自己打开，把它写成链接给用户点：${r.authUrl}`}。用一句话请用户在那一页点「允许」，每一项都勾上，然后就结束这一轮：不要替用户点，也不用等，连上以后系统会接着做原来的事。`
      }
      if (r.authUrl) {
        p.client = new URL(r.authUrl).searchParams.get('client_id') ?? undefined
        return `填对了。还差一步：在刚才那个浏览器里打开 ${r.authUrl} ，照用户选好的权限点允许或同意（要登录就请用户登录）。页面说连上了就好了，不用再调用 connect_finish。`
      }
      return `${name} 连上了。说一句连好了就行；用户原来要办的事系统会接着做，结果马上给你，不要再查一次。`
    },
  },
]
