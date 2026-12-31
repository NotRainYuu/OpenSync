import type { Item } from '../protocol.ts'

/** 单独放一个文件，不引用别的模块，这样谁先加载都不会出错 */
/** asked：是你自己定的事引起的，安静时段也照样告诉你 */
type Run = { telegram: boolean; event: boolean; asked: boolean }
/** 它说完一句完整的话 */
export const onSaid: ((item: Item, run: Run) => void)[] = []
/** 弹出了一张卡片 */
export const onCard: ((item: Item, run: Run) => void)[] = []
/** 某个服务连上了 */
export const onLinked: ((id: string) => void)[] = []
/** 正在打的电话，是哪张卡片 */
export const onCall = new Set<string>()
/** 在 Telegram 里点了「开始」 */
export const onBound: ((name: string) => void)[] = []
/** iPhone 转来了一条短信 */
export const onSms: (() => void)[] = []
/** 一轮做完了、你按了停止、要换掉整个对话 */
export const onEnd: ((why: 'idle' | 'stop' | 'halt') => void)[] = []
/** 服务器刚启动，收拾没做完的 */
export const onRecover: (() => void)[] = []
/** 记住了、忘掉了一件事 */
export const onMemory: (() => void)[] = []
/** 目标往前走过几次。引擎用它判断一轮很长时是在往前走，还是在转圈 */
export const plan = { moves: 0 }
/** 正在和你语音通话：回答要念出来，快一点，不用长篇思考 */
export const talking = { on: false, rules: '' }
/** 你打的字先给它看一眼。返回对话里要显示的字，表示已经处理了，不用给 AI */
export const onTyped: ((text: string) => string | undefined)[] = []
