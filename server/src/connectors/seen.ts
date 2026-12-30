import { getMeta, setMeta } from '../db.ts'
import { hub } from '../hub.ts'
import type { CalendarEvent } from './types.ts'

/** 上次看到的日程，用来发现别人改了什么 */
export const CALENDAR_SEEN = 'seen:googlecalendar'
export interface Seen {
  at: number
  map: Record<string, [title: string, start: number, end: number]>
  /** 上次没读到的日历 */
  failed?: string[]
  /** 上次读过哪些日历 */
  read?: string[]
}

/** 断开了，或换了一个账号：以前看到哪里都不算数了 */
export const forgetSeen = (id: string) => setMeta('seen:' + id, undefined)

/** 自己刚建、刚改、刚删的，直接记成看过，不用再报告；别人同时改的照样会说 */
export function ownChange(id: string, e?: CalendarEvent) {
  const s = getMeta<Seen | null>(CALENDAR_SEEN, null)
  if (hub.demo || !s) return
  if (e && !e.allDay) s.map[id] = [e.title, e.start, e.end]
  else delete s.map[id]
  setMeta(CALENDAR_SEEN, s)
}
