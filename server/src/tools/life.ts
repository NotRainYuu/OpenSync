import { toText } from '../agent/files.ts'
import { t, type ToolDef } from '../agent/tool.ts'
import { demoDevices, demoDrive } from '../connectors/demo.ts'
import { drive } from '../connectors/google.ts'
import * as home from '../connectors/home.ts'
import { checkNumber } from '../connectors/phone.ts'
import { spotify } from '../connectors/spotify.ts'
import { didText, low } from '../agent/wording.ts'
import { Friendly, hub, uid } from '../hub.ts'
import { L } from '../lang.ts'
import { host } from '../pc.ts'
import { clip, whenText } from '../util.ts'

const ACT: Record<string, string> = { on: '打开', off: '关掉', toggle: '切换', set_temperature: '调温度', set_brightness: '调亮度', set_position: '调位置', open: '打开', close: '关上', lock: '锁上', unlock: '开锁', play: '播放', pause: '暂停' }
const ACT_EN: Record<string, string> = { on: 'Turn on', off: 'Turn off', toggle: 'Switch', set_temperature: 'Set temperature', set_brightness: 'Set brightness', set_position: 'Set position', open: 'Open', close: 'Close', lock: 'Lock', unlock: 'Unlock', play: 'Play', pause: 'Pause' }

/** 卡片上显示的一定是设备真正的名字，不是 AI 写的：它可能把大门锁写成「台灯」 */
async function real(id: string): Promise<home.Device> {
  if (!hub.demo) return home.device(id)
  const d = demoDevices().find((d) => d.id === id)
  if (!d) throw new Friendly('没有这个编号的设备。先用 home_devices 找。')
  return d
}

export const lifeTools: ToolDef[] = [
  {
    name: 'drive_search',
    description: '在 Google 云端硬盘里按名字和内容找文件，结果里有编号。不填 query 就是最近改过的。',
    parameters: t.obj({ query: t.str('要找的词') }),
    connectors: ['googledrive'],
    kind: 'read',
    outside: true,
    label: (a) => L(`在云端硬盘找${a.query ? `「${a.query}」` : '最近的文件'}`, a.query ? `Search Google Drive for “${a.query}”` : 'Look at recent files in Google Drive'),
    then: () => L('找文件', 'find the file'),
    async run(a) {
      if (hub.demo) return demoDrive
      const list = await drive.search(a.query ?? '')
      return list.length ? list.map((f) => `[${f.id}] ${f.name}，${whenText(Date.parse(f.modifiedTime))} 改过\n${f.webViewLink ?? ''}`).join('\n') : '没有找到文件。'
    },
  },
  {
    name: 'drive_read',
    description: '读云端硬盘里一个文件的文字：Google 文档、表格、幻灯片、PDF、Word、Excel。编号来自 drive_search。',
    parameters: t.obj({ id: t.str('编号'), tab: t.str('表格太长被省略时，只读这一张工作表') }, ['id']),
    connectors: ['googledrive'],
    kind: 'read',
    outside: true,
    label: () => L('读文件', 'Read a file'),
    then: () => L('读这个文件', 'read that file'),
    async run(a) {
      if (hub.demo) return '《搬家清单》：1. 退宽带 2. 改地址 3. 约搬家公司（演示数据）'
      const { file, data, mime } = await drive.read(a.id)
      // Google 自己的文档是导出来的，名字里就算写着 .docx 也不是 Word
      return `${file.name}\n\n${clip(await toText(data, mime, file.mimeType.startsWith('application/vnd.google-apps') ? '' : file.name, a.tab), 39_000)}`
    },
  },
  {
    name: 'home_devices',
    description: '看家里设备的状态和编号：灯、空调、窗帘、门锁、传感器、场景等。控制之前先用它找编号。',
    parameters: t.obj({ query: t.str('只看名字里有这个词的，例如「客厅」') }),
    connectors: ['homeassistant'],
    kind: 'read',
    label: () => L('看家里的设备', 'Check the devices at home'),
    then: () => L('看家里的设备', 'check the devices at home'),
    async run(a) {
      const list = hub.demo ? demoDevices() : await home.devices(a.query)
      return list.length ? list.map((d) => `[${d.id}] ${d.name}：${d.state}${d.detail ? '，' + d.detail : ''}`).join('\n') : '没有找到设备。'
    },
  },
  {
    name: 'home_control',
    description: '控制家里的一个设备或执行场景。编号来自 home_devices。',
    parameters: t.obj({ id: t.str('编号，例如 light.living_room'), action: t.str('做什么', { enum: [...home.ACTIONS] }), value: t.num('温度、亮度百分比或位置百分比'), name: t.str('设备的名字，照 home_devices 里的写') }, ['id', 'action']),
    connectors: ['homeassistant'],
    need: 'write',
    kind: 'write',
    label: (a) => L(`${ACT[a.action] ?? '控制'}${a.name ?? '设备'}`, `${ACT_EN[a.action] ?? 'Control'}${a.action?.startsWith('set_') ? ' on' : ''} ${a.name ?? 'the device'}`),
    then: () => L('控制它', 'control it'),
    async approve(a) {
      const d = await real(a.id)
      if (d.raw === 'unavailable') throw new Friendly(L(`${d.name} 离线，现在控制不了。`, `${d.name} is offline, so it can’t be controlled right now.`))
      const act = home.verb(a.id, a.action)
      const what = L(`${ACT[act] ?? a.action}${a.value !== undefined ? ` ${a.value}` : ''}`, `${ACT_EN[act] ?? a.action}${a.value !== undefined ? ` to ${a.value}` : ''}`)
      const base = { title: `${what} · ${d.name}`, rows: [{ label: L('设备', 'Device'), value: d.name === d.id ? d.id : L(`${d.name}（${d.id}）`, `${d.name} (${d.id})`) }], confirm: what, deny: L('不用', 'Decline'), done: L(`${d.name}：已${what}`, `${d.name}: ${low(didText(what))}`) }
      // 门锁、车库门和报警器每次都问，灯和空调可以记住
      return home.risky(d, a.action) ? { ...base, danger: true, grave: true } : { ...base, always: home.grantFor(d) }
    },
    async run(a, c) {
      if (hub.demo) return `好了，${(await real(a.id)).name} 已${ACT[a.action]}。（演示）`
      const d = await home.control(a.id, a.action, a.value)
      if (d.raw === 'unavailable') throw new Friendly(L(`${d.name} 离线，没有控制到。`, `${d.name} is offline, so nothing happened.`))
      if (d.raw === 'jammed') throw new Friendly(L(`${d.name} 卡住了，没有锁好，要人去看一下。`, `${d.name} is jammed and didn’t lock. Someone has to check it.`))
      const now = `${d.name} 现在：${d.state}${d.detail ? '，' + d.detail : ''}`
      if (home.arrived(d, a.action)) return now
      c.done = L(`${d.name}：已发出指令，还没看到变化`, `${d.name}: told to, no change seen yet`)
      return `${now}。指令已经发出，但还没看到变化，可能要等几秒。照实告诉用户，不要说已经好了，也不要马上再发一次；要确认就用 home_devices 再看。`
    },
  },
  {
    name: 'music_play',
    description: '在 Spotify 上找到并播放歌曲、专辑、歌手或歌单。',
    parameters: t.obj({ query: t.str('歌名加歌手，或专辑、歌手、歌单的名字，或一种感觉'), type: t.str('默认 track', { enum: ['track', 'album', 'artist', 'playlist'] }) }, ['query']),
    connectors: ['spotify'],
    need: 'write',
    kind: 'write',
    free: '放错了随时能停',
    label: (a) => L(`放「${a.query}」`, `Play “${a.query}”`),
    then: () => L('放歌', 'play it'),
    run: (a) => (hub.demo ? `正在放：${a.query}（演示）` : spotify.play(a.query, a.type ?? 'track')),
  },
  {
    name: 'music_control',
    description: '控制 Spotify：暂停、继续、下一首、上一首，或看现在放的是什么。',
    parameters: t.obj({ action: t.str('做什么', { enum: ['pause', 'resume', 'next', 'previous', 'status'] }) }, ['action']),
    connectors: ['spotify'],
    need: 'write',
    kind: 'write',
    free: '暂停和切歌随时能改回来',
    looks: (a) => a.action === 'status',
    label: (a) => L(
      { pause: '暂停', resume: '继续播放', next: '切到下一首', previous: '切到上一首', status: '看正在放什么' },
      { pause: 'Pause the music', resume: 'Resume the music', next: 'Skip to the next song', previous: 'Go back to the last song', status: 'Check what’s playing' },
    )[a.action as 'pause'] ?? L('控制音乐', 'Control the music'),
    then: () => L('控制音乐', 'control the music'),
    run: (a) => (hub.demo ? '好了。（演示）' : spotify.control(a.action)),
  },
  {
    name: 'music_playlist',
    description: '在 Spotify 里新建一个歌单并加上你挑的歌。',
    parameters: t.obj({ name: t.str('歌单名'), songs: t.list(t.str('歌名 歌手'), '10 到 30 首') }, ['name', 'songs']),
    connectors: ['spotify'],
    need: 'write',
    kind: 'write',
    free: '只多一个歌单，不动原来的',
    label: (a) => L(`建歌单「${a.name}」`, `Create the playlist “${a.name}”`),
    then: () => L('建歌单', 'create the playlist'),
    run: (a) => (hub.demo ? `建好了歌单「${a.name}」，${a.songs.length} 首。（演示）` : spotify.playlist(a.name, a.songs)),
  },
  {
    name: 'phone_call',
    description: '替用户打电话给商家：订位、改时间、问问题。会先显示一张卡片，写明打给谁、为什么、会告诉对方哪些信息，用户点「拨打」才会打；打完你会拿到结果和对话全文。号码要来自用户或查到的公开信息。也能用用户自己的手机号、WhatsApp 或微信语音打给认识的人：那样要用户自己点拨打，接通后由你说。',
    parameters: t.obj(
      {
        name: t.str('打给谁，例如「微笑牙科」'),
        number: t.str('带国家区号的号码，例如 +1 202 555 0118。用微信打的不用填'),
        app: t.str('从哪里打：phone 普通电话；whatsapp、wechat 是它们的语音通话。用户没说就填 phone', { enum: ['phone', 'whatsapp', 'wechat'] }),
        purpose: t.str('一句话目的，例如「把明天 11:00 的预约改到 15:30」'),
        details: t.str('给打电话的 AI 的补充：可以接受的其他时间、底线等。会显示在卡片上。用户的个人信息（名字、电话、病情等）不要写在这里，写在 shares 里'),
        language: t.str('说什么语言，例如 th-TH、zh-CN、en-US。按对方所在的地方选'),
        shares: t.list(t.obj({ label: t.str('是什么，例如「称呼」'), value: t.str('内容') }, ['label', 'value']), '办这件事必须告诉对方的用户信息。用户能一项一项关掉。没有就不填'),
      },
      ['name', 'purpose', 'language'],
    ),
    // 先用你自己的号码；电脑没开着、又连了 Twilio 的，就用 Twilio
    connectors: (a) => (a.app === 'whatsapp' || a.app === 'wechat' ? ['mycall'] : hub.demo || (!host() && hub.isOn('phone')) ? ['phone', 'mycall'] : ['mycall', 'phone']),
    need: 'write',
    kind: 'ui',
    free: '卡片上点了「拨打」才会打',
    then: (a) => L(`打给${a.name}`, `call ${a.name}`),
    run(a, c) {
      const app = c.via === 'mycall' ? ((a.app ?? 'phone') as 'phone' | 'whatsapp' | 'wechat') : undefined
      if (a.number) a.number = checkNumber(a.number)
      else if (app !== 'wechat') throw new Friendly('要填 number。不知道号码就先查，或者问用户。')
      if (!/^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$/.test(a.language)) throw new Friendly('language 要写成 th-TH 这样。')
      return c.hold({ type: 'call', name: a.name, number: a.number ?? '', ...(app ? { app } : {}), purpose: a.purpose + (a.details ? L(`\n补充：${a.details}`, `\nDetails: ${a.details}`) : ''), shares: (a.shares ?? []).slice(0, 8).map((s: any) => ({ id: uid('h'), label: s.label, value: s.value, on: true })), status: 'waiting', lines: [], ...(hub.demo ? { simulated: true } : {}) })
    },
  },
]
