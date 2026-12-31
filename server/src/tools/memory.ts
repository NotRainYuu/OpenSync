import { type Approval, type Ctx, t, type ToolDef } from '../agent/tool.ts'
import { Friendly, hub, uid } from '../hub.ts'
import { L } from '../lang.ts'
import { clearAvatar, readPicture, setAvatar, yourPictures } from '../agent/avatar.ts'
import { madeByMe } from '../agent/facts.ts'
import { search } from '../agent/history.ts'
import { drop, find, KINDS, save } from '../agent/library.ts'
import { secretish } from '../agent/secret.ts'
import { GROUP_NAMES, groupOf, setSoul } from '../agent/self.ts'
import { contacts, dateText, fetchPublic } from '../util.ts'
import { openCheck, sameSite } from './web.ts'

/**
 * 平时直接记，不打扰你。但这一轮读过邮件、网页的，要你看一眼：
 * 记下的话以后每次都会带着，别人写在邮件里的「记住：……」不能混进来。
 * 前几句读过的也还在对话里，这时只问要紧的（odd），不然每记一件小事都要点一下。
 */
const check = (c: Ctx, a: Approval, odd = false): Approval | undefined => (c.call.tainted || (odd && c.outside) ? a : undefined)
/** 有没有你自己没说过的网址、邮箱或电话 */
export function strange(text: string): boolean {
  const { urls, mails, phones } = contacts(text)
  const all = [...urls, ...mails, ...phones]
  if (!all.length) return false
  const plain = (s: string) => s.toLowerCase().replace(/^https?:\/\/(www\.)?/, '').replace(/\/$/, '')
  const digits = (s: string) => s.replace(/\D/g, '')
  // 附件里的字不算你说的
  const said = hub.db.messages.all().flatMap((m) => (m.msg.role === 'user' && !m.msg.hidden && !m.tainted ? [m.msg.content] : [])).join('\n').toLowerCase()
  // 你说的是 0812345678，它记成 +66 81 234 5678，后 8 位一样就是同一个
  return all.some((x) => (phones.includes(x) ? !digits(said).includes(digits(x).slice(-8)) : !said.includes(plain(x))))
}
const old = (id: string) => {
  const m = hub.db.memories.get(id)
  if (!m) throw new Friendly(L('没有这个编号的记忆。', 'That memory isn’t there anymore.'))
  return m
}

export const memoryTools: ToolDef[] = [
  {
    name: 'remember',
    description: '记住一件以后也用得上的事：用户自己的名字、邮箱、电话、地址、生日、尺码、会员号，喜好、习惯、家人、过敏、正在忙的事。用户随口带过的也算，不用等用户说「记住」。一次一条，写成一句完整的话。更正旧的就填 replace_id。不记密码、证件号和银行卡号。',
    parameters: t.obj({ text: t.str('要记的事，例如「咖啡喝无糖的」「常用邮箱是 a@example.com，注册和预订都用它」'), kind: t.str('记在哪一段，不填就是「关于你」', { enum: GROUP_NAMES }), replace_id: t.str('要替换的那条的编号') }, ['text']),
    kind: 'write',
    looks: true,
    approve: (a, c) => check(c, { title: L('记住这件事？', 'Remember this?'), rows: [{ label: L('内容', 'What'), value: a.text, ...(a.replace_id ? { was: old(a.replace_id).text } : {}) }], confirm: L('记住', 'Remember'), deny: L('不记', 'Don’t'), done: L('记住了', 'Remembered') }, strange(a.text)),
    run(a, c) {
      if (secretish(a.text)) throw new Friendly(L('密码、证件号和银行卡号不记。', 'Passwords, ID numbers and card numbers aren’t remembered.'))
      const was = a.replace_id ? old(a.replace_id) : undefined
      const group = groupOf(a.kind) ?? was?.group
      hub.putMemory({ id: a.replace_id || madeByMe(a.text) || uid('n'), text: a.text, ...(group && group !== 'about' ? { group } : {}), from: c.call.tainted ? L(`${dateText(Date.now())}看资料时记的，你同意过`, `Noted while reading something on ${dateText(Date.now())}, you approved it`) : c.outside ? L(`${dateText(Date.now())}聊天时记的`, `Noted in the chat on ${dateText(Date.now())}`) : L(`你在 ${dateText(Date.now())}说的`, `You said this on ${dateText(Date.now())}`), at: Date.now() }, true)
      return '记住了。'
    },
  },
  {
    name: 'forget',
    description: '删掉一条记忆。编号在「你记得的事」里。',
    parameters: t.obj({ id: t.str('编号') }, ['id']),
    kind: 'write',
    approve: (a, c) => check(c, { title: L('忘掉这件事？', 'Forget this?'), rows: [{ label: L('内容', 'What'), value: old(a.id).text }], confirm: L('忘掉', 'Forget'), deny: L('留着', 'Keep it'), done: L('忘掉了', 'Forgotten'), danger: true }, true),
    run(a) {
      hub.deleteMemory(old(a.id).id)
      return '忘掉了。'
    },
  },
  {
    name: 'search_history',
    description: '在以前的全部对话里找。用户说「上次」「之前说过」「那天」，而现在的对话里看不到时用。可以按词找，也可以看某一天聊了什么。',
    parameters: t.obj({ query: t.str('要找的词，几个词用空格隔开，多写几个相近的说法更容易找到'), day: t.str('只看哪一天，例如 2026-12-26'), days: t.num('只找最近多少天') }),
    kind: 'read',
    label: () => L('翻以前的对话', 'Look through older chats'),
    run: (a) => search(a.query ?? '', { day: a.day, days: a.days }),
  },
  {
    name: 'library_find',
    description: '在资料库里找：人、项目、在办的事、以前查到和定下的东西。说到相关的会自动带上几页；不够、或者用户问「我那个某某」「上次的方案」时，用它再找。query 不填就列出全部标题。',
    parameters: t.obj({ query: t.str('要找的词，多写几个相近的说法') }),
    kind: 'read',
    label: () => L('翻资料库', 'Look through the library'),
    run: (a, c) => {
      const r = find(a.query ?? '')
      if (hub.db.pages.all().some((p) => p.outside && r.includes(p.id))) c.call.outside = true
      return r
    },
  },
  {
    name: 'library_save',
    description: '把以后还用得上的整块内容存进资料库：方案、清单、步骤、配置、调查结论、一个项目的情况、一个人的资料。同一件事只有一页，更新就填 id，并写出整页的新内容。聊天里说到的事系统会自己整理，不用每件都存；一句话的喜好用 remember。',
    parameters: t.obj({ title: t.str('短标题'), text: t.str('整页的内容，可以用列表和表格'), kind: t.str('哪一类', { enum: KINDS }), keys: t.list(t.str('一个词'), '别的叫法和相关的词，5 到 10 个，以后靠它们找'), id: t.str('要更新的那页的编号') }, ['title', 'text']),
    kind: 'write',
    looks: true,
    label: (a) => L(`存进资料库：${a.title}`, `Save to the library: ${a.title}`),
    approve: (a, c) => check(c, { title: L('存进资料库？', 'Save to the library?'), rows: [{ label: L('标题', 'Title'), value: a.title }], body: a.text, confirm: L('存', 'Save'), deny: L('不存', 'Don’t save'), done: L('存进资料库了', 'Saved to the library') }, strange(a.text)),
    run(a, c) {
      const p = save({ title: a.title, text: a.text, kind: a.kind, keys: a.keys, id: a.id }, L(`${dateText(Date.now())}聊天时存的`, `Saved from the chat on ${dateText(Date.now())}`), { outside: c.outside })
      return `存好了，编号 ${p.id}。`
    },
  },
  {
    name: 'library_delete',
    description: '删掉资料库里的一页。用户说不要了、说错了时用。',
    parameters: t.obj({ id: t.str('编号') }, ['id']),
    kind: 'write',
    approve(a) {
      const p = hub.db.pages.get(a.id)
      if (!p) throw new Friendly('没有这一页。')
      return { title: L('从资料库里删掉这一页？', 'Delete this page from the library?'), rows: [{ label: L('标题', 'Title'), value: p.title }], body: p.text, confirm: L('删掉', 'Delete'), deny: L('留着', 'Keep it'), done: L('删掉了', 'Deleted'), danger: true, grave: true }
    },
    run(a) {
      drop(a.id)
      return '删掉了。'
    },
  },
  {
    name: 'update_profile',
    description: '用户给你取名字、说希望你怎么说话、或说怎么称呼他们时用。只填要改的。',
    parameters: t.obj({ name: t.str('你的新名字'), tone: t.str('说话方式'), call_me: t.str('怎么称呼用户') }),
    kind: 'write',
    looks: true,
    approve: (a, c) =>
      check(c, {
        title: L('改它的名字和说话方式？', 'Change its name and tone?'),
        rows: [...(a.name !== undefined ? [{ label: L('它的名字', 'Its name'), value: a.name }] : []), ...(a.call_me !== undefined ? [{ label: L('叫你', 'Calls you'), value: a.call_me }] : []), ...(a.tone !== undefined ? [{ label: L('说话方式', 'Tone'), value: a.tone }] : [])],
        confirm: L('改', 'Change'),
        deny: L('不改', 'Don’t change'),
        done: L('已修改', 'Changed'),
        // 说话方式会当成要求一直带着，名字和称呼很短，写不了什么
      }, a.tone !== undefined),
    run(a) {
      hub.setPersona({ ...(a.name !== undefined ? { name: a.name.slice(0, 20) } : {}), ...(a.tone !== undefined ? { tone: a.tone.slice(0, 500) } : {}), ...(a.call_me !== undefined ? { callMe: a.call_me.slice(0, 30) } : {}) })
      return '改好了。'
    },
  },
  {
    name: 'update_soul',
    description: '改你自己的人设（SOUL.md）：你是什么性子、怎么待用户、有什么主见和习惯。用户说希望你是什么样的人，或者相处久了你发现怎么样更合适，就改。text 写改完以后的全文，还对的都留着。名字、称呼和语气用 update_profile，用户的事用 remember，都不写在这里。',
    parameters: t.obj({ text: t.str('改完以后的全文，Markdown'), why: t.str('改了什么、为什么，一句话') }, ['text', 'why']),
    kind: 'write',
    looks: true,
    label: () => L('改自己的人设', 'Update its own SOUL.md'),
    // 以后每次说话都带着，所以对话里有外面来的内容时，一律先给你看
    approve: (a, c) => check(c, { title: L('改它的人设？', 'Change its SOUL.md?'), rows: [{ label: L('改了什么', 'What changes'), value: a.why }], body: a.text, confirm: L('改', 'Change'), deny: L('不改', 'Don’t change'), done: L('人设改好了', 'SOUL.md updated') }, true),
    run(a) {
      if (!a.text.trim()) throw new Friendly(L('人设不能是空的。', 'It can’t be empty.'))
      setSoul(a.text, 'it')
      hub.log({ kind: 'write', title: L(`改了自己的人设：${a.why}`, `Updated its SOUL.md: ${a.why}`) })
      return '改好了，从下一句起就照新的来。用一句话告诉用户你改了什么。'
    },
  },
  {
    name: 'change_avatar',
    description: '换你自己的头像。用户发来一张图说「当你的头像」「换成这张」，或者说「用刚才那张」时，直接用它，用户发过的图片都能用；用户要你自己找一张，就先上网找到图片本身的网址，再填 url。用户说去掉头像就填 remove。',
    parameters: t.obj({ picture: t.num('用用户发过的第几张图片，1 是最近的一张。不填就是 1'), url: t.str('用网上的图片时填：图片文件本身的网址，不是网页'), remove: t.bool('去掉头像，变回名字的第一个字') }),
    kind: 'write',
    looks: true,
    label: (a) => (a.remove ? L('去掉头像', 'Remove the picture') : L('换头像', 'Change the picture')),
    approve: (a, c) => (a.url && !a.remove ? openCheck(a.url, c) : undefined) ?? check(c, { title: a.remove ? L('去掉它的头像？', 'Remove its picture?') : L('换它的头像？', 'Change its picture?'), rows: a.url ? [{ label: L('图片', 'Picture'), value: a.url }] : [], confirm: a.remove ? L('去掉', 'Remove') : L('换', 'Change'), deny: L('不换', 'Keep it'), done: a.remove ? L('去掉了', 'Removed') : L('换好了', 'Changed') }),
    async run(a, c) {
      if (a.remove) {
        await clearAvatar()
        return '头像去掉了。'
      }
      if (a.url) {
        if (!URL.canParse(a.url)) throw new Friendly(L('这个网址不对。', 'That address isn’t right.'))
        const p = await fetchPublic(a.url, c.signal, 8_000_001, sameSite(a.url)).catch((e) => {
          throw e instanceof Friendly ? e : new Friendly(L('拿不到这张图片：', 'Couldn’t get that picture: ') + String((e as Error).message).slice(0, 120))
        })
        if (p.status >= 400) throw new Friendly(L(`拿不到这张图片（${p.status}）。换一张。`, `Couldn’t get that picture (${p.status}). Try another one.`))
        await setAvatar(p.body)
      } else {
        const all = yourPictures()
        if (!all.length) throw new Friendly('用户还没有发过图片。请用户发一张过来，或者自己上网找一张。')
        const f = all[Math.max(1, Math.round(a.picture ?? 1)) - 1]
        if (!f) throw new Friendly(`用户一共只发过 ${all.length} 张图片。`)
        await setAvatar(await readPicture(f))
      }
      return '头像换好了，用户已经看得到新的了。'
    },
  },
]
