import { begin, create, goalOf, planText, touch, update } from '../agent/goals.ts'
import { t, type ToolDef } from '../agent/tool.ts'
import { hub } from '../hub.ts'
import { L } from '../lang.ts'
import { check } from './reminders.ts'

const STATES = ['todo', 'doing', 'waiting', 'done', 'skipped', 'failed']

export const goalTools: ToolDef[] = [
  {
    name: 'plan_create',
    description:
      '给一件大事列计划：要分好几步、要等人或等时间、会拖上几天的事（安排旅行、搬家、办签证、找房子、做一个项目）。计划会显示在对话里，用户能改，点了「开始」你再一步步做。一两步能办完的不要列，直接做。列之前缺了关键信息（日期、预算、人数），先问清楚或写成第一步。',
    parameters: t.obj(
      {
        title: t.str('目标，短，例如「1 月去东京 5 天」'),
        aim: t.str('做成什么样算完成，一句话，写上用户说过的条件，例如「机票酒店订好，每天有安排，总共不超过 4 万泰铢」'),
        steps: t.list(t.str('一步，写做完能看到什么结果，例如「查 1 月 10 日前后的机票，选出 3 个方案」'), '3 到 8 步，按先后。只写真的要做的，不写「确认需求」「汇总」这种空的'),
        start: t.bool('平时不填，等用户看过计划点开始。只有用户明说了「直接做」「不用问我」才填 true；「帮我安排好」「都交给你」不算'),
      },
      ['title', 'steps'],
    ),
    kind: 'ui',
    approve: (a, c) => check({ text: [a.title, a.aim, ...a.steps].join('\n') }, c, L('列这个计划', 'Make this plan')),
    run(a, c) {
      const g = create({ title: a.title, aim: a.aim, steps: a.steps }, { ...(c.call.tainted ? { tainted: true } : {}), ...(c.outside ? { outside: true } : {}) })
      const card = { type: 'plan' as const, goalId: g.id }
      hub.log({ kind: 'remind', title: L(`列了计划：${g.title}`, `Made a plan: ${g.title}`) })
      // 看过外面来的内容时，计划可能是别人想让它做的，一定要你点
      if (a.start && !c.outside) {
        g.itemId = c.show(card)
        begin(g, false)
        return `计划已经显示，也开始了。${planText(g)}\n\n现在从第一步做起，能接着做的就一直做下去。开始和做完一步都用 plan_update 记下来。`
      }
      const h = c.hold(card)
      hub.putGoal({ ...g, itemId: h.hold })
      return h
    },
  },
  {
    name: 'plan_update',
    description:
      '记计划的进度，或改计划。开始一步标 doing，做完标 done，note 写一句结果（查到了什么、定了什么），以后的你要靠它接着做。要用户决定或去做的标 waiting，you 填 true，note 写在等用户什么。做不成的标 failed 写原因，不用做的标 skipped。几步可以一起记。',
    parameters: t.obj(
      {
        goal: t.str('目标的编号，例如 g12ab34'),
        steps: t.list(t.obj({ id: t.str('哪一步，例如 s2'), state: t.str('现在怎样', { enum: STATES }), note: t.str('一句话：结果，或在等什么'), you: t.bool('在等用户') }, ['id']), '有变化的几步'),
        add: t.list(t.obj({ title: t.str('要做什么'), after: t.str('放在哪一步后面，不填就放最后') }, ['title']), '做着发现要多出来的步骤'),
        state: t.str('整个目标：active 用户在对话里说了开始或继续；paused 用户说先停一下；done 办完了；dropped 用户说不办了', { enum: ['active', 'paused', 'done', 'dropped'] }),
        title: t.str('改名字'),
        aim: t.str('改「做成什么样」'),
      },
      ['goal'],
    ),
    kind: 'ui',
    approve: (a, c) => check({ text: [a.title, a.aim, ...(a.add ?? []).map((x: { title: string }) => x.title)].filter(Boolean).join('\n') }, c, L('改这个计划', 'Change this plan')),
    run: (a, c) => update(a.goal, a, { ...(c.call.tainted ? { tainted: true } : {}), ...(c.outside ? { outside: true } : {}) }),
  },
  {
    name: 'plan_list',
    description: '看手上的目标和每一步做到哪了。用户问起进度、说「接着弄那个」时用。',
    parameters: t.obj({ goal: t.str('只看这一个，不填就是全部') }),
    kind: 'read',
    run(a) {
      if (a.goal) return touch(a.goal), planText(goalOf(a.goal))
      const all = hub.db.goals.all()
      const open = all.filter((g) => g.state !== 'done')
      const list = [...open, ...all.filter((g) => g.state === 'done').slice(-5)]
      return list.length ? list.map(planText).join('\n\n') : '现在没有目标。'
    },
  },
]
