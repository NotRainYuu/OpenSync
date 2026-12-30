import { EN } from './catalog.en.ts'
import type { Connector, Field } from './protocol.ts'
import { lang } from './lang.ts'

/** 一个连接器的固定信息。会变的状态存在数据库里 */
export interface Entry
  extends Omit<Connector, 'status' | 'granted' | 'ask' | 'events' | 'since' | 'account' | 'error' | 'setup'> {
  setup?: { steps: string[]; link?: { label: string; url: string }; fields: Field[] }
  /** 同一套登录共用一份应用信息，例如 Google 的三个服务 */
  app?: 'google' | 'spotify'
  google?: { read: string[]; write?: string[] }
  mcp?: { url: string; /** 用令牌代替登录 */ token?: boolean }
}

/** 一页建好项目和客户端 */
export const PERSONAL = 'https://console.cloud.google.com/auth/overview/personal'
/** 一次启用三个接口 */
export const ENABLE = 'https://console.cloud.google.com/flows/enableapi?apiid=gmail.googleapis.com,calendar-json.googleapis.com,drive.googleapis.com'
const GOOGLE_SETUP: Entry['setup'] = {
  steps: [
    '点下面的按钮，打开 Google 的「个人」模式。只有你自己的账号能用，不用审核',
    '应用类型选「桌面应用」，勾上条款，点「继续」',
    '把弹出来的客户端 ID 和密钥填到下面。密钥只显示这一次',
    '在「API 和服务」的「库」里，给这个项目启用 Gmail API、Google Calendar API 和 Google Drive API',
  ],
  link: { label: '打开个人模式', url: PERSONAL },
  fields: [
    { id: 'clientId', label: '客户端 ID', placeholder: '……apps.googleusercontent.com' },
    { id: 'clientSecret', label: '客户端密钥', secret: true },
  ],
}

const G = 'https://www.googleapis.com/auth/'

/** 中文的那份。给人看的从 entry 拿 */
export const CATALOG: Entry[] = [
  {
    id: 'googlecalendar',
    name: 'Google 日历',
    category: '日程和邮件',
    blurb: '查日程、加日程、改时间',
    icon: 'brand:googlecalendar',
    can: ['看你哪天有空', '新建和修改日程', '日程有变动时告诉你'],
    scopes: [
      { id: 'read', label: '查看日程', kind: 'read', required: true },
      { id: 'write', label: '新建和修改日程', kind: 'write' },
    ],
    route: 'direct',
    auth: 'oauth',
    event: '日程变动',
    app: 'google',
    setup: GOOGLE_SETUP,
    google: { read: [G + 'calendar.readonly'], write: [G + 'calendar.events'] },
  },
  {
    id: 'gmail',
    name: 'Gmail',
    category: '日程和邮件',
    blurb: '看邮件、写回信',
    icon: 'brand:gmail',
    can: ['找邮件、总结长邮件', '写好回信，你点头后发出', '重要邮件到了告诉你'],
    cannot: '验证码和重置密码的邮件 AI 看不到；你允许了，程序才会直接把验证码填进正在登录的网页。',
    scopes: [
      { id: 'read', label: '阅读邮件', kind: 'read', required: true },
      { id: 'write', label: '发送邮件', kind: 'write' },
    ],
    route: 'direct',
    auth: 'oauth',
    event: '新邮件',
    app: 'google',
    setup: GOOGLE_SETUP,
    google: { read: [G + 'gmail.readonly'], write: [G + 'gmail.send'] },
  },
  {
    id: 'mailbox',
    name: '其他邮箱',
    category: '日程和邮件',
    blurb: 'QQ、163、iCloud 或公司邮箱',
    icon: 'symbol:mail',
    can: ['找邮件、总结长邮件', '写好回信，你点头后发出', '重要邮件到了告诉你'],
    cannot: '验证码和重置密码的邮件 AI 看不到；你允许了，程序才会直接把验证码填进正在登录的网页。',
    scopes: [
      { id: 'read', label: '阅读邮件', kind: 'read', required: true },
      { id: 'write', label: '发送邮件', kind: 'write' },
    ],
    route: 'direct',
    auth: 'fields',
    event: '新邮件',
    setup: {
      steps: [
        '在邮箱网页版的设置里打开 IMAP/SMTP',
        '生成一个授权码（iCloud 和 Gmail 叫「App 专用密码」），填到下面。不要填邮箱的登录密码',
      ],
      fields: [
        { id: 'email', label: '邮箱地址', placeholder: 'name@qq.com' },
        { id: 'password', label: '授权码', secret: true },
        { id: 'imap', label: 'IMAP 服务器', placeholder: '常见邮箱会自动填', optional: true },
        { id: 'smtp', label: 'SMTP 服务器', placeholder: '常见邮箱会自动填', optional: true },
      ],
    },
  },
  {
    id: 'telegram',
    name: 'Telegram',
    category: '聊天和推送',
    blurb: '在 Telegram 里也能找它，提醒也发到那里',
    icon: 'brand:telegram',
    can: ['从 Telegram 给它发消息', '把提醒和重要消息发到 Telegram'],
    cannot: '它看不到你和别人的聊天。',
    scopes: [{ id: 'write', label: '用机器人和你对话', kind: 'write', required: true }],
    route: 'direct',
    auth: 'fields',
    setup: {
      steps: ['在 Telegram 里找 @BotFather，发送 /newbot，照着取个名字', '把它给你的 token 填到下面', '点连接后会打开你的机器人，点「开始」就好'],
      link: { label: '打开 BotFather', url: 'https://t.me/BotFather' },
      fields: [{ id: 'token', label: '机器人 token', secret: true, placeholder: '123456:ABC…' }],
    },
  },
  {
    id: 'pc',
    name: '这台电脑',
    category: '电脑',
    blurb: '看窗口、点按钮、整理文件',
    icon: 'symbol:pc',
    can: ['在你的电脑上打开程序、点按钮、打字', '在后台跑 PowerShell：查系统、跑脚本、编译、批量处理文件', '找文件、整理文件，把文件发到手机上', '你一碰鼠标它就停手，按 Esc 马上停下'],
    cannot: '发送、付款、删除每次都问你。转账、改密码要你自己点。密码管理器、网上银行和 Windows 安全中心它碰不到。',
    scopes: [
      { id: 'read', label: '看窗口和文件', kind: 'read', required: true },
      { id: 'write', label: '点击、打字、整理文件', kind: 'write' },
      { id: 'run', label: '运行命令（会改动东西的都问你）', kind: 'write' },
    ],
    route: 'direct',
    auth: 'none',
  },
  {
    id: 'notices',
    name: '电脑通知',
    category: '聊天和推送',
    blurb: '微信、WhatsApp 这些弹出来的消息',
    icon: 'symbol:bell',
    can: ['几分钟没看的消息替你过一遍，要紧的才告诉你', '问它「有谁找我」，它就看得到', '「手机连接」弹出来的短信验证码，你允许了就能直接用'],
    cannot: '只看得到通知上写的那几行，看不到整个聊天，也不会替你回。内容会经过你的服务器，由你选的 AI 来判断要不要紧。',
    scopes: [{ id: 'read', label: '看 Windows 弹出来的通知', kind: 'read', required: true }],
    route: 'direct',
    auth: 'none',
    event: '新通知',
  },
  {
    id: 'sms',
    name: 'iPhone 短信验证码',
    category: '聊天和推送',
    blurb: '登录网站时，短信里的码它自己填',
    icon: 'symbol:message',
    can: ['iPhone 收到验证码短信时自动传过来', '你允许了，就直接填进它正在登录的网页'],
    cannot: '只收带「验证码」这类字的短信。码不给 AI 看，10 分钟后就忘掉。',
    scopes: [{ id: 'read', label: '收你转来的验证码短信', kind: 'read', required: true }],
    route: 'direct',
    auth: 'none',
  },
  {
    id: 'mycall',
    name: '我的号码',
    category: '聊天和推送',
    blurb: '电话、WhatsApp、微信语音，它来说',
    icon: 'symbol:phone',
    can: ['用你自己的手机号、WhatsApp 或微信打', '你点拨打，它来说；随时可以换你来说', '边打边给你看文字，打完告诉你结果'],
    cannot: '拨打和挂断要你点。要在 Windows 电脑上用；用手机号打，还要手机和电脑配好「手机连接」。不打紧急电话。',
    scopes: [{ id: 'write', label: '在通话里替你说话', kind: 'write', required: true }],
    route: 'direct',
    auth: 'none',
  },
  {
    id: 'elevenlabs',
    name: '更多声音',
    category: '聊天和推送',
    blurb: '用 ElevenLabs 上的声音，或者你自己的声音',
    icon: 'symbol:voice',
    can: ['从你 ElevenLabs 账号里的声音挑一个', '在 ElevenLabs 上克隆自己的声音，它就用你的声音说话', '设置里能先试听'],
    cannot: '它要说的话会发给 ElevenLabs 念，按 ElevenLabs 的价格另外收费。免费账号用不了声音库里的声音。说泰语时还用原来的声音。',
    scopes: [{ id: 'write', label: '把要说的话念出来', kind: 'write', required: true }],
    route: 'direct',
    auth: 'fields',
    setup: {
      steps: ['登录 ElevenLabs，把喜欢的声音加到「My Voices」，或者在那里克隆自己的声音', '在 Developers 的 API Keys 里新建一个密钥，打开「Text to Speech」和「Voices」的读取权限', '把密钥填到下面，再到设置里挑声音'],
      link: { label: '打开 ElevenLabs', url: 'https://elevenlabs.io/app/developers/api-keys' },
      fields: [{ id: 'key', label: 'API 密钥', secret: true, placeholder: 'sk_…' }],
    },
  },
  {
    id: 'phone',
    name: '网络电话',
    category: '聊天和推送',
    blurb: '替你打给商家订位、改时间',
    icon: 'symbol:phone',
    can: ['打给商家的公开电话', '边打边给你看文字', '打完告诉你结果'],
    cannot: '每一通都要你点头；不打紧急电话。要有公网 https 地址才能用。用自己的手机号时，打不了中国大陆和泰国。',
    scopes: [{ id: 'write', label: '用你的 Twilio 号码拨打', kind: 'write', required: true }],
    route: 'direct',
    auth: 'fields',
    setup: {
      steps: [
        '注册 Twilio。号码可以在那里买一个，也可以用你自己的手机号：在 Phone Numbers 的 Verified Caller IDs 里验证一下，不用买',
        '在 Voice 设置的 Privacy & Security 里同意 AI 功能附加条款',
        '把账号信息填到下面',
      ],
      link: { label: '打开 Twilio 控制台', url: 'https://console.twilio.com/' },
      fields: [
        { id: 'accountSid', label: 'Account SID', placeholder: 'AC……' },
        { id: 'authToken', label: 'Auth Token', secret: true },
        { id: 'from', label: '显示给对方的号码', placeholder: '+1……' },
      ],
    },
  },
  {
    id: 'homeassistant',
    name: 'Home Assistant',
    category: '生活',
    blurb: '开关灯、空调和其他设备',
    icon: 'brand:homeassistant',
    can: ['看家里设备的状态', '开关灯、调空调、执行场景'],
    scopes: [
      { id: 'read', label: '查看设备状态', kind: 'read', required: true },
      { id: 'write', label: '控制设备', kind: 'write' },
    ],
    route: 'direct',
    auth: 'fields',
    setup: {
      steps: ['在 Home Assistant 的个人资料页最下面，新建一个长期访问令牌', '把地址和令牌填到下面'],
      fields: [
        { id: 'url', label: '地址', placeholder: 'http://homeassistant.local:8123' },
        { id: 'token', label: '长期访问令牌', secret: true },
      ],
    },
  },
  {
    id: 'spotify',
    name: 'Spotify',
    category: '生活',
    blurb: '放歌、切歌、建歌单',
    icon: 'brand:spotify',
    can: ['找歌、播放和切歌', '按你的描述建歌单'],
    cannot: '控制播放要有 Premium，而且至少有一台设备开着 Spotify。',
    scopes: [
      { id: 'read', label: '查看播放状态和歌单', kind: 'read', required: true },
      { id: 'write', label: '控制播放、建歌单', kind: 'write' },
    ],
    route: 'direct',
    auth: 'oauth',
    app: 'spotify',
    setup: {
      steps: ['在 Spotify 开发者网站新建一个应用', '回调地址填 http://127.0.0.1:8787/oauth/callback（端口照写，电脑和手机都能用）', '把 Client ID 填到下面'],
      link: { label: '打开 Spotify 开发者网站', url: 'https://developer.spotify.com/dashboard' },
      fields: [{ id: 'clientId', label: 'Client ID' }],
    },
  },
  {
    id: 'notion',
    name: 'Notion',
    category: '工作',
    blurb: '查页面、记笔记',
    icon: 'brand:notion',
    can: ['搜索你的页面', '新建和更新页面'],
    scopes: [
      { id: 'read', label: '查看你选中的页面', kind: 'read', required: true },
      { id: 'write', label: '新建和修改页面', kind: 'write' },
    ],
    route: 'mcp',
    auth: 'oauth',
    mcp: { url: 'https://mcp.notion.com/mcp' },
  },
  {
    id: 'todoist',
    name: 'Todoist',
    category: '工作',
    blurb: '管理待办清单',
    icon: 'brand:todoist',
    can: ['查看和添加待办', '把聊天里说的事记下来'],
    scopes: [
      { id: 'read', label: '查看待办', kind: 'read', required: true },
      { id: 'write', label: '新建和完成待办', kind: 'write' },
    ],
    route: 'mcp',
    auth: 'oauth',
    mcp: { url: 'https://ai.todoist.net/mcp' },
  },
  {
    id: 'googledrive',
    name: 'Google 云端硬盘',
    category: '工作',
    blurb: '找文件、读文档',
    icon: 'brand:googledrive',
    can: ['按内容找文件', '读文档和表格，给你总结'],
    cannot: '只能看，不会改动或删除你的文件。',
    scopes: [{ id: 'read', label: '查看文件', kind: 'read', required: true }],
    route: 'direct',
    auth: 'oauth',
    app: 'google',
    setup: GOOGLE_SETUP,
    google: { read: [G + 'drive.readonly'] },
  },
  {
    id: 'github',
    name: 'GitHub',
    category: '工作',
    blurb: '看仓库、问题和合并请求',
    icon: 'brand:github',
    can: ['查代码、问题和合并请求', '新建和回复问题'],
    scopes: [
      { id: 'read', label: '查看仓库', kind: 'read', required: true },
      { id: 'write', label: '回复和新建问题', kind: 'write' },
    ],
    route: 'mcp',
    auth: 'fields',
    mcp: { url: 'https://api.githubcopilot.com/mcp/', token: true },
    setup: {
      steps: ['在 GitHub 新建一个 Fine-grained 访问令牌，只勾你想让它看的仓库', '把令牌填到下面'],
      link: { label: '新建访问令牌', url: 'https://github.com/settings/personal-access-tokens/new' },
      fields: [{ id: 'token', label: '访问令牌', secret: true, placeholder: 'github_pat_…' }],
    },
  },
  {
    id: 'linear',
    name: 'Linear',
    category: '工作',
    blurb: '查任务、建任务',
    icon: 'brand:linear',
    can: ['查看和新建任务', '更新任务状态'],
    scopes: [
      { id: 'read', label: '查看任务', kind: 'read', required: true },
      { id: 'write', label: '新建和修改任务', kind: 'write' },
    ],
    route: 'mcp',
    auth: 'oauth',
    mcp: { url: 'https://mcp.linear.app/mcp' },
  },
  {
    id: 'canva',
    name: 'Canva',
    category: '工作',
    blurb: '找设计、做新设计',
    icon: 'brand:canva',
    can: ['搜索你的设计', '按描述生成新设计', '导出文件'],
    scopes: [
      { id: 'read', label: '查看你的设计', kind: 'read', required: true },
      { id: 'write', label: '新建和修改设计', kind: 'write' },
    ],
    route: 'mcp',
    auth: 'oauth',
    mcp: { url: 'https://mcp.canva.com/mcp' },
  },
  {
    id: 'airtable',
    name: 'Airtable',
    category: '工作',
    blurb: '查表格、改记录',
    icon: 'brand:airtable',
    can: ['查表格里的内容', '新增和修改记录'],
    scopes: [
      { id: 'read', label: '查看表格', kind: 'read', required: true },
      { id: 'write', label: '新增和修改记录', kind: 'write' },
    ],
    route: 'mcp',
    auth: 'oauth',
    mcp: { url: 'https://mcp.airtable.com/mcp' },
  },
  ...handoffs(),
]

/** 没有给个人开放接口的 App：它把要做的事准备好，最后一步跳过去由你完成 */
function handoffs(): Entry[] {
  const app = (id: string, name: string, blurb: string, can: string[], cannot: string): Entry => ({
    id,
    name,
    category: '直接打开的 App',
    blurb,
    icon: 'brand:' + id,
    can,
    cannot,
    scopes: [{ id: 'open', label: `打开你设备上的 ${name}`, kind: 'read', required: true }],
    route: 'handoff',
    auth: 'none',
  })
  return [
    app('grab', 'Grab', '外卖、买东西、打车', ['帮你比较和列清单', '打开 Grab 交给你下单'], '没找到 Grab 给个人用的接口，所以下单和付款由你在 Grab 里完成。'),
    app('googlemaps', 'Google 地图', '找地方、看路线', ['找附近的店', '打开路线导航'], '导航在 Google 地图里进行。'),
    app('uber', 'Uber', '打车', ['填好目的地再打开 Uber'], '叫车和付款由你在 Uber 里完成。'),
    app('line', 'LINE', '发消息', ['写好内容，选好人就能发'], '它看不到你的聊天，发送由你点。'),
    app('whatsapp', 'WhatsApp', '发消息', ['写好内容，打开对话就能发'], '它看不到你的聊天，发送由你点。'),
    app('youtube', 'YouTube', '找视频', ['按描述找视频并打开'], '播放在 YouTube 里进行。'),
    app('shopee', 'Shopee', '网购', ['帮你想好搜什么再打开'], '下单和付款由你在 Shopee 里完成。'),
    app('agoda', 'Agoda', '订酒店', ['帮你比较和列条件', '打开 Agoda 交给你预订'], '预订和付款由你在 Agoda 里完成。'),
    app('airbnb', 'Airbnb', '订民宿', ['按地点打开搜索结果'], '预订和付款由你在 Airbnb 里完成。'),
  ]
}

/** Shopee 每个国家一个网站，按时区猜用户在哪里 */
const SHOPEE: Record<string, string> = {
  'Asia/Bangkok': 'co.th', 'Asia/Singapore': 'sg', 'Asia/Kuala_Lumpur': 'com.my', 'Asia/Manila': 'ph', 'Asia/Ho_Chi_Minh': 'vn', 'Asia/Saigon': 'vn',
  'Asia/Jakarta': 'co.id', 'Asia/Taipei': 'tw', 'America/Sao_Paulo': 'com.br',
}
/** 跳转地址。q 是要搜索或要发送的内容，to 是目的地或号码，zone 是用户的时区 */
export function handoffUrl(id: string, q = '', to = '', zone = ''): { url: string; fallbackUrl?: string } {
  const e = encodeURIComponent
  switch (id) {
    case 'grab':
      return { url: 'grab://', fallbackUrl: 'https://www.grab.com/' }
    case 'googlemaps':
      return {
        url: to
          ? `https://www.google.com/maps/dir/?api=1&destination=${e(to)}`
          : `https://www.google.com/maps/search/?api=1&query=${e(q)}`,
      }
    case 'uber':
      return { url: `https://m.uber.com/ul/?action=setPickup&pickup=my_location${to ? `&dropoff[formatted_address]=${e(to)}` : ''}` }
    case 'line':
      return { url: `https://line.me/R/share?text=${e(q)}` }
    case 'whatsapp':
      return { url: `https://wa.me/${to.replace(/\D/g, '')}?text=${e(q)}` }
    case 'youtube':
      return { url: `https://www.youtube.com/results?search_query=${e(q)}` }
    case 'shopee':
      return { url: SHOPEE[zone] ? `https://shopee.${SHOPEE[zone]}/${q && `search?keyword=${e(q)}`}` : 'https://shopee.com/' }
    case 'agoda':
      return { url: 'https://www.agoda.com/' }
    case 'airbnb':
      return { url: q ? `https://www.airbnb.com/s/${e(q)}/homes` : 'https://www.airbnb.com/' }
    default:
      return { url: '' }
  }
}

const english = new Map<string, Entry>()
/** 编号、网址、权限和逻辑都用中文那份的，只换给人看的字 */
function inEnglish(e: Entry): Entry {
  const had = english.get(e.id)
  const t = EN[e.id]
  if (had || !t) return had ?? e
  const v: Entry = {
    ...e,
    name: t.name ?? e.name,
    category: t.category,
    blurb: t.blurb,
    can: t.can,
    ...(e.cannot ? { cannot: t.cannot } : {}),
    ...(e.event ? { event: t.event } : {}),
    scopes: e.scopes.map((s) => ({ ...s, label: t.scopes[s.id] ?? s.id })),
    ...(e.setup
      ? {
          setup: {
            steps: t.setup?.steps ?? [],
            ...(e.setup.link ? { link: { ...e.setup.link, label: t.setup?.link ?? e.name } } : {}),
            // 占位的字没有另写的，就是两种语言一样
            fields: e.setup.fields.map((f) => ({ ...f, ...(t.setup?.fields[f.id] ?? { label: f.id }) })),
          },
        }
      : {}),
  }
  english.set(e.id, v)
  return v
}
/** 用现在的语言写的那份 */
export function entry(id: string): Entry | undefined {
  const e = CATALOG.find((c) => c.id === id)
  return e && lang() === 'en' ? inEnglish(e) : e
}
