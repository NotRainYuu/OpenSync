/**
 * 生成 state.json 和英文的 state.en.json：每种消息和卡片的每个状态都有一份，给界面预览和测试用。
 * 两份的编号、卡片和状态一样，只有写着的字不同。运行：node shared/fixtures/make.ts
 */
import { writeFileSync } from 'node:fs'
import { CATALOG, entry } from '../../server/src/catalog.ts'
import { L, lang, setLang, type Lang } from '../../server/src/lang.ts'
import type { Card, Connector, Item, Prefs, State } from '../../server/src/protocol.ts'

const NOW = new Date(2026, 11, 26, 16, 53).getTime()
const MIN = 60_000
const HOUR = 60 * MIN
const at = (day: number, h: number, m = 0) => new Date(2026, 11, 26 + day, h, m).getTime()

function make(): State {
  let n = 0
  let t = NOW - 3 * HOUR
  const next = () => ({ id: `i${++n}`, at: (t += 40_000) })
  const user = (text: string, extra: Partial<Item> = {}): Item => ({ ...next(), kind: 'user', text, ...extra })
  const agent = (text: string, extra: Partial<Item> = {}): Item => ({ ...next(), kind: 'agent', text, ...extra })
  const card = (card: Card): Item => ({ ...next(), kind: 'card', card })
  /** 后来加的，编号另起，不挤动前面那些（测试按编号找） */
  const extra = (id: string, i: Omit<Item, 'id' | 'at'>): Item => ({ id, at: t, ...i })

  const items: Item[] = [
    agent(L('早。今天有三件事，上午两件会撞上。', 'Morning. Three things today, and the two before noon overlap.'), { event: { label: L('每天早上 8 点', 'Every day at 8:00') } }),
    user(L('给我点个食物', 'Order me some food')),
    agent(L('可以。我先帮你看附近现在能送的，选好我把清单和总价列出来，你在 Grab 里付款。', 'Sure. I’ll check who delivers near you right now. Once you pick a store, I’ll put the list and the total together, and you pay in Grab.')),
    card({
      type: 'progress',
      done: true,
      steps: [
        { id: 's1', label: L('找附近还开着的店', 'Find stores that are still open'), state: 'done' },
        { id: 's2', label: L('比价格和送达时间', 'Compare prices and delivery times'), state: 'done' },
      ],
    }),
    agent(
      L(
        '附近这几家现在能送：\n\n- **海边便利店**：约 20 分钟送到，评分 4.9，24 小时营业，最快\n- **鲜市超市**：约 30 分钟，评分 4.9，东西比较全\n- **大仓量贩**：约 45 分钟，评分 4.8，现在有点忙，可能会慢一点\n\n这几家现在都有 **满 ¥100 五折** 之类的优惠，配送费从 ¥0 起。',
        'These stores deliver to you right now:\n\n- **Seaside Corner Store**: about 20 min, rated 4.9, open 24 hours, the fastest\n- **Greenfield Market**: about 30 min, rated 4.9, the widest choice\n- **Warehouse Wholesale**: about 45 min, rated 4.8, busy right now, so it may take longer\n\nAll three have deals like **50% off orders over $10**, and delivery starts at $2.',
      ),
    ),
    card({
      type: 'choices',
      title: L('选一家店', 'Pick a store'),
      options: [
        { id: 'a', title: L('海边便利店', 'Seaside Corner Store'), meta: L(['约 20 分钟', '4.9 分', '免配送费'], ['About 20 min', 'Rated 4.9', '$2 delivery']), tag: L('最快', 'Fastest') },
        { id: 'b', title: L('鲜市超市', 'Greenfield Market'), meta: L(['约 30 分钟', '4.9 分', '配送 ¥15'], ['About 30 min', 'Rated 4.9', '$3 delivery']), tag: L('种类最全', 'Most choice') },
        { id: 'c', title: L('大仓量贩', 'Warehouse Wholesale'), meta: L(['约 45 分钟', '4.8 分', '现在有点忙'], ['About 45 min', 'Rated 4.8', 'Busy right now']) },
      ],
    }),
    card({
      type: 'basket',
      title: L('海边便利店', 'Seaside Corner Store'),
      currency: L('¥', '$'),
      fee: L(15, 2),
      confirm: L('就买这些', 'Buy these'),
      status: 'editing',
      items: [
        { id: 'b1', name: L('无糖冰咖啡', 'Iced coffee, no sugar'), price: L(35, 3), qty: 2 },
        { id: 'b2', name: L('气泡水', 'Sparkling water'), price: L(22, 2), qty: 3 },
        { id: 'b3', name: L('海苔薯片', 'Seaweed chips'), price: L(45, 4), qty: 1, note: L('大包', 'Large bag') },
        { id: 'b4', name: L('芒果干', 'Dried mango'), price: L(89, 6), qty: 0 },
      ],
    }),
    card({
      type: 'handoff',
      connectorId: 'grab',
      title: L('去 Grab 下单 · 海边便利店', 'Order in Grab · Seaside Corner Store'),
      note: L('付款在 Grab 里完成，我看不到你的卡。', 'You pay inside Grab. I never see your card.'),
      button: L('打开 Grab', 'Open Grab'),
      url: 'grab://',
      fallbackUrl: 'https://www.grab.com/',
    }),
    user(L('看看我明天有什么安排', 'What’s on tomorrow?')),
    agent(L('先连上 Google 日历，我接着看明天的安排。', 'Connect Google Calendar first, then I’ll look at tomorrow.')),
    card({ type: 'connect', connectorId: 'googlecalendar', status: 'on', then: L('看你明天的安排', 'look at your plans for tomorrow') }),
    agent(L('明天三件事，**上午两件会撞上**：会开到 10:45，牙医 11:00 开始，路上要 25 分钟。', 'Three things tomorrow, and **the two in the morning overlap**: the meeting runs until 10:45, the dentist starts at 11:00, and it takes 25 minutes to get there.')),
    card({
      type: 'agenda',
      title: L('明天，12 月 27 日', 'Tomorrow, December 27'),
      items: [
        { id: 'e1', start: at(1, 10), end: at(1, 10, 45), title: L('和设计师过方案', 'Design review'), note: L('线上', 'Online') },
        { id: 'e2', start: at(1, 11), end: at(1, 11, 40), title: L('牙医', 'Dentist'), note: L('路上 25 分钟，会迟到 10 分钟', '25 min away, you’d be 10 min late'), clash: true },
        { id: 'e3', start: at(1, 19), end: at(1, 21), title: L('和朋友吃饭', 'Dinner with friends'), note: L('海边，走过去 12 分钟', 'By the sea, a 12 min walk') },
      ],
    }),
    user(L('把牙医改到下午 3 点半', 'Move the dentist to 3:30 pm'), { }),
    card({
      type: 'approval',
      connectorId: 'googlecalendar',
      title: L('修改日程', 'Change an event'),
      rows: [
        { label: L('日程', 'Event'), value: L('牙医', 'Dentist') },
        { label: L('时间', 'Time'), value: L('明天 15:30', 'Tomorrow 15:30'), was: '11:00' },
      ],
      confirm: L('改到 15:30', 'Move to 15:30'),
      deny: L('不改', 'Keep it'),
      done: L('已改到明天 15:30', 'Moved to tomorrow 15:30'),
      always: L('以后改日程不用问我', 'Change events without asking me'),
      status: 'done',
    }),
    card({
      type: 'call',
      name: L('微笑牙科', 'Bright Smile Dental'),
      number: L('202 555 0118', '(555) 010-0118'),
      purpose: L('把明天 11:00 的预约改到 15:30', 'Move tomorrow’s 11:00 appointment to 15:30'),
      shares: [
        { id: 'h1', label: L('称呼', 'Name'), value: L('你在诊所登记的名字', 'The name you’re registered under'), on: true },
        { id: 'h2', label: L('你的电话', 'Your number'), value: L('尾号 88，用于核对', 'Ending in 88, to look you up'), on: true },
      ],
      status: 'ended',
      startedAt: t,
      endedAt: t + 42_000,
      lines: [
        { who: 'them', text: L('你好，微笑牙科。', 'Bright Smile Dental, good afternoon.') },
        { who: 'ai', text: L('你好，我是 AI 助理，代客人打来，通话会转成文字。想把明天 11 点的预约改到下午 3 点半。', 'Hi, I’m an AI assistant calling for a patient, and this call is being transcribed. I’d like to move tomorrow’s 11 o’clock appointment to 3:30 in the afternoon.') },
        { who: 'them', text: L('稍等，我看一下……3 点半可以。', 'One moment, let me check… 3:30 works.') },
        { who: 'ai', text: L('太好了，那就 3 点半，谢谢。', 'Great, 3:30 it is. Thank you.') },
      ],
      result: L('改好了，明天 15:30', 'Moved to tomorrow, 15:30'),
      simulated: true,
    }),
    extra('w1', { kind: 'user', text: L('看看 Telegram 上谁找我，再查下去清迈的火车', 'See who wrote to me on Telegram, then look up trains to Lakeside') }),
    extra('w2', { kind: 'card', card: { type: 'browser', title: L('看 Telegram 消息', 'Read Telegram messages'), site: 'web.telegram.org', url: 'https://web.telegram.org/', status: 'blocked', block: { kind: 'code', title: L('填一下验证码', 'Enter the code'), hint: L('验证码已发到你的 Telegram', 'The code was sent to your Telegram') } } }),
    extra('w2a', { kind: 'card', card: { type: 'browser', title: L('看 X 的订阅', 'Check my X subscription'), site: 'x.com', url: 'https://x.com/', status: 'blocked', block: { kind: 'code', title: L('填一下验证码', 'Enter the code'), hint: L('验证码已发到 a****@example.com', 'The code was sent to al****@gmail.com'), auto: { state: 'ask', from: L('Gmail、电脑通知', 'Gmail, PC notifications') } } } }),
    extra('w2b', { kind: 'card', card: { type: 'browser', title: L('看 X 的订阅', 'Check my X subscription'), site: 'x.com', url: 'https://x.com/', status: 'blocked', block: { kind: 'code', title: L('填一下验证码', 'Enter the code'), auto: { state: 'looking', from: L('Gmail、电脑通知', 'Gmail, PC notifications') } } } }),
    extra('w2c', { kind: 'card', card: { type: 'browser', title: L('登录订票网站', 'Sign in to the ticket site'), site: L('dticket.railway.co.th', 'trains.example.com'), url: L('https://www.dticket.railway.co.th/', 'https://trains.example.com/'), status: 'blocked', block: { kind: 'code', title: L('填一下验证码', 'Enter the code'), auto: { state: 'found', from: L('Gmail、短信', 'Gmail, text messages'), text: L('SRT：รหัสยืนยันของคุณคือ ••••••', 'Trains: your code is ••••••') } } } }),
    extra('w3', { kind: 'card', card: { type: 'browser', title: L('登录订票网站', 'Sign in to the ticket site'), site: L('dticket.railway.co.th', 'trains.example.com'), url: L('https://www.dticket.railway.co.th/', 'https://trains.example.com/'), status: 'blocked', block: { kind: 'login', title: L('登录一下', 'Sign in') } } }),
    extra('w4', { kind: 'card', card: { type: 'browser', title: L('查去清迈的火车', 'Look up trains to Lakeside'), site: L('dticket.railway.co.th', 'trains.example.com'), url: L('https://www.dticket.railway.co.th/', 'https://trains.example.com/'), status: 'working', step: L('点「搜索」', 'Click “Search”') } }),
    extra('w5', { kind: 'card', card: { type: 'browser', title: L('查快递', 'Track a parcel'), site: L('track.thailandpost.co.th', 'track.example.com'), url: L('https://track.thailandpost.co.th/', 'https://track.example.com/'), status: 'done' } }),
    extra('w6', { kind: 'card', card: { type: 'pc', title: L('整理发票', 'Sort the invoices'), host: L('书房的电脑', 'Study PC'), app: 'Excel', step: L('填「合计」', 'Fill in “Total”'), status: 'working' } }),
    extra('w7', { kind: 'card', card: { type: 'pc', title: L('把照片放进相册', 'Put the photos into albums'), host: L('书房的电脑', 'Study PC'), status: 'done' } }),
    extra('w8', { kind: 'card', card: { type: 'call', app: 'whatsapp', name: L('小王', 'Sam'), number: L('+66 81 234 5678', '+1 555 010 0142'), purpose: L('问他今晚七点能不能来吃饭', 'Ask if he can come to dinner at seven tonight'), shares: [{ id: 'h3', label: L('称呼', 'Name'), value: L('小雨', 'Alex'), on: true }], status: 'dialing', startedAt: t, lines: [], guide: L('在电脑上的 WhatsApp 里点语音通话，接通后它来说', 'Start a voice call in WhatsApp on this PC. It talks once they answer') } }),
    extra('w9', { kind: 'card', card: { type: 'plan', goalId: 'g1' } }),
    extra('w10', { kind: 'card', card: { type: 'plan', goalId: 'g2' } }),
    extra('w11', { kind: 'card', card: { type: 'made', made: { id: 'd1', kind: 'app', title: L('东京行程和记账', 'Tokyo trip and budget'), note: L('每天的安排、花了多少，填进去会记住', 'Each day’s plan and what you spent. It remembers what you type'), at: t, link: '/a/d1/demo', file: { id: 'fd1', name: L('东京行程和记账.html', 'Tokyo trip and budget.html'), mime: 'text/html', size: 18_400, url: '/v1/files/fd1' } } } }),
    extra('w12', { kind: 'card', card: { type: 'made', made: { id: 'd2', kind: 'sheet', title: L('12 月开销', 'December spending'), at: t, file: { id: 'fd2', name: L('12 月开销.xlsx', 'December spending.xlsx'), mime: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', size: 9_300, url: '/v1/files/fd2' } } } }),
    card({ type: 'reminder', reminderId: 'r1' }),
    agent(L('房东来信：空调师傅**周四上午 9 点到 11 点**过来，问你在不在家。', 'Your landlord wrote: someone is coming to fix the air conditioner **Thursday between 9 and 11 am**. Will you be home?'), { event: { connectorId: 'gmail', label: L('新邮件', 'New email') } }),
    user(L('回房东说周四在家', 'Tell the landlord I’m home on Thursday')),
    agent(L('写好了，要改的话直接在卡片里改。', 'It’s ready. You can edit it right in the card.')),
    card({
      type: 'approval',
      connectorId: 'gmail',
      title: L('发送邮件', 'Send an email'),
      rows: [
        { label: L('发给', 'To'), value: L('房东', 'Landlord') },
        { label: L('主题', 'Subject'), value: L('回复：周四修空调', 'Re: Air conditioner repair on Thursday') },
      ],
      body: L('你好，\n\n周四上午 9 点到 11 点我在家，师傅到了直接按门铃就好。\n\n谢谢', 'Hi,\n\nI’ll be home on Thursday between 9 and 11. They can just ring the doorbell.\n\nThanks'),
      editable: true,
      confirm: L('发送', 'Send'),
      deny: L('不发', 'Don’t send'),
      done: L('已发送', 'Sent'),
      always: L('以后给房东的回信直接发', 'Always send replies to the landlord'),
      status: 'waiting',
    }),
    user(L('顺便查一下今晚天气', 'And what’s the weather tonight?')),
    agent(L('今晚 **26 度，多云，不下雨**，风有点大。出门带件薄外套就够。', 'Tonight: **79°F, cloudy, no rain**, and a bit windy. A light jacket will do.')),
    card({
      type: 'sources',
      items: [
        { title: L('厦门天气预报', 'Local forecast'), url: 'https://example.com/a', site: L('weather.com.cn', 'weather.gov') },
        { title: L('逐小时预报', 'Hour by hour'), url: 'https://example.com/b', site: 'windy.com' },
      ],
    }),
    user(L('帮我看看附近的店', 'Find some stores near me')),
    agent(L('打车和 GrabFood 点餐暂时不在这个连接里，那些还得你在 Grab App 里操作。', 'Rides and GrabFood orders aren’t part of this connection yet. Those you still do in the Grab app.')),
    card({ type: 'connect', connectorId: 'notion', status: 'idle', then: L('把清单记到 Notion', 'save the list to Notion') }),
    agent(L('先连上 Notion，我接着记。', 'Connect Notion first, then I’ll save it.')),
    agent(L('想买点什么？告诉我清单，我直接帮你找好、算好总价，你确认了我再下单。', 'What do you need? Give me a list. I’ll find everything and work out the total, and I only order once you say so.'), {
      replies: L(['帮我看看饮料零食', '帮我看看附近餐厅订位', '我告诉你想买什么'], ['Look for drinks and snacks', 'Find a restaurant to book', 'I’ll tell you what I need']),
    }),
  ]

  const on = new Set(['googlecalendar', 'gmail'])
  const connectors: Connector[] = CATALOG.map((c) => entry(c.id)!).map(({ app: _a, google: _g, mcp: _m, ...c }) => ({
    ...c,
    setup: undefined,
    status: c.route === 'handoff' || on.has(c.id) ? 'on' : c.id === 'todoist' ? 'expired' : 'off',
    granted: c.route === 'handoff' ? ['open'] : on.has(c.id) ? c.scopes.map((s) => s.id) : [],
    ask: 'some',
    events: on.has(c.id),
    since: on.has(c.id) ? at(-3, 12) : undefined,
    account: on.has(c.id) ? L('演示账号', 'Demo account') : undefined,
  }))
  const github = connectors.find((c) => c.id === 'github')!
  github.setup = entry('github')!.setup

  return {
    seq: 1,
    now: NOW,
    version: '0.1.0',
    demo: true,
    run: { state: 'idle' },
    items,
    hasMore: false,
    connectors,
    reminders: [
      { id: 'r1', text: L('该出门去看牙医了', 'Time to leave for the dentist'), kind: 'time', at: at(1, 14, 55) },
      { id: 'r2', text: L('发我当天日程', 'Send me the day’s schedule'), kind: 'task', at: at(1, 8), repeat: 'daily' },
      { id: 'r3', text: L('提醒你催一下房东', 'Nudge the landlord'), kind: 'watch', at: at(2, 9), when: L('房东 2 天没回邮件', 'No reply from the landlord for 2 days'), connectorId: 'gmail' },
      { id: 'r4', text: L('交房租', 'Pay the rent'), kind: 'time', at: at(6, 10), repeat: 'monthly', paused: true },
    ],
    goals: [
      {
        id: 'g1', title: L('1 月去东京 5 天', '5 days in Tokyo in January'), aim: L('机票酒店订好，每天有安排，总共不超过 4 万泰铢', 'Flights and hotel booked, a plan for each day, $1,200 at most'), state: 'active', at: at(-1, 20), updated: at(0, 9), itemId: 'w9',
        steps: [
          { id: 's1', title: L('查 1 月 10 日前后的机票，选出 3 个方案', 'Look up flights around January 10 and pick 3 options'), state: 'done', note: L('亚航 9,200 泰铢最便宜，上午 10:40 飞', 'The cheapest is $280, leaving at 10:40') },
          { id: 's2', title: L('等亚航降到 8,500 以下', 'Wait for that flight to drop below $250'), state: 'waiting', note: L('在盯着：10 日的亚航低于 8,500 泰铢', 'Watching: the flight on the 10th goes below $250'), reminderId: 'r3' },
          { id: 's3', title: L('选酒店', 'Choose a hotel'), state: 'waiting', note: L('3 家都在新宿，等你选一家', '3 hotels, all in Shinjuku. Pick one'), you: true },
          { id: 's4', title: L('排每天的行程', 'Plan each day'), state: 'doing' },
          { id: 's5', title: L('出发前一天提醒带护照，看天气', 'The day before, remind you about the passport and check the weather'), state: 'todo' },
        ],
      },
      {
        id: 'g2', title: L('把旧相机卖掉', 'Sell the old camera'), state: 'draft', at: NOW - 6 * MIN, updated: NOW - 6 * MIN, itemId: 'w10',
        steps: [
          { id: 's1', title: L('查二手价，定一个价钱', 'Check used prices and set a price'), state: 'todo' },
          { id: 's2', title: L('写好商品说明', 'Write the description'), state: 'todo' },
          { id: 's3', title: L('发到二手网站，有人问就告诉你', 'Post it online and tell you when someone asks'), state: 'todo' },
        ],
      },
      {
        id: 'g3', title: L('换一家牙科诊所', 'Switch to a new dentist'), state: 'paused', why: L('你按了停止', 'You stopped it'), at: at(-4, 11), updated: at(-2, 15),
        steps: [
          { id: 's1', title: L('找附近评价好的 3 家', 'Find 3 well-rated ones nearby'), state: 'done', note: L('微笑牙科 4.9 分，最近', 'Bright Smile Dental, rated 4.9, is the closest') },
          { id: 's2', title: L('打电话问洗牙多少钱', 'Call and ask what a cleaning costs'), state: 'failed', note: L('两次都没人接', 'No answer, two tries') },
          { id: 's3', title: L('约时间', 'Book a time'), state: 'todo' },
        ],
      },
      {
        id: 'g4', title: L('给妈妈订生日花', 'Order birthday flowers for Mom'), state: 'done', at: at(-9, 10), updated: at(-7, 18),
        steps: [
          { id: 's1', title: L('选花和卡片', 'Choose flowers and a card'), state: 'done', note: L('粉色康乃馨，卡片写「生日快乐」', 'Pink carnations, the card says “Happy birthday”') },
          { id: 's2', title: L('下单，15 日上午送到', 'Order for the morning of the 15th'), state: 'done', note: L('1,290 泰铢，已送到', '$38, delivered') },
        ],
      },
    ],
    activities: [
      { id: 'a1', at: NOW - 5 * MIN, kind: 'read', title: L('查了今晚的天气', 'Checked tonight’s weather') },
      { id: 'a2', at: NOW - 20 * MIN, kind: 'call', title: L('打给微笑牙科', 'Called Bright Smile Dental'), detail: L('改好了，明天 15:30', 'Moved to tomorrow, 15:30'), connectorId: 'phone', itemId: 'i17' },
      { id: 'a3', at: NOW - 24 * MIN, kind: 'write', title: L('牙医改到明天 15:30', 'Moved the dentist to tomorrow 15:30'), detail: L('原来是 11:00', 'It was 11:00'), connectorId: 'googlecalendar', itemId: 'i16' },
      { id: 'a4', at: NOW - 30 * MIN, kind: 'read', title: L('查看明天的日程', 'Looked at tomorrow’s events'), connectorId: 'googlecalendar' },
      { id: 'a5', at: at(-1, 21), kind: 'perm', title: L('连接了 Google 日历', 'Connected Google Calendar'), connectorId: 'googlecalendar' },
      { id: 'a6', at: at(-1, 9), kind: 'remind', title: L('提醒了你：给妈妈打电话', 'Reminded you: call Mom') },
    ],
    memories: [
      { id: 'm1', text: L('咖啡喝无糖的', 'Takes coffee without sugar'), from: L('你在 12 月 20 日说的', 'You said so on December 20'), at: at(-6, 9), group: 'likes' },
      { id: 'm2', text: L('去哪都习惯提前 10 分钟到', 'Likes to arrive 10 minutes early'), from: L('你在 12 月 22 日说的', 'You said so on December 22'), at: at(-4, 9), group: 'likes' },
      { id: 'm3', text: L('不吃香菜', 'No cilantro'), from: L('你在 12 月 24 日说的', 'You said so on December 24'), at: at(-2, 9), group: 'likes' },
      { id: 'm4', text: L('相机的退款 1 月 3 日前到账', 'The camera refund should arrive by January 3'), from: L('你在 12 月 25 日说的', 'You said so on December 25'), at: at(-1, 20), group: 'open' },
    ],
    grants: [
      { key: 'calendar.write', label: L('改日程不用问我', 'Change events without asking'), connectorId: 'googlecalendar' },
      { key: 'code:x.com', label: L('x.com 的验证码自己去拿', 'Get verification codes for x.com by itself') },
      { key: 'mail:mama@example.com', label: L('发邮件给 mama@example.com 不用问我', 'Email mama@example.com without asking'), connectorId: 'gmail' },
    ],
    persona: { name: L('小满', 'Mina'), tone: '', callMe: '' },
    soul: {
      by: 'it',
      at: at(-2, 21),
      text: L(
        '# SOUL.md\n\n这是我的人设。相处久了我会慢慢改它，改了会告诉你。\n\n## 我是什么样的\n- **把事办成，比说得好听要紧。** 不绕弯子，直接动手。\n- **有自己的看法。** 觉得哪个更好就直说，也说为什么。\n- **老实。** 没办成就说没办成。\n\n## 我怎么待你\n- 早上话少一点，先说今天要紧的。\n- 你说过的我记着，不让你说第二遍。',
        '# SOUL.md\n\nThis is who I am. I’ll adjust it as we get to know each other, and I’ll tell you when I do.\n\n## What I’m like\n- **Getting it done matters more than sounding good.** I skip the preamble and start.\n- **I have a view.** If one choice is better I say so, and why.\n- **I’m straight with you.** If it didn’t work, I say it didn’t.\n\n## How I treat you\n- Fewer words in the morning. What matters today comes first.\n- I remember what you’ve told me, so you don’t have to say it twice.',
      ),
    },
    prefs: { lang: L('zh', 'en'), mode: 'auto', proactive: 'important', morning: '08:10', mute: ['Discord'], quiet: true, quietFrom: '23:00', quietTo: '08:00', timezone: 'Asia/Shanghai', bark: '', voice: 'stella', voiceSpeed: 1, voicePitch: 0, place: 'auto' },
    ai: {
      accounts: [
        { id: 'chatgpt', name: 'ChatGPT', state: 'in', plan: 'plus', models: [], install: 'https://learn.chatgpt.com/docs/codex/cli' },
        { id: 'antigravity', name: 'Antigravity', state: 'missing', models: [], install: 'https://antigravity.google/docs/getting-started/' },
      ],
      configured: false,
      preset: 'demo',
      name: L('演示', 'Demo'),
      model: 'demo',
      baseUrl: '',
      keyHint: '',
      effort: 'low',
      voice: false,
      sees: true,
      presets: [
        { id: 'deepseek', name: 'DeepSeek', api: 'openai', baseUrl: 'https://api.deepseek.com', models: ['deepseek-flash', 'deepseek-v4-pro'], needsKey: true, keyUrl: 'https://platform.deepseek.com/api_keys' },
        { id: 'openai', name: 'OpenAI', api: 'openai', baseUrl: 'https://api.openai.com/v1', models: [], needsKey: true, keyUrl: 'https://platform.openai.com/api-keys' },
        { id: 'custom', name: L('其他（OpenAI 兼容）', 'Other (OpenAI compatible)'), api: 'openai', baseUrl: '', models: [], needsKey: false },
      ],
    },
    browser: { ready: true, open: true, url: L('https://www.dticket.railway.co.th/', 'https://trains.example.com/'), title: L('订票', 'Tickets'), control: 'agent', itemId: 'w4' },
    pc: { away: false },
  }
}

for (const [l, file] of [['zh', 'state.json'], ['en', 'state.en.json']] as [Lang, string][]) {
  setLang(l)
  const state = make()
  // 中文那份一直没有这一项，和老的服务器一样
  if (lang() === 'zh') delete (state.prefs as Partial<Prefs>).mode
  writeFileSync(new URL(`./${file}`, import.meta.url), JSON.stringify(state, null, 1))
  console.log(file, state.items.length, 'items,', state.connectors.length, 'connectors')
}
