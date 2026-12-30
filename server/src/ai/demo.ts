import { lang } from '../lang.ts'
import { sleep } from '../util.ts'
import { english } from './demo.en.ts'
import type { Chunk, Provider, Reply, Request, ToolCall } from './types.ts'

export type Say = { text: string; calls?: [name: string, args: object][] }
type Result = Extract<Request['messages'][number]['msg'], { role: 'tool' }>
/** 演到哪了 */
export interface Beat {
  raw: string
  text: string
  now: string
  last?: Result
  got: string
  did: (name: string) => Result | undefined
}

/**
 * 演示用的假 AI：按剧本说话，但工具、卡片、连接、提醒走的是和真 AI 完全一样的流程。
 * 界面上一直写着「演示模式」。
 */
export class Demo implements Provider {
  models = async () => ['demo']

  async stream(req: Request, onChunk: (c: Chunk) => void): Promise<Reply> {
    const say = script(req)
    await sleep(500, req.signal)
    for (const piece of say.text.match(/[\s\S]{1,3}/g) ?? []) {
      onChunk({ type: 'text', text: piece })
      await sleep(22, req.signal)
    }
    const calls: ToolCall[] = (say.calls ?? []).map(([name, args]) => ({ id: 'call_' + crypto.randomUUID().slice(0, 12), name, args: JSON.stringify(args) }))
    return { content: say.text, calls }
  }
}

export const replies = (...r: string[]) => `\n<replies>${JSON.stringify(r)}</replies>`
export const day = (now: string, plus: number) => {
  const d = new Date(now.slice(0, 10) + 'T00:00:00Z')
  d.setUTCDate(d.getUTCDate() + plus)
  return d.toISOString().slice(0, 10)
}

function script(req: Request): Say {
  const msgs = req.messages.map((m) => m.msg)
  const lastUser = msgs.findLastIndex((m) => m.role === 'user')
  const user = msgs[lastUser]
  const raw = user?.role === 'user' ? user.content : ''
  const now = /(\d{4}-\d\d-\d\d \d\d:\d\d)/.exec(raw)?.[1] ?? new Date().toISOString()
  const text = raw.replace(/^\[[^\]]*\]\n/, '')
  /** 这一轮里已经有的工具结果 */
  const results = msgs.slice(lastUser + 1).flatMap((m) => (m.role === 'tool' ? [m] : []))
  const last = results.at(-1)
  const got = last?.content ?? ''
  const did = (name: string) => results.findLast((r) => r.name === name)
  if (lang() === 'en') return english({ raw, text, now, last, got, did }, req)
  const tomorrow = day(now, 1)

  if (raw.startsWith('<event')) {
    if (/之前弹给用户的卡片有结果了/.test(raw)) return { text: '好，这件事也办好了。' + replies('还有什么要处理的', '看看明天的安排') }
    if (/现在去做这件事/.test(raw) && !last) return { text: '', calls: [['calendar_list', { from: now.slice(0, 10), to: now.slice(0, 10), show: true }]] }
    return { text: '早。今天的安排在上面，没有撞上的。' + replies('看看明天的', '今天天气怎么样') }
  }
  if (last && /^用户说先不连/.test(got)) return { text: '好，先不连。你可以直接告诉我内容，我照样能帮你排。' + replies('那我自己说', '先算了') }
  if (last && /^用户不同意|^用户不想打/.test(got)) return { text: '好，先不动。想怎么改？' + replies('换个时间', '先放着') }
  if (last && /没做成|参数不对/.test(got)) return { text: `这一步没成：${got.slice(0, 60)}` }

  // 提醒
  if (/提醒|闹钟|早 ?10 ?分钟/.test(text)) {
    const list = did('list_reminders')?.content ?? ''
    if (did('update_reminder')) return { text: '改好了，早 10 分钟叫你。' + replies('看看都有哪些提醒') }
    if (did('create_reminder')) return { text: '定好了，到点我来叫你。' + replies('改成早 10 分钟', '看看都有哪些提醒') }
    if (/早 ?10 ?分钟/.test(text)) {
      if (!last) return { text: '', calls: [['list_reminders', {}]] }
      // 演示里定的都是明天的
      const [, id, h, m] = /\[(\w+)\][^\n]*?(\d\d):(\d\d)/.exec(list) ?? []
      if (!id) return { text: '现在没有提醒可以改。' }
      return { text: '', calls: [['update_reminder', { id, at: new Date(Date.parse(`${tomorrow}T${h}:${m}:00Z`) - 600_000).toISOString().slice(0, 16) }]] }
    }
    if (/哪些|有什么|看看/.test(text)) return last ? { text: /^\[/.test(got) ? '都在「即将发生」里：\n\n' + got.split('\n').map((l) => '- ' + l.replace(/^\[\w+\] ?/, '')).join('\n') : got } : { text: '', calls: [['list_reminders', {}]] }
    if (last) return { text: '没有定成，换个说法再试试。' }
    const t = /(\d{1,2})[:：点](\d{2})?/.exec(text)
    const at = t ? `${tomorrow}T${t[1]!.padStart(2, '0')}:${t[2] ?? '00'}` : `${tomorrow}T09:00`
    // 「明早 9:30 提醒我去看牙医」记的是「去看牙医」
    const what = /提醒我(?:一声|一下)?[，,：: ]*([^。！？\n]{2,40})/.exec(text)?.[1]?.replace(/[吧呀哦]$/, '') ?? '该出门去看牙医了'
    return { text: '', calls: [['create_reminder', /每天/.test(text) ? { kind: 'task', text: '发我当天日程', at, repeat: 'daily', task: '看今天的日程，告诉用户' } : { kind: 'time', text: what, at }]] }
  }
  // 改牙医的时间：日历 → 打电话
  if (/牙医|3 ?点半|改到/.test(text)) {
    if (did('phone_call')) return { text: /挂断/.test(got) ? '你挂断了，预约没有改。要我晚点再打吗？' + replies('晚点再打', '不用了') : '诊所也同意了，**明天 15:30**。要我提前提醒你出门吗？' + replies('14:55 提醒我', '不用') }
    if (did('calendar_update')) return { text: '日历改好了。诊所那边还不知道，我打个电话过去。', calls: [['phone_call', { name: '微笑牙科', number: '+12025550118', purpose: '把明天 11:00 的预约改到 15:30', language: 'zh-CN', shares: [{ label: '称呼', value: '你在诊所登记的名字' }, { label: '你的电话', value: '尾号 88，用于核对' }] }]] }
    const id = /\[(\w+)\][^\n]*牙医/.exec(did('calendar_list')?.content ?? '')?.[1]
    if (did('calendar_list')) return id ? { text: '', calls: [['calendar_update', { id, start: tomorrow + 'T15:30' }]] } : { text: '明天的日程里没找到牙医。' }
    return { text: '', calls: [['calendar_list', { from: tomorrow, to: tomorrow }]] }
  }
  if (/日程|安排|明天/.test(text)) {
    if (last) return { text: '明天三件事，**上午两件会撞上**：过方案到 11:15，牙医 11:00 就开始，路上还要 25 分钟。' + replies('把牙医改到下午 3 点半', '把会提前半小时', '先放着') }
    return { text: '', calls: [['calendar_list', { from: tomorrow, to: tomorrow, show: true }]] }
  }
  // 买东西：搜 → 选店 → 清单 → 跳到 Grab
  if (/食物|外卖|吃|饿|饮料|零食|买/.test(text)) {
    if (did('hand_off')) return { text: '清单记下了，在 Grab 里付款就行，我看不到你的卡。' }
    if (did('show_basket')) return { text: '好，去 Grab 里下单：', calls: [['hand_off', { app: 'grab', title: '去 Grab 下单 · 海边便利店', note: '付款在 Grab 里完成，我看不到你的卡。' }]] }
    if (did('show_choices')) return { text: '这几样是店里有的，数量你来定。', calls: [['show_basket', { title: '海边便利店', currency: '¥', fee: 4, confirm: '就买这些', items: [{ name: '无糖冰咖啡', price: 9, qty: 2 }, { name: '气泡水', price: 5, qty: 3 }, { name: '海苔薯片', price: 12, qty: 1, note: '大包' }, { name: '芒果干', price: 19, qty: 0 }] }]] }
    if (did('web_search')) return { text: '附近这几家现在能送，**海边便利店最快**：', calls: [['show_choices', { title: '选一家店', options: [{ title: '海边便利店', meta: ['约 20 分钟', '4.9 分'], tag: '最快' }, { title: '鲜市超市', meta: ['约 30 分钟', '4.9 分'], tag: '种类最全' }, { title: '大仓量贩', meta: ['约 45 分钟', '4.8 分'] }] }]] }
    return { text: '', calls: [['web_search', { query: '附近现在能送的便利店和超市' }]] }
  }
  // 邮件：找 → 写回信
  if (/房东|回信|回复|邮件|周四/.test(text)) {
    if (did('mail_send')) return { text: '发出去了。周四早上 8:30 要不要提醒你一声？' + replies('8:30 提醒我', '不用') }
    if (did('mail_search') && /回/.test(text)) return { text: '写好了，要改的话直接在卡片里改。', calls: [['mail_send', { to: 'landlord@example.com', subject: '回复：周四修空调', body: '你好，\n\n周四上午 9 点到 11 点我在家，师傅到了直接按门铃就好。\n\n谢谢', reply_to: 'm1' }]] }
    if (last) return { text: '要紧的有两封：\n\n- **房东**：空调师傅周四上午 9 点到 11 点过来，问你在不在家\n- **微笑牙科**：提醒你明天 11:00 的预约' + replies('回房东说周四在家', '把牙医改到下午 3 点半') }
    return { text: '', calls: [['mail_search', /房东/.test(text) ? { from: '房东' } : { limit: 5 }]] }
  }
  if (/notion|笔记|记到/i.test(text)) {
    if (did('service_call')) return { text: '记到 Notion 了。' + replies('再加一条', '看看明天的安排') }
    if (did('service_tools')) return { text: '', calls: [['service_call', { service: 'notion', tool: 'create_page', summary: '在 Notion 新建页面《购物清单》', args: { title: '购物清单', content: '冰咖啡、气泡水、薯片' } }]] }
    return { text: '', calls: [['service_tools', { service: 'notion' }]] }
  }
  if (/天气|下雨|冷|热/.test(text)) return last ? { text: '今天 **24～30 度，多云，不下雨**，傍晚风有点大。出门带件薄外套就够。' + replies('明天呢', '每天早上 8 点告诉我') } : { text: '', calls: [['weather', { place: '厦门', days: 2 }]] }
  if (/灯|空调|家里/.test(text)) {
    if (did('home_control')) return { text: '客厅灯关了。' + replies('把卧室空调开到 26 度', '看看门锁了没') }
    if (did('home_devices')) return { text: '', calls: [['home_control', { id: 'light.living_room', action: 'off', name: '客厅灯' }]] }
    return { text: '', calls: [['home_devices', {}]] }
  }
  if (/歌|音乐/.test(text)) return last ? { text: '放上了。' + replies('下一首', '暂停') } : { text: '', calls: [['music_play', { query: '傍晚海边的轻音乐', type: 'playlist' }]] }
  if (/打车|去.{1,10}(路|怎么)/.test(text)) return last ? { text: '目的地填好了，点一下就能叫车。' } : { text: '', calls: [['hand_off', { app: 'uber', title: '叫车去微笑牙科', note: '确认上车点后叫车，付款在 Uber 里。', to: '微笑牙科' }]] }
  return { text: '我是演示版，按剧本走，但点的每个按钮都是真的流程。你可以试试这些：' + replies('看看我明天有什么安排', '给我点个食物', '看看我的邮件') }
}
