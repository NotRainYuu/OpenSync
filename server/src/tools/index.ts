import type { ToolDef } from '../agent/tool.ts'
import { browserTools } from './browser.ts'
import { calendarTools } from './calendar.ts'
import { goalTools } from './goals.ts'
import { lifeTools } from './life.ts'
import { linkTools } from './link.ts'
import { makeTools } from './make.ts'
import { mailTools } from './mail.ts'
import { noticeTools } from '../notices.ts'
import { memoryTools } from './memory.ts'
import { pcTools } from './pc.ts'
import { reminderTools } from './reminders.ts'
import { serviceTools } from './services.ts'
import { showTools } from './show.ts'
import { webTools } from './web.ts'
import { voiceTools } from '../voice/voices.ts'

/** 全部工具。没连上的也在里面：AI 直接调用，对话里就会出现连接卡片 */
let list: ToolDef[] | undefined
export const allTools = () => (list ??= [...showTools, ...goalTools, ...reminderTools, ...memoryTools, ...makeTools, ...webTools, ...browserTools, ...pcTools, ...calendarTools, ...mailTools, ...noticeTools, ...lifeTools, ...serviceTools, ...linkTools, ...voiceTools])
