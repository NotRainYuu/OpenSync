/**
 * 程序自己写给用户看的字，用中文还是英文。两种写法并排放在用的地方：L('设置', 'Settings')。
 * 写给 AI 看的（系统提示、工具说明、工具结果）一直是中文，它会照用户的语言回答。
 */
export type Lang = 'zh' | 'en'

/** 开它的程序或者 .env 里定的 */
export const told = (): Lang | undefined => (['zh', 'en'] as const).find((l) => l === process.env.AGENT_LANG)
/** 没人定过：平时是英文，这台电脑是中文环境才用中文。设备连上来以后会说它用哪种 */
export const guess = (locale = Intl.DateTimeFormat().resolvedOptions().locale): Lang => (/^zh\b/i.test(locale) ? 'zh' : 'en')

let now: Lang = told() ?? guess()

export const lang = () => now
export const setLang = (l: Lang | undefined) => {
  if (l) now = l
}
/** 两种写法里取现在该用的那一种 */
export const L = <T>(zh: T, en: T): T => (now === 'en' ? en : zh)
/** 英文的单复数：n(1, 'file') → 1 file，n(2, 'file') → 2 files */
export const n = (count: number, one: string, many = one + 's') => `${count} ${count === 1 ? one : many}`
