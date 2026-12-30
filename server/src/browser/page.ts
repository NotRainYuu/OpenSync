/**
 * 放进网页里的脚本，在单独的环境里运行，网页自己看不见也改不了它。
 * 把网页变成很短的文字给 AI 看：只有看得见的内容，能点能填的带编号。这样每一步只要几百到几千字。
 */
export interface Line {
  /** 在网页里从上往下的位置 */
  y: number
  text: string
}
export interface Gate {
  /** code 验证码；login 登录；captcha 人机验证 */
  kind: 'code' | 'login' | 'captcha'
  /** 网页上旁边的说明，例如「已发到 138****0000」 */
  hint: string
  /** 网页说哪里不对 */
  error: string
  /** 还没到填它的时候：前面有没填的，或者验证码还没发出来 */
  early?: boolean
  /** 整页就是一个二维码 */
  qr?: boolean
}
/** 点下去、按回车，真正会按到什么 */
export interface Aim {
  kind: 'button' | 'link' | 'field' | 'none'
  /** 那个按钮的名字。没写名字的是空的 */
  name: string
  /** 名字以外的线索：class、id、表单交到哪里 */
  hint: string
  /** 只写着「确定」的，旁边说的是什么 */
  around: string
  /** 回车就会发出去的输入框：聊天、评论 */
  chat: boolean
  /** 真的是按钮，不是整块能点的一段字 */
  real: boolean
  secret: '' | 'password' | 'code' | 'card'
  /** 写好了还没发的那一段 */
  draft?: { id: number; value: string; label: string }
  /** 这张表里已经填了什么 */
  filled: { label: string; value: string }[]
}
/** 没有登录框了，但还不算弄好。phone 在等手机上确认；wait 在找回密码、空白页之类；choose 要选一下（信任设备……）；slow 还在转圈 */
export type Mid = '' | 'phone' | 'wait' | 'choose' | 'slow'
export interface Spot {
  x: number
  y: number
  name: string
  kind: string
  /** 被什么挡住了 */
  under?: string
  error?: string
}
export interface Focus {
  kind: 'text' | 'password' | 'code' | 'email' | 'tel' | 'number' | 'url' | 'search' | 'multi'
  label: string
  value: string
}
export interface InPage {
  /** prefix 是这个框架的编号前缀 */
  snap(prefix: string): { lines: Line[]; top: number; height: number; full: number }
  frame(el: Element, id: string): boolean
  spot(id: number): Spot
  into(id: number): { ok: boolean; error?: string }
  pick(id: number, want: string): string
  info(id: number): { name: string; kind: string; secret: string; value: string; form: string; multi: boolean } | undefined
  /** id 是 0 时看光标在哪里 */
  aim(id: number, enter: boolean): Aim | undefined
  /** 截图前把密码和验证码盖住，截完再放开 */
  mask(on: boolean): void
  gate(): Gate | undefined
  /** login：等的是登录，看看「登录」按钮还在不在 */
  mid(login: boolean): Mid
  code(): { n: number; typed: number } | undefined
  codeAt(i: number): boolean
  submit(): { x: number; y: number } | undefined
  quiet(): number
  focus(): Focus | undefined
  next(): boolean
  /** 你要在画面上点了：下拉框的选项画在网页里，不然画面里看不见 */
  ease(): void
  /** 日期、时间这类只认一种写法的框，光标在里面就直接改。不是这类的返回 false */
  put(text: string): boolean
  /** 选中的字，复制用 */
  chosen(): string
  /** 网页上的链接：[写的什么, 网址] */
  links(): [string, string][]
  title(): string
}

/** en：说给你听的几句用英文。这里面拿不到外面的东西，所以传进来 */
export function inPage(en = false) {
  const g = globalThis as unknown as { __a?: InPage }
  if (g.__a) return
  const L = (zh: string, english: string) => (en ? english : zh)
  const ids = new WeakMap<Element, number>()
  const els = new Map<number, WeakRef<Element>>()
  const frames = new WeakMap<Element, string>()
  let n = 0
  let pre = ''
  const idOf = (el: Element) => {
    let i = ids.get(el)
    if (!i) ids.set(el, (i = ++n)), els.set(i, new WeakRef(el))
    return i
  }
  const byId = (i: number) => {
    const el = els.get(i)?.deref()
    return el?.isConnected ? el : undefined
  }
  const tidy = (s: string | null | undefined, max = 80) => {
    // 网页自己写的「[12 …]」不能和编号混在一起
    const t = (s ?? '').replace(/[\s\u200b\u00a0]+/g, ' ').replace(/\[(?=✓|[a-z]*\d+[ \]])/g, '［').trim()
    return t.length > max ? t.slice(0, max) + '…' : t
  }
  const box = (el: Element) => el.getBoundingClientRect()
  const shown = (el: Element) => {
    const c = el as HTMLElement
    if (!c.checkVisibility?.({ visibilityProperty: true })) return false
    const r = box(el)
    return r.width > 1 && r.height > 1
  }
  const FIELD = 'input,textarea,select,[contenteditable=""],[contenteditable=true]'
  const SKIP = /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|HEAD|META|LINK|OBJECT|EMBED|svg|SVG|PATH|BR|HR)$/
  const ROLE = /^(button|link|checkbox|radio|tab|menuitem|menuitemcheckbox|menuitemradio|option|combobox|switch|textbox|searchbox|slider|spinbutton|treeitem)$/

  const labelOf = (el: Element): string => {
    const e = el as HTMLInputElement
    const by = el.getAttribute('aria-labelledby')
    const root = el.getRootNode() as Document | ShadowRoot
    const linked = by && tidy(by.split(/\s+/).map((i) => root.getElementById?.(i)?.textContent ?? '').join(' '))
    return (
      tidy(el.getAttribute('aria-label')) ||
      linked ||
      tidy([...(e.labels ?? [])].map((l) => l.innerText).join(' ')) ||
      tidy(e.placeholder) ||
      tidy(el.getAttribute('data-placeholder')) ||
      tidy(el.getAttribute('title'))
    )
  }
  /** 输入框前面紧挨着的字，没有标签时用 */
  const before = (el: Element): string => {
    for (let p: Element | null = el, i = 0; p && i < 3; p = p.parentElement, i++) {
      for (let q = p.previousSibling; q; q = q.previousSibling) {
        // 隔着别的输入框的字，说的是那一个
        if (q.nodeType === 1 && ((q as Element).matches(FIELD) || (q as Element).querySelector(FIELD))) return ''
        const t = tidy(q.nodeType === 3 ? q.textContent : q.nodeType === 1 ? (q as HTMLElement).innerText : '', 40)
        if (t) return t
      }
    }
    return ''
  }
  const fieldName = (el: Element) => labelOf(el) || before(el) || tidy(el.getAttribute('name'))
  const PUSH = /^(button|submit|reset|image)$/
  const nameOf = (el: Element): string => {
    if (el.tagName === 'INPUT' && PUSH.test(typeOf(el))) return tidy((el as HTMLInputElement).value) || labelOf(el) || tidy(el.getAttribute('alt')) || (typeOf(el) === 'submit' ? L('提交', 'Submit') : '')
    if (el.matches(FIELD)) return fieldName(el)
    const e = el as HTMLElement
    const img = el.querySelector('img[alt]:not([alt=""]),svg title')
    const inner = el.querySelector('[aria-label],[title]')
    const href = el.tagName === 'A' ? (el as HTMLAnchorElement).pathname.split('/').filter(Boolean).at(-1) : ''
    return tidy(el.getAttribute('aria-label')) || tidy(e.innerText) || labelOf(el) || tidy(img?.getAttribute('alt') ?? img?.textContent) || tidy(inner?.getAttribute('aria-label') ?? inner?.getAttribute('title')) || (href && '→' + tidy(href, 24)) || tidy((el as HTMLInputElement).value) || tidy(el.getAttribute('class')?.match(/[a-z]*(?:close|menu|search|next|prev|cart|play|more|share|like|user|login|send|submit|pay|delete|trash)[a-z]*/i)?.[0], 24)
  }
  const typeOf = (el: Element) => (el as HTMLInputElement).type?.toLowerCase() ?? ''
  const isText = (el: Element) => el.matches('textarea,[contenteditable=""],[contenteditable=true]') || (el.tagName === 'INPUT' && !/^(button|submit|reset|image|checkbox|radio|file|range|color|hidden)$/.test(typeOf(el))) || /^(textbox|searchbox)$/.test(el.getAttribute('role') ?? '')

  const CODE = /otp|one.?time|2fa|mfa|totp|pass.?code|verif|(security|sms|auth|login|sign.?in|confirm)[\s_-]?code|验证码|校验码|动态码|动态口令|确认码|认证码|驗證碼|รหัส\s*(otp|ยืนยัน)|認証コード|확인.?코드|인증.?번호/i
  const NOTCODE = /coupon|promo|gift|zip|postal|post.?code|area|country|refer|invit|discount|voucher|track|order|product|stock|item|优惠|兑换|邀请|邮编|区号|推荐|单号|编号|订单|快递|股票|商品|代码/i
  const PICTURE = /图形|图片|圖形|captcha|看不清|kaptcha/i
  /** 曾经是密码框的，点了「显示密码」也还是密码 */
  const once = new WeakSet<Element>()
  /** 这个输入框是不是只有你能填 */
  const secretOf = (el: Element): '' | 'password' | 'code' | 'card' => {
    if (el.tagName !== 'INPUT') return ''
    const e = el as HTMLInputElement
    const auto = e.autocomplete ?? ''
    if (/one-time-code/.test(auto)) return 'code'
    if (/^cc-|cc-(number|csc|exp)/.test(auto)) return 'card'
    if (typeOf(el) === 'password') return once.add(el), 'password'
    if (!isText(el)) return ''
    if (once.has(el) || /(current|new)-password/.test(auto) || (/^(text|)$/.test(typeOf(el)) && /passw(or)?d|pwd|密码|密碼|รหัสผ่าน/i.test([e.name, e.id, e.placeholder, labelOf(el)].join(' ')) && !/mail|user|phone|邮箱|账号|手机/i.test([e.name, e.placeholder].join(' ')))) return 'password'
    if (isGroup(e) && inputs().filter(isGroup).length >= 4) return 'code'
    if (!isText(el) || !/^(text|tel|number|)$/.test(typeOf(el))) return ''
    const each = [e.name, e.id, e.placeholder, fieldName(el)]
    const words = each.join(' ')
    if (/card.?(num|no)|cvv|cvc|卡号|安全码|信用卡/i.test(words)) return 'card'
    return (CODE.test(words) || /^(code|验证|驗證)$/i.test(fieldName(el)) || ([e.name, e.id].some((w) => /^code$/i.test(w)) && /验证码|短信|two.?(factor|step)|2fa|otp|verif|sent/i.test(tidy(around(el), 400)))) && !NOTCODE.test(words) && !(e.maxLength > 0 && e.maxLength > 12) ? 'code' : ''
  }

  /** 它所在的那一小块里写了什么 */
  const around = (el: Element): string => {
    const box = el.closest('[role=dialog],[role=alertdialog],dialog,form')
    if (box) return (box as HTMLElement).innerText ?? ''
    let p: Element | null = el
    for (let i = 0; i < 4 && p?.parentElement && p.parentElement !== document.body && (p as HTMLElement).innerText.length < 80; i++) p = p.parentElement
    return (p as HTMLElement | null)?.innerText ?? ''
  }

  /** 只认一种写法的框，和怎么写 */
  const SHAPE: Record<string, string> = { date: '2026-12-31', time: '18:30', 'datetime-local': '2026-12-31T18:30', month: '2026-12', week: '2026-W52' }
  const shape = (el: Element) => (el.tagName === 'INPUT' && SHAPE[typeOf(el)] ? `（写成 ${SHAPE[typeOf(el)]}）` : '')

  const show = (el: Element): string => {
    const id = pre + idOf(el)
    const role = el.getAttribute('role') ?? ''
    const e = el as HTMLInputElement
    const name = nameOf(el)
    const off = e.disabled || el.getAttribute('aria-disabled') === 'true' ? ' 不能点' : ''
    if (el.tagName === 'SELECT') {
      const s = el as unknown as HTMLSelectElement
      const all = [...s.options].map((o) => tidy(o.text, 30))
      return `[${id} 下拉 ${name} = ${tidy(s.selectedOptions[0]?.text, 30) || '空'}；可选 ${all.slice(0, 15).join('｜')}${all.length > 15 ? `…共 ${all.length} 个` : ''}${off}]`
    }
    if (isText(el)) {
      const secret = secretOf(el)
      const v = 'value' in e ? e.value : tidy((el as HTMLElement).innerText)
      return `[${id} 输入 ${name}${secret === 'password' ? '（密码，只能用户填）' : secret === 'code' ? '（验证码，只能用户填）' : secret === 'card' ? '（卡号，只能用户填）' : shape(el)} = ${v ? (secret ? '已填' : tidy(v, 60)) : '空'}${off}]`
    }
    const t = typeOf(el)
    if (t === 'checkbox' || t === 'radio' || /^(checkbox|radio|switch|menuitemcheckbox|menuitemradio)$/.test(role)) return `[${id} ${e.checked || el.getAttribute('aria-checked') === 'true' ? '☑' : '☐'} ${name || before(el)}${off}]`
    if (t === 'file') return `[${id} 上传文件 ${name}]`
    const on = el.getAttribute('aria-selected') === 'true' || (el.hasAttribute('aria-current') && el.getAttribute('aria-current') !== 'false') ? '✓' : ''
    const open = el.getAttribute('aria-expanded') === 'true' ? ' 已展开' : ''
    return `[${id} ${on}${name || (el.tagName === 'A' ? '链接' : '按钮')}${open}${off}]`
  }

  const clicky = (el: Element, style: CSSStyleDeclaration) => {
    if (el.matches('a[href],button,summary,input,select,textarea')) return typeOf(el) !== 'hidden'
    if (ROLE.test(el.getAttribute('role') ?? '') || el.matches('[contenteditable=""],[contenteditable=true],[onclick]')) return true
    if (style.cursor !== 'pointer') return false
    const up = el.parentElement
    return !up || getComputedStyle(up).cursor !== 'pointer'
  }

  const snap: InPage['snap'] = (prefix) => {
    pre = prefix
    const lines: Line[] = []
    let cur = ''
    let at = 0
    const flush = () => {
      const t = cur.replace(/ {2,}/g, ' ').trim()
      if (t && lines.at(-1)?.text !== t) lines.push({ y: Math.round(at + scrollY), text: t })
      cur = ''
    }
    const add = (s: string, y: number) => {
      if (!cur) at = y
      cur += (cur && !cur.endsWith(' ') ? ' ' : '') + s
      if (cur.length > 400) flush()
    }
    const walk = (node: Node, inside: boolean) => {
      if (node.nodeType === 3) {
        if (inside) return
        const t = tidy(node.textContent, 2000)
        if (!t) return
        const r = document.createRange()
        r.selectNodeContents(node)
        const b = r.getBoundingClientRect()
        if (b.width > 0 && b.height > 0) add(t, b.top)
        return
      }
      if (node.nodeType !== 1) return
      const el = node as HTMLElement
      if (SKIP.test(el.tagName) || el.getAttribute('aria-hidden') === 'true') return
      const style = getComputedStyle(el)
      if (style.display === 'none') return
      if (el.tagName === 'IFRAME') {
        const id = frames.get(el)
        if (id && shown(el)) flush(), lines.push({ y: Math.round(box(el).top + scrollY), text: `\u0000${id}` })
        return
      }
      // 勾选框的标签里就是它的名字，不用写两遍
      const ctl = el.tagName === 'LABEL' ? (el as HTMLLabelElement).control : null
      if (ctl && !el.querySelector('a[href],button')) {
        const tick = /^(checkbox|radio)$/.test(typeOf(ctl))
        if (tick && (el.contains(ctl) || !shown(ctl))) {
          if (shown(el)) add(show(ctl), box(el).top)
          return
        }
        if (!el.contains(ctl) && shown(ctl) && nameOf(ctl) === tidy(el.innerText)) return
      }
      const r = box(el)
      // 完全不占地方、内容也藏起来的，例如收起来的菜单
      if ((r.width < 2 || r.height < 2) && /hidden|clip/.test(style.overflow) && style.position !== 'static') return
      const block = !/^(inline|contents)/.test(style.display) || /^(LI|TR|P|DIV|H\d)$/.test(el.tagName)
      let within = inside
      if (!inside && style.visibility !== 'hidden' && clicky(el, style) && (r.width > 1 || el.matches('input'))) {
        // 整张卡片都能点时，里面的字和按钮照样要看得见
        const big = !el.matches('button,select,input,textarea') && !isText(el) && (tidy(el.innerText, 400).length > 120 || !!el.querySelector('button,input,select,textarea,a[href]'))
        if (block) flush()
        if (big) add(`[${pre}${idOf(el)} 整块可点]`, r.top)
        else {
          const s = show(el)
          add(s, r.top)
          within = true
        }
        if (within) {
          if (block) flush()
          return
        }
      }
      if (/^H[1-6]$/.test(el.tagName) || el.getAttribute('role') === 'heading') flush(), (cur = '# '), (at = r.top)
      else if (block) flush()
      if (el.tagName === 'IMG') {
        const alt = tidy(el.getAttribute('alt'), 60)
        if (alt && shown(el)) add(`（图：${alt}）`, r.top)
      }
      const kids = el.shadowRoot ? el.shadowRoot.childNodes : el.tagName === 'SLOT' ? (el as HTMLSlotElement).assignedNodes().length ? (el as HTMLSlotElement).assignedNodes() : el.childNodes : el.childNodes
      if (style.visibility !== 'hidden' || el.children.length) for (const k of kids) if (k.nodeType !== 3 || style.visibility !== 'hidden') walk(k, within)
      if (cur === '# ') cur = ''
      if (block || /^H[1-6]$/.test(el.tagName)) flush()
      else if (/^(TD|TH)$/.test(el.tagName) && cur) cur += ' |'
    }
    if (document.body) walk(document.body, false)
    flush()
    return { lines, top: Math.round(scrollY), height: innerHeight, full: document.documentElement.scrollHeight }
  }

  const hitAt = (x: number, y: number): Element | null => {
    let h = document.elementFromPoint(x, y)
    while (h?.shadowRoot) {
      const d = h.shadowRoot.elementFromPoint(x, y)
      if (!d || d === h) break
      h = d
    }
    return h
  }
  const holds = (a: Node, b: Node | null): boolean => {
    for (let p: Node | null = b; p; p = p.parentNode ?? (p as ShadowRoot).host ?? null) if (p === a) return true
    return false
  }
  const spot: InPage['spot'] = (id) => {
    const el = byId(id) as HTMLElement | undefined
    if (!el) return { x: 0, y: 0, name: '', kind: '', error: L('这个编号已经不在网页上了', 'this number is no longer on the page') }
    let target: HTMLElement = el
    // 有的勾选框本身藏起来，点的是它的标签
    if (!shown(el) || (el.matches('input') && getComputedStyle(el).opacity === '0' && box(el).width < 3)) target = ((el as HTMLInputElement).labels?.[0] as HTMLElement | undefined) ?? el
    const inView = () => {
      const r = box(target)
      return r.top >= 0 && r.bottom <= innerHeight && r.left >= 0 && r.right <= innerWidth
    }
    if (!inView()) target.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' })
    const out = { name: nameOf(el), kind: el.tagName.toLowerCase() }
    const rects = [...target.getClientRects()].filter((r) => r.width > 1 && r.height > 1)
    if (!rects.length) return { x: 0, y: 0, ...out, error: L('它现在看不见', 'it is not visible right now') }
    let under = ''
    for (const r of rects)
      for (const [fx, fy] of [[0.5, 0.5], [0.2, 0.5], [0.8, 0.5], [0.5, 0.2], [0.5, 0.8]] as const) {
        const l = Math.max(r.left, 0)
        const t = Math.max(r.top, 0)
        const x = l + (Math.min(r.right, innerWidth) - l) * fx
        const y = t + (Math.min(r.bottom, innerHeight) - t) * fy
        const h = hitAt(x, y)
        if (!h) continue
        const lab = h.closest?.('label') as HTMLLabelElement | null
        if (holds(target, h) || holds(h, target) || lab?.control === el) return { x, y, ...out }
        under ||= nameOf(h) || h.tagName.toLowerCase()
      }
    return { x: 0, y: 0, ...out, under: under || L('别的东西', 'something else') }
  }

  const isGroup = (e: HTMLInputElement) => e.maxLength === 1 && /^(text|tel|number|password|)$/.test(typeOf(e))
  const deep = (sel: string, root: Document | ShadowRoot = document): Element[] => {
    const out = [...root.querySelectorAll(sel)]
    for (const h of root.querySelectorAll('*')) if (h.shadowRoot) out.push(...deep(sel, h.shadowRoot))
    return out
  }
  const inputs = () => (deep('input') as HTMLInputElement[]).filter((e) => typeOf(e) !== 'hidden' && !e.disabled && shown(e))
  const codeFields = (list = inputs()): HTMLInputElement[] => {
    const group = list.filter(isGroup)
    if (group.length >= 4 && group.length <= 8) return group
    const one = list.filter((e) => secretOf(e) === 'code' && !PICTURE.test([e.name, e.id, e.placeholder, fieldName(e)].join(' ')))
    return one.slice(0, 1)
  }
  /** 网页上红字或提示框里说的问题 */
  const complaint = () => {
    const bad = /错误|不正确|有误|无效|失效|过期|超时|重新输入|重新获取|失败|incorrect|invalid|expired|wrong|try again|didn.t match|not match|ไม่ถูกต้อง|หมดอายุ/i
    for (const el of deep('[role=alert],[aria-live],[class*=error i],[class*=err-],[class*=warn i],[class*=tip i],[class*=toast i],[class*=message i]')) {
      const t = tidy((el as HTMLElement).innerText, 90)
      if (t && bad.test(t) && shown(el)) return t
    }
    return ''
  }
  const near = (el: Element) => {
    const want = /发送|已发|发到|短信|邮件|邮箱|手机|应用|位|sent|text|email|phone|app|digit|ส่ง/i
    for (let p = el.parentElement, i = 0; p && i < 6; p = p.parentElement, i++) {
      const t = (p.innerText ?? '').split('\n').map((s) => tidy(s, 90)).filter((s) => s.length > 5 && want.test(s))
      const best = t.find((s) => /\d{2,}|\*{2,}|@|•/.test(s)) ?? t[0]
      if (best) return best
    }
    return ''
  }
  const SEND = /^(点击|免费|立即)?(获取|发送|取得)(短信|手机|邮箱|语音)?(验证码|校验码|动态码|动态密码)$|^(send|get|request)( me)?( an?| the)? ?(sms |verification |security |login )?(code|otp)$|^(ขอ|รับ|ส่ง)\s?(รหัส)?\s?otp$/i
  const gate: InPage['gate'] = () => {
    const list = inputs()
    const text = tidy(document.body?.innerText, 3000)
    if (/^(just a moment|请稍候|attention required|verify you are human|安全验证|人机验证|robot check|访问验证)/i.test(document.title.trim()) || (text.length < 600 && /verify(ing)? you are (a )?human|确认您是真人|向右滑动|拖动.{0,6}滑块|完成.{0,6}(安全|人机)?验证后|请完成(安全|人机)?验证/i.test(text)))
      return { kind: 'captcha', hint: '', error: '' }
    const code = codeFields(list)
    if (code[0]) {
      const form = code[0].form ?? code[0].closest('form,[role=dialog],section,main') ?? document
      const early = list.some((e) => !code.includes(e) && !e.value && /^(text|tel|email|number|)$/.test(typeOf(e)) && form.contains(e) && !PICTURE.test(fieldName(e)))
      // 「获取验证码」还能点，说明还没发出来
      const unsent = (deep('button,a,[role=button],span,div') as HTMLElement[]).some((b) => b.childElementCount < 3 && SEND.test(tidy(b.innerText, 24)) && !(b as HTMLButtonElement).disabled && b.getAttribute('aria-disabled') !== 'true' && shown(b))
      return { kind: 'code', hint: near(code[0]), error: complaint(), ...(early || unsent ? { early: true } : {}) }
    }
    const pass = list.find((e) => secretOf(e) === 'password')
    if (pass) return { kind: 'login', hint: '', error: complaint() }
    const name = list.find((e) => /username|email|tel/.test(e.autocomplete) || (/^(email|tel|text)$/.test(typeOf(e)) && /user|email|e-mail|phone|account|login|账号|帐号|手机号|邮箱|用户名/i.test([e.name, e.id, e.placeholder, fieldName(e)].join(' '))))
    if (name && /login|sign.?in|passport|account|auth|sso|forgot|recover|reset|登录|登錄|找回|重置|忘记|เข้าสู่ระบบ/i.test(location.pathname + location.hostname + document.title)) return { kind: 'login', hint: '', error: complaint() }
    // 整页就是一个扫码登录
    if (text.length < 800 && /(log ?in|sign ?in)\b.{0,40}\bqr\b|\bqr\b.{0,40}(log ?in|sign ?in)|(扫码|扫一扫|二维码).{0,20}登[录入錄]|登[录入錄].{0,20}(扫码|扫一扫|二维码)/i.test(text)) return { kind: 'login', hint: L('用手机扫码', 'Scan it with your phone'), error: '', qr: true }
    return undefined
  }

  const mid: InPage['mid'] = (login) => {
    const text = tidy(document.body?.innerText, 1200)
    if (!text && !inputs().length) return 'wait'
    const short = text.length < 900
    const all = `${tidy(document.title)} ${text}`
    if (short && /(在|到|用|查看)(你|您)?的?手机|手机上(点|確|确|批|允)|check your (phone|device)|(tap|press) (yes|approve)|approve (the |this |your )?(sign|log|request|notif)|open the .{0,24} app/i.test(all)) return 'phone'
    if (short && /找回密码|重置密码|忘记密码？?$|(reset|recover|forgot) (your )?password|account recovery|未能连接|连不上这个网站|this site cannot be reached|bad gateway|service unavailable|gateway time-?out/i.test(all)) return 'wait'
    if (short && /信任(此|这|该|本)?(台|个)?(设备|浏览器)|trust (this|your) (device|browser)|保持登录|stay signed in|记住(此|这|该)?(台|个)?设备|remember this (device|browser)|(选择|换)(一种|其他)?.{0,4}(验证|登录)方式|(choose|try) (a|another|how).{0,20}(way|verif|sign)/i.test(all)) return 'choose'
    // 「登录」按钮还在，就是还没登录
    if (login)
      for (const b of deep('a,button,[role=button],input[type=submit]')) {
        const t = tidy((b as HTMLInputElement).value || b.textContent, 14)
        if (/^(请?登录|登入|登錄|注册\s?[/／|]\s?登录|登录\s?[/／|]\s?注册|log ?in|sign ?in|เข้าสู่ระบบ)$/i.test(t) && shown(b)) return 'wait'
      }
    if (short && /(验证|登录|加载|跳转|处理)中|正在(验证|登录|加载|跳转|处理)|请稍(候|等)|verifying|signing (you )?in|redirecting|loading|please wait/i.test(all)) return 'slow'
    for (const e of deep('[aria-busy=true],[role=progressbar],[class*=spinner i],[class*=loading i],[class*=loader i]')) {
      const r = box(e)
      if (r.width >= 12 && r.height >= 12 && r.top < innerHeight && r.bottom > 0 && shown(e) && getComputedStyle(e).opacity !== '0') return 'slow'
    }
    return ''
  }

  const CHAT = /发消息|说点|说些|评论|回复|留言|弹幕|message|comment|reply|\bchat\b/i
  const isMulti = (el: Element) => el.matches('textarea,[contenteditable=""],[contenteditable=true]') || (el.getAttribute('role') === 'textbox' && el.tagName !== 'INPUT')
  const valueOf = (el: Element) => tidy((el as HTMLInputElement).value ?? (el as HTMLElement).innerText, 4000)
  const aim: InPage['aim'] = (id, enter) => {
    let el = id ? byId(id) : active()
    if (!el || el === document.body || el.tagName === 'IFRAME') return undefined
    if (el.tagName === 'LABEL') el = (el as HTMLLabelElement).control ?? el
    const none: Aim = { kind: 'field', name: '', hint: '', around: '', chat: false, real: false, secret: '', filled: [] }
    const typing = isText(el) || !!(id && enter && el.querySelector('input,textarea,[contenteditable=true],[contenteditable=""]'))
    const field = typing && !isText(el) ? el.querySelector('input,textarea,[contenteditable=true],[contenteditable=""]')! : el
    const form = ((field as HTMLInputElement).form ?? field.closest('form')) as HTMLFormElement | null
    let press: Element | undefined = el
    let chat = false
    if (typing) {
      if (!enter) return { ...none, secret: secretOf(field) }
      const e = field as HTMLInputElement
      chat = isMulti(field) || (typeOf(field) !== 'search' && field.getAttribute('role') !== 'searchbox' && CHAT.test([e.name, e.placeholder, fieldName(field)].join(' ')))
      // 在单行框里按回车，按到的是表单里的第一个提交按钮
      press = form ? [...form.querySelectorAll('button,input')].find((b) => (b.tagName === 'BUTTON' ? (b as HTMLButtonElement).type === 'submit' : /^(submit|image)$/.test(typeOf(b)))) : undefined
    } else if (el.matches('select,option') || /^(checkbox|radio|file|range|color)$/.test(typeOf(el)) || /^(checkbox|radio|switch|option|slider|combobox)$/.test(el.getAttribute('role') ?? '')) return none
    const words = (e: Element) => [e.id, e.getAttribute('class'), e.getAttribute('name'), e.getAttribute('data-testid'), e.getAttribute('data-icon'), e.getAttribute('href')?.startsWith('#') ? e.getAttribute('href') : ''].join(' ')
    const submits = !!form && !!press && (typing || (press as HTMLButtonElement).type === 'submit' || typeOf(press) === 'image')
    const hint = press ? [press, ...[...press.querySelectorAll('*')].slice(0, 6)].map(words).join(' ') + (submits && form.method === 'post' ? ` action:${form.getAttribute('action') ?? ''}` : '') : ''
    // class 里猜出来的不算名字
    const p = press as HTMLElement | undefined
    const icon = p?.querySelector('img[alt]:not([alt=""]),svg title,[aria-label],[title]')
    const name = !p ? '' : p.tagName === 'INPUT' ? nameOf(p) : tidy([p.getAttribute('aria-label'), p.innerText, p.title].filter(Boolean).join(' ').replace(/[\ue000-\uf8ff]/g, ''), 200) || tidy(icon?.getAttribute('alt') ?? icon?.getAttribute('aria-label') ?? icon?.getAttribute('title') ?? icon?.textContent)
    const root: ParentNode = form ?? document
    const fields = ([...root.querySelectorAll('input,textarea,select,[contenteditable=""],[contenteditable=true]')] as Element[]).filter((e) => (isText(e) || e.tagName === 'SELECT') && !secretOf(e) && shown(e))
    const written = (isMulti(field) || chat) && valueOf(field) ? field : (fields.find((e) => isMulti(e) && valueOf(e)) ?? [...document.querySelectorAll('textarea,[contenteditable=true],[contenteditable=""]')].find((e) => shown(e) && valueOf(e)))
    const link = !typing && !!p?.matches('a[href]') && !/^(#|javascript:)/i.test(p.getAttribute('href') ?? '') && !p.hasAttribute('onclick')
    return {
      kind: typing ? 'field' : link ? 'link' : 'button',
      name,
      hint: tidy(hint, 400),
      around: p ? tidy(around(p), 400) : '',
      chat,
      real: !!p?.matches('button,input,[role=button]'),
      secret: typing ? secretOf(field) : '',
      ...(written ? { draft: { id: idOf(written), value: valueOf(written), label: tidy(fieldName(written), 12) || L('内容', 'Text') } } : {}),
      filled: fields.filter((e) => e !== written).flatMap((e) => { const v = e.tagName === 'SELECT' ? tidy((e as HTMLSelectElement).selectedOptions[0]?.text, 80) : tidy(valueOf(e), 80); return v ? [{ label: tidy(fieldName(e), 12) || L('内容', 'Text'), value: v }] : [] }).slice(0, 8),
    }
  }

  let last = performance.now()
  new MutationObserver((list) => {
    last = performance.now()
    for (const m of list) if (m.oldValue === 'password' && m.attributeName === 'type') once.add(m.target as Element)
  }).observe(document, { subtree: true, childList: true, attributes: true, attributeOldValue: true, attributeFilter: ['class', 'style', 'hidden', 'disabled', 'aria-expanded', 'open', 'type'] })
  for (const e of deep('input[type=password]')) once.add(e)
  const HIDE = '-webkit-text-security'
  let masked: [HTMLElement, string][] = []

  const active = () => {
    let a = document.activeElement
    while (a?.shadowRoot?.activeElement) a = a.shadowRoot.activeElement
    return a
  }
  const GO = /^(确认|确定|验证|登录|登 录|提交|继续|下一步|完成|verify|continue|submit|next|sign in|log ?in|confirm|done|ยืนยัน|ถัดไป)/i

  // 系统画的下拉列表不在画面里。Chrome 能把它画进网页，点之前换成那一种，收起来再换回去
  let easy = 0
  // 日期的弹窗点不到里面，就不让它出来，直接打字
  const sheet = new CSSStyleSheet()
  sheet.replaceSync('::picker(select){appearance:base-select;font:16px/1.4 system-ui,sans-serif;color:#111;background:#fff;border:1px solid #0003;border-radius:10px;padding:4px;box-shadow:0 8px 28px #0004;max-height:min(60vh,420px);overflow:auto}select:open option{color:#111;border-radius:6px;padding:6px 10px}@media(max-width:600px){select:open option{min-height:40px}}input::-webkit-calendar-picker-indicator{pointer-events:none}')
  const dress = (root: Document | ShadowRoot) => {
    if (!root.adoptedStyleSheets.includes(sheet)) root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet]
  }
  addEventListener(
    'pointerdown',
    (e) => {
      const s = e.composedPath()[0] as HTMLSelectElement
      if (!e.isTrusted || performance.now() > easy || s?.tagName !== 'SELECT' || s.multiple || s.size > 1 || s.disabled) return
      dress(s.getRootNode() as Document | ShadowRoot)
      const r = box(s)
      const c = getComputedStyle(s)
      // 样子尽量和原来一样
      const put = { appearance: 'base-select', 'box-sizing': 'border-box', width: r.width + 'px', height: r.height + 'px', 'min-height': '0', 'border-radius': c.borderRadius, 'background-color': c.backgroundColor, padding: parseFloat(c.paddingLeft) ? c.padding : '0 3px', gap: '0' }
      const was = Object.keys(put).map((k) => [k, s.style.getPropertyValue(k), s.style.getPropertyPriority(k)])
      for (const [k, v] of Object.entries(put)) s.style.setProperty(k, v, 'important')
      let shut = 0
      const t = setInterval(() => {
        if (s.isConnected && s.matches(':open')) return void (shut = 0)
        if (++shut < 3) return
        clearInterval(t)
        for (const [k, v, p] of was) s.style.setProperty(k, v, p)
      }, 120)
    },
    true,
  )
  g.__a = {
    snap,
    frame: (el, id) => (frames.set(el, id), shown(el)),
    spot,
    into(id) {
      const el = byId(id) as HTMLInputElement | undefined
      if (!el) return { ok: false, error: L('这个编号已经不在网页上了', 'this number is no longer on the page') }
      let t: HTMLElement = el
      if (!isText(el)) {
        const inner = el.querySelector('input,textarea,[contenteditable=true],[contenteditable=""]') as HTMLElement | null
        if (!inner) return { ok: false, error: L('这里不能输入文字', 'This is not a text field') }
        t = inner
      }
      if ((t as HTMLInputElement).disabled || (t as HTMLInputElement).readOnly) return { ok: false, error: L('这个输入框现在不能改，可能要点开来选', 'This field cannot be edited right now. It may have to be opened to pick a value') }
      t.focus()
      if ('select' in t && typeof t.select === 'function') (t as HTMLInputElement).select()
      else getSelection()?.selectAllChildren(t)
      return { ok: holds(t, active()) }
    },
    pick(id, want) {
      const s = byId(id) as HTMLSelectElement | undefined
      if (!s) return L('这个编号已经不在网页上了', 'this number is no longer on the page')
      if (s.tagName !== 'SELECT') return L('这不是下拉框，用 click 点开，再点要选的那一项', 'This is not a drop-down list. Open it with click, then click the item')
      const w = want.trim().toLowerCase()
      const all = [...s.options]
      const o = all.find((o) => o.text.trim().toLowerCase() === w) ?? all.find((o) => o.value.toLowerCase() === w) ?? all.find((o) => o.text.toLowerCase().includes(w))
      if (!o) return L(`没有「${want}」这一项。可选：${all.slice(0, 40).map((o) => tidy(o.text, 30)).join('｜')}`, `There is no “${want}”. Choices: ${all.slice(0, 40).map((o) => tidy(o.text, 30)).join(' | ')}`)
      s.value = o.value
      for (const e of ['input', 'change']) s.dispatchEvent(new Event(e, { bubbles: true }))
      return ''
    },
    info(id) {
      const el = byId(id)
      if (!el) return undefined
      const inner = isText(el) ? el : (el.querySelector('input,textarea') ?? el)
      return { name: nameOf(el), kind: el.tagName.toLowerCase(), secret: secretOf(inner), value: secretOf(inner) ? '' : tidy((inner as HTMLInputElement).value ?? (inner as HTMLElement).innerText, 200), form: tidy((el.closest('form') as HTMLFormElement | null)?.getAttribute('role'), 20), multi: inner.matches('textarea,[contenteditable=""],[contenteditable=true]') || inner.getAttribute('role') === 'textbox' }
    },
    aim,
    mask(on) {
      for (const [e, was] of masked) e.style.setProperty(HIDE, was)
      masked = on ? inputs().filter((e) => e.value && typeOf(e) !== 'password' && secretOf(e)).map((e) => [e, e.style.getPropertyValue(HIDE)]) : []
      for (const [e] of masked) e.style.setProperty(HIDE, 'disc')
    },
    gate,
    mid,
    code() {
      const f = codeFields()
      return f.length ? { n: f.length, typed: f.reduce((s, e) => s + e.value.length, 0) } : undefined
    },
    codeAt(i) {
      const f = codeFields()[i]
      if (!f) return false
      f.focus()
      f.select()
      return active() === f
    },
    submit() {
      const f = codeFields()[0]
      const root = f?.form ?? f?.closest('form,[role=dialog]') ?? document
      const list = [...root.querySelectorAll('button,input[type=submit],[role=button],a')].filter((b) => shown(b) && GO.test(nameOf(b)) && !(b as HTMLButtonElement).disabled) as HTMLElement[]
      const b = list.find((b) => typeOf(b) === 'submit') ?? list[0]
      if (!b) return undefined
      b.scrollIntoView({ block: 'nearest', behavior: 'instant' })
      const r = box(b)
      return { x: r.left + r.width / 2, y: r.top + r.height / 2 }
    },
    quiet: () => (document.readyState === 'loading' ? 0 : performance.now() - last),
    focus() {
      const el = active() as HTMLInputElement | null
      if (!el || !isText(el) || el.readOnly || el.disabled) return undefined
      const secret = secretOf(el) || (isGroup(el) ? 'code' : '')
      const t = typeOf(el)
      const kind = t === 'password' ? 'password' : secret === 'code' ? 'code' : el.matches('textarea') || el.isContentEditable ? 'multi' : /^(email|tel|number|url|search)$/.test(t) ? (t as Focus['kind']) : 'text'
      return { kind, label: fieldName(el) + shape(el), value: kind === 'password' ? '' : tidy(el.value ?? el.innerText, 500) }
    },
    next() {
      const el = active() as HTMLInputElement | null
      const list = [...((el?.form ?? el?.closest('form,[role=dialog]') ?? document) as ParentNode).querySelectorAll('input,textarea')].filter((e) => isText(e) && shown(e) && !(e as HTMLInputElement).disabled) as HTMLInputElement[]
      const to = list.slice(el ? list.indexOf(el) + 1 : 0).find((e) => !e.value)
      to?.focus()
      return !!to
    },
    ease() {
      easy = performance.now() + 1500
      dress(document)
    },
    put(text) {
      const el = active() as HTMLInputElement | null
      const t = el?.tagName === 'INPUT' ? typeOf(el) : ''
      if (!el || !SHAPE[t]) return false
      const n = (text.trim() ? text : '').match(/\d+/g)?.map((x) => x.padStart(2, '0')) ?? []
      const day = n.slice(0, 3).join('-')
      const v = !n.length ? '' : t === 'date' ? day : t === 'time' ? n.slice(0, 2).join(':') : t === 'month' ? n.slice(0, 2).join('-') : t === 'datetime-local' ? `${day}T${n.slice(3, 5).join(':')}` : text.trim()
      const was = el.value
      el.value = v
      // 还没写完整：先不动它
      if (v && !el.value) el.value = was
      else for (const e of ['input', 'change']) el.dispatchEvent(new Event(e, { bubbles: true }))
      return true
    },
    links() {
      const best = new Map<string, string>()
      for (const a of document.querySelectorAll<HTMLAnchorElement>('a[href]')) {
        if (!/^https?:/.test(a.href) || a.closest('nav,footer,header,[aria-hidden=true]') || !shown(a)) continue
        const u = new URL(a.href)
        u.hash = ''
        // 统计用的参数不要，网址短一些也好认
        for (const k of [...u.searchParams.keys()]) if (/^(utm_\w+|pp|si|spm|fbclid|gclid|ref_?|feature)$/.test(k)) u.searchParams.delete(k)
        const name = tidy(a.innerText || a.title || a.getAttribute('aria-label'), 120)
        // 一样东西常有图和标题两个链接，留写得最全的那个
        if (name.length > 3 && name.length > (best.get(u.href)?.length ?? 0)) best.set(u.href, name)
      }
      return [...best].map(([url, name]): [string, string] => [name, url]).filter(([name, url]) => url !== location.href && !/^\d+:\d\d(:\d\d)?$/.test(name))
    },
    chosen() {
      const el = active() as HTMLInputElement | null
      if (el && /^(INPUT|TEXTAREA)$/.test(el.tagName)) return typeOf(el) === 'password' ? '' : el.value.slice(el.selectionStart ?? 0, el.selectionEnd ?? 0)
      return String(getSelection() ?? '')
    },
    title: () => tidy(document.title, 120),
  }
}
