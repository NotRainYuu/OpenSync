/**
 * 程序自己写给用户看的字，用中文还是英文。两种写法并排放在用的地方：L('设置', 'Settings')。
 * 写给 AI 看的（系统提示、工具说明、工具结果）一直是中文，它会照用户的语言回答。
 */
export type Lang = 'zh' | 'en'

let now: Lang = process.env.AGENT_LANG === 'en' ? 'en' : 'zh'

export const lang = () => now
export const setLang = (l: Lang | undefined) => {
  if (l) now = l
}
/** 两种写法里取现在该用的那一种 */
export const L = <T>(zh: T, en: T): T => (now === 'en' ? en : zh)
/** 英文的单复数：n(1, 'file') → 1 file，n(2, 'file') → 2 files */
export const n = (count: number, one: string, many = one + 's') => `${count} ${count === 1 ? one : many}`
