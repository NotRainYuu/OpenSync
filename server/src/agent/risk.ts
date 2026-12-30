import { hub } from '../hub.ts'
import { contacts } from '../util.ts'
import { bare, CASH, SURE } from './guard.ts'

/** 点下去之前，看按钮上写着什么。浏览器和操控电脑共用 */

/** 花钱、发出去、删掉：点了就收不回来 */
const FINAL =
  /(提交|确认|立即|去)?(付款|支付|下单|购买)|(提交|确认)(订单|预订|预约|购买|支付|转账|申请)|转账|提现|充值|还款|缴费|续费|捐款|捐赠|打赏|出价|竞拍|开通(会员|服务|自动)|付(定金|尾款|押金|首付)|(信任|受信).{0,4}设备|应用专用密码|(创建|生成).{0,8}(令牌|密钥|授权码)|授权$|^授权|^(接受|同意)(邀请|请求|申请)?$|加(为)?好友|拉黑|退出群|解散|放弃(更改|修改|草稿)|移[至到](回收站|垃圾)|(设为|变成|改为)公开|发布|发表|发送(?!.{0,3}(验证码|校验码|动态码|短信))|^发$|删除|注销|退订|取消(订单|预订|预约|订阅)|\b(pay|purchase|buy now|place (your |my )?order|checkout and pay|complete (order|purchase|booking)|confirm (order|payment|booking|purchase|and pay)|book now|transfer|withdraw|send(?! (me )?(an? |the )?(sms |verification |security )?(code|otp))|post|publish|tweet|delete|remove account|unsubscribe|subscribe|trust (this )?device|authori[sz]e|grant access|accept (the )?(invite|invitation|request)|add friend|merge( pull request)?|discard|leave (group|channel|server|team)|move to (trash|bin)|make public|app password|(create|generate|new|add).{0,16}(token|api key|access key|ssh key)|donate|add funds|top up|place (a |my )?bid|cancel (order|booking|subscription))\b|^(confirm |place |submit )?(buy|sell|order|bid)( it)?$|^(accept|decline) (invite|invitation|request)$|^block( (user|contact|sender|number|account|this \w+))?$|^renew( now| (my |your )?(subscription|membership|plan))?$|\bmove to recycle bin\b|\bredeem now\b|ชำระเงิน|สั่งซื้อ|ส่งข้อความ|ลบ/i
/** 上面没写到的说法：订房、订票、报名、退票、确认收货，点了一样收不回来 */
const ALSO =
  /^(立即|马上|确认|提交|去)?(预订|预定|预约|报名|兑换|退票|退款|改签)$|^申请(退款|退货|退票|售后)$|确认收货|取消(行程|航班|机票|酒店|叫车)|清空.{0,6}(回收站|垃圾|废纸篓|购物车|记录|历史|邮箱|邮件|对话|聊天|数据|全部|所有)|清空(全部|所有)|(投递|提交)(简历|申请)|\b((complete|confirm|finish|cancel) (my |your |the |this )?(reservation|booking|order|trip|flight|ride)|request (to book|ride|a ride)|empty (the )?(trash|bin)|submit (my |your )?application|close (my |your )?account|confirm (receipt|delivery)|request (a )?(refund|return)|clear (my |your |the |all )?(chats?|conversations?|history|cart|basket|data|messages?|inbox|mailbox|records?|trash|bin))\b|^reserve( now| a table)?$|^book( (it|this|flights?|rooms?|tickets?|seats?|a table|a room|appointment))?$|^(refund|rebook|change (flight|booking)|enroll|rsvp)( now)?$|^apply now$|^yes,? (cancel|delete)/i
const ENDS = new RegExp(`${FINAL.source}|${ALSO.source}`, 'i')
/** 只是名字里带着这几个字：排序的「最新发布」、「付款方式」「购买记录」 */
const NOUN = /^(?!(确认|立即|马上|全部|一键)?(删除|清空|清除|注销|移除|发送)).{0,12}(时间|日期|方式|记录|须知|说明|历史|明细)$|^(最新|最近|已)(发布|删除)$|^(next|previous|prev|view|latest) posts?$/i
export const MONEY = /付款|支付|下单|购买|订单|转账|提现|充值|pay|purchase|buy|order|book|transfer|withdraw|ชำระ|สั่งซื้อ/i
/** 只写着「确定」的，要看旁边在问什么 */
const YES = /^(确定|确认|是的?|好的?|ok|okay|yes|confirm|ตกลง|ยืนยัน)$/i
const RISK = /付款|支付|扣款|扣除|转账|购买|下单|删除|注销|清空|发布|发送|退订|取消(订单|预订|预约|订阅)|\b(pay|charged?|purchase|buy|delete|remove|erase|empty (the |your )?(trash|bin|cart|basket)|clear (all|your|the|this|chat|history)|send|publish|transfer|unsubscribe|cancel (your |the |this |my )?(order|booking|reservation|subscription))\b|ลบ|ชำระ/i
const ON = /^(继续|下一步|完成|提交|continue|next|proceed|submit|done|agree and continue)$/i
/** 点了马上就花钱的说法 */
const CHARGE = /(将|会|立即|马上|直接).{0,6}(扣款|扣除|付款|支付)|will be charged|charged? (you|your)/i
/** 旁边写着多少钱的时候，这些也是在花钱 */
const SPEND = /开通|升级|试用|续订|租|充|加入|解锁|接受|同意|\b(upgrade|renew|activate|trial|tip|rent|reload|join|unlock|approve|accept|agree|start|continue with)\b|^get( (it|now|premium|pro|plus))?$/i
/** 把你的账号交给别的程序用 */
const GRANT = /wants? (additional )?(to )?access|request(s|ing|ed)? (access|permission)|(will|would) (be able to|like to)|想(要)?(访问|获得|使用)|请求(访问|获得|授权)|申请(访问|获得|使用)|授权(给|登录|后)/i
const SHARE = /^(共享|分享|完成|share|done|save|保存)$/i
const ANYONE = /知道链接|任何人|所有人|公开|anyone (with|on)|public/i
const AMOUNT = new RegExp(CASH, 'i')
/** 写了东西以后，点这些就是发出去 */
const REPLY = /^(提交|完成|回复|评论|留言|分享|转发|发出|发帖|发文|submit|done|reply|(add |leave )?(a )?comment|share|forward|repost|save and send)$/i
/** 没写名字的按钮，从图标和代码里的名字猜 */
export const HINT = /(?<![a-z])(send|submit|pay|buy|purchase|delete|trash|publish|checkout)|Send|Submit|Pay|Buy|Purchase|Delete|Trash|Publish|Checkout/
export const ACTION = /action:\S*(pay(?!load)|purchase|place.?order|transfer|withdraw|delete)/i
export const GONE = /删除|注销|清空|退订|取消|delete|remove|erase|\bempty\b|\bclear\b|unsubscribe|cancel|ลบ/i
/** 整块能点的一段字里正好提到「付款」不算，例如聊天列表；真的按钮就算 */
function final(name: string, real: boolean): boolean {
  if (NOUN.test(name)) return false
  if (real) return ENDS.test(name)
  return [...name.matchAll(new RegExp(ENDS, 'gi'))].some((m) => m.index <= 1 || (name.length <= 24 && m.index + m[0].length >= name.length - 1))
}

/** 这个按钮点了会不会收不回来。asks 是旁边在问的话 */
export function risky(name: string, around: string, real: boolean, draft: boolean): { asks: string } | undefined {
  const n = bare(name)
  if (final(n, real)) return { asks: '' }
  if ((YES.test(n) && RISK.test(around)) || (ON.test(n) && CHARGE.test(around)) || ((YES.test(n) || (real && n.length <= 24 && SPEND.test(n))) && AMOUNT.test(around)) || (SURE.test(n) && GRANT.test(around)) || (SHARE.test(n) && ANYONE.test(around))) return { asks: around }
  if (REPLY.test(n) && draft) return { asks: '' }
}

/** 花钱的说法，比 MONEY 宽：自动续费的、打赏的、试用完就扣钱的 */
const PAID = /确认收货|退票|改签|\breserv(e|ation)\b|续费|续订|订阅|缴费|还款|捐款|捐赠|打赏|出价|竞拍|开通|升级|会员|定金|尾款|押金|首付|充值|租用|subscribe(?! to (newsletter|channel))|upgrade|\btrial\b|donate|\bbid\b|add funds|top ?up|renew|\btip\b|checkout|subscription|membership|\bdeposit\b|down payment|\brefund\b|\brebook\b|confirm (receipt|delivery)|^book\b/i
const LASTING = /取消(行程|航班|机票|酒店)|\bcancel (my |your |the |this )?(reservation|booking|trip|flight)|注销|永久|彻底|清空|无法(恢复|撤销|找回)|不(可|能)(恢复|撤销)|找不回|格式化|恢复出厂|permanent|forever|(can(no|['’])?t|cannot|won['’]?t) be (undone|recovered|restored)|(can['’]?t|cannot|won['’]?t be able to|not be able to) (undo|recover|restore)|irreversible|\bempty (the )?(trash|bin|recycle bin)|\bclear (my |your |the |all )?(chats?|conversations?|history|data|messages?|records?)\b|erase|factory reset|\bformat\b|(delete|close) (my |your |this )?account/i
const DELETES = /删除|注销|清空|\bdelete\b|\berase\b|\bempty\b|\bclear\b|ลบ/i
const BACK = /回收站|垃圾(箱|桶)|废纸篓|已删除邮件|\btrash\b|recycle bin|\bundo\b/i
/** 花钱的，和找不回来的：选了 Full 也还是问。around 是旁边写的全部的话，asks 是在问的那句 */
export function weighty(name: string, around: string, asks: string): boolean {
  const n = bare(name)
  if (MONEY.test(n + asks) || PAID.test(n) || AMOUNT.test(n + asks)) return true
  if (CHARGE.test(asks || (SURE.test(n) ? around : ''))) return true
  if (LASTING.test(n + asks)) return true
  // 说不清能不能找回来的删除，当作找不回来
  return DELETES.test(n + asks) && (LASTING.test(around) || !BACK.test(n + around))
}
/** 英文地址里的门牌：Apt 12B、Unit 5 */
const DOOR = /\b(apt|apartment|suite|unit|flat|bldg)\b\.?\s*#?\d+[a-z]?\b(?!\s*%)|\d+[a-z]?\s+([\w.']+\s+){0,3}(lane|ln|blvd|boulevard)\b/i
/** 写着住在哪里 */
export const addressy = (s: string) => DOOR.test(s) || /(路|街|巷|弄|村|大厦|小区|公寓|\b(soi|road|rd|street|st|avenue|ave)\b).{0,12}\d|\d+\s*(室|栋|幢|单元)|\d.{0,12}\b(soi|road|street|avenue)\b/i.test(s)

/** 像是你的私事：联系方式、住址、长长的一段，或者和记得的事对得上 */
export function personal(s: string): boolean {
  const { urls, mails, phones } = contacts(s)
  if (urls.length || mails.length || phones.length || s.length > 60) return true
  if (DOOR.test(s) || /(路|街|巷|弄|区|村|大厦|小区|公寓|\b(soi|road|rd|street|st|avenue|ave)\b).{0,12}\d|\d+\s*(室|栋|幢|单元)|\d.{0,12}\b(soi|road|street|avenue)\b/i.test(s)) return true
  return remembered(s)
}
/** 你刚在对话里自己写的，就是要它填进去的，不用再问一次。只看最近三句，外面带进来的不算 */
export function given(s: string): boolean {
  const plain = (x: string) => x.toLowerCase().replace(/[\s\-()（）]/g, '')
  const me = plain(s)
  const said = hub.db.messages.all().filter((m) => m.msg.role === 'user' && !m.msg.hidden && !m.tainted).slice(-3)
  return me.length > 3 && said.some((m) => plain(m.msg.content.split('\n\n[附件：')[0]!).includes(me))
}
/** 和记得的事对得上 */
export function remembered(s: string): boolean {
  const plain = (x: string) => x.toLowerCase().replace(/[\s，。、,.]/g, '')
  const me = plain(s)
  return hub.db.memories.all().some((m) => {
    const t = plain(m.text)
    for (let i = 0; i + 5 <= t.length; i++) {
      // 末尾只剩几个字母的不够长：住在 Bangkok，不能一写 bangkok 就算
      const k = /\p{sc=Han}/u.test(t[i]!) ? 5 : 9
      if (i + k <= t.length && me.includes(t.slice(i, i + k))) return true
    }
    return false
  })
}
