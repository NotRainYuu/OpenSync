import type { Request } from './types.ts'
import { type Beat, day, replies, type Say } from './demo.ts'

/** 演示用的剧本，英文的。故事和 demo.ts 里的一样 */
export function english({ raw, text, now, last, got, did }: Beat, _req: Request): Say {
  const tomorrow = day(now, 1)
  if (raw.startsWith('<event')) {
    if (/之前弹给用户的卡片有结果了/.test(raw)) return { text: 'Good, that one is done too.' + replies('What else needs attention?', 'What’s on tomorrow?') }
    if (/现在去做这件事/.test(raw) && !last) return { text: '', calls: [['calendar_list', { from: now.slice(0, 10), to: now.slice(0, 10), show: true }]] }
    return { text: 'Morning. Today’s plans are above, nothing clashes.' + replies('What’s on tomorrow?', 'How’s the weather?') }
  }
  if (last && /^用户说先不连/.test(got)) return { text: 'OK, not now. Tell me what’s on and I can still sort it out.' + replies('I’ll type it in', 'Leave it') }
  if (last && /^用户不同意|^用户不想打/.test(got)) return { text: 'OK, I left it alone. What would you change?' + replies('Another time', 'Leave it') }
  if (last && /没做成|参数不对/.test(got)) return { text: 'That step didn’t work. Want to try it another way?' }

  if (/remind|alarm|earlier/i.test(text)) {
    const list = did('list_reminders')?.content ?? ''
    if (did('update_reminder')) return { text: 'Changed. You’ll hear from me 10 minutes earlier.' + replies('Show my reminders') }
    if (did('create_reminder')) return { text: 'It’s set. I’ll tell you when it’s time.' + replies('Make it 10 minutes earlier', 'Show my reminders') }
    if (/earlier/i.test(text)) {
      if (!last) return { text: '', calls: [['list_reminders', {}]] }
      const [, id, h, m] = /\[(\w+)\][^\n]*?(\d\d):(\d\d)/.exec(list) ?? []
      if (!id) return { text: 'There’s no reminder to change right now.' }
      return { text: '', calls: [['update_reminder', { id, at: new Date(Date.parse(`${tomorrow}T${h}:${m}:00Z`) - 600_000).toISOString().slice(0, 16) }]] }
    }
    if (/show|list|which|what/i.test(text)) return last ? { text: 'They’re all under **Upcoming**.' + replies('What’s on tomorrow?') } : { text: '', calls: [['list_reminders', {}]] }
    if (last) return { text: 'That didn’t work. Try saying it another way.' }
    const t = /(\d{1,2})(?::(\d{2}))?\s*(am|pm)?/i.exec(text.replace(/\b10 minutes\b/i, ''))
    const h = t ? (Number(t[1]) % 12) + (/pm/i.test(t[3] ?? '') || (!t[3] && Number(t[1]) >= 12) ? 12 : 0) : 9
    const what = /remind me (?:to |about )?(.{2,60}?)(?: (?:at|on|tomorrow|every)\b.*)?[.!?]?$/i.exec(text)?.[1] ?? 'Leave for the dentist'
    const at = `${tomorrow}T${String(Math.min(h, 23)).padStart(2, '0')}:${t?.[2] ?? '00'}`
    return { text: '', calls: [['create_reminder', /every (day|morning)/i.test(text) ? { kind: 'task', text: 'Send me the day’s schedule', at, repeat: 'daily', task: '看今天的日程，告诉用户' } : { kind: 'time', text: what[0]!.toUpperCase() + what.slice(1), at }]] }
  }
  if (/\bdentist\b|15:30|3:30/i.test(text)) {
    if (did('phone_call')) return { text: /挂断/.test(got) ? 'You hung up, so the appointment is unchanged. Shall I call again later?' + replies('Call later', 'No need') : 'The clinic agreed too: **tomorrow at 15:30**. Want a reminder to leave in time?' + replies('Remind me at 14:55', 'No need') }
    if (did('calendar_update')) return { text: 'Your calendar is changed. The clinic doesn’t know yet, so I’ll call them.', calls: [['phone_call', { name: 'Bright Smile Dental', number: '+12025550118', purpose: 'Move tomorrow’s 11:00 appointment to 15:30', language: 'en-US', shares: [{ label: 'Name', value: 'The name you gave the clinic' }, { label: 'Your phone', value: 'Last two digits 88, to check it’s you' }] }]] }
    const id = /\[(\w+)\][^\n]*Dentist/.exec(did('calendar_list')?.content ?? '')?.[1]
    if (did('calendar_list')) return id ? { text: '', calls: [['calendar_update', { id, start: tomorrow + 'T15:30' }]] } : { text: 'I can’t find a dentist appointment tomorrow.' }
    return { text: '', calls: [['calendar_list', { from: tomorrow, to: tomorrow }]] }
  }
  if (/\b(tomorrow|calendar|schedule|plans|on today)\b/i.test(text)) {
    if (last) return { text: 'Three things tomorrow, and **two of them clash**: the design review ends at 11:15, the dentist starts at 11:00 and is 25 minutes away.' + replies('Move the dentist to 15:30', 'I’ll leave the review early', 'Leave it') }
    return { text: '', calls: [['calendar_list', { from: tomorrow, to: tomorrow, show: true }]] }
  }
  if (/\b(food|hungry|eat|order|snacks?|drinks?|buy|lunch|dinner)\b/i.test(text)) {
    if (did('hand_off')) return { text: 'The list is ready. You pay in Grab, I can’t see your card.' }
    if (did('show_basket')) return { text: 'Good, place the order in Grab:', calls: [['hand_off', { app: 'grab', title: 'Order in Grab · Corner Store', note: 'You pay in Grab. I can’t see your card.' }]] }
    if (did('show_choices')) return { text: 'These are in stock. You decide how many.', calls: [['show_basket', { title: 'Corner Store', currency: '$', fee: 1.5, confirm: 'Get these', items: [{ name: 'Iced coffee, no sugar', price: 2.4, qty: 2 }, { name: 'Sparkling water', price: 1.2, qty: 3 }, { name: 'Seaweed crisps', price: 2.8, qty: 1, note: 'Large' }, { name: 'Dried mango', price: 3.9, qty: 0 }] }]] }
    if (did('web_search')) return { text: 'These deliver right now, and **Corner Store is the fastest**:', calls: [['show_choices', { title: 'Pick a shop', options: [{ title: 'Corner Store', meta: ['About 20 min', '4.9'], tag: 'Fastest' }, { title: 'Fresh Market', meta: ['About 30 min', '4.9'], tag: 'Widest choice' }, { title: 'Big Barn', meta: ['About 45 min', '4.8'] }] }]] }
    return { text: '', calls: [['web_search', { query: 'shops nearby that deliver food now' }]] }
  }
  if (/\b(landlord|reply|e?mails?|inbox|thursday)\b/i.test(text)) {
    if (did('mail_send')) return { text: 'Sent. Want a reminder on Thursday at 8:30?' + replies('Remind me at 8:30', 'No need') }
    if (did('mail_search') && /tell|reply|answer/i.test(text)) return { text: 'Here’s the reply. You can edit it right in the card.', calls: [['mail_send', { to: 'landlord@example.com', subject: 'Re: Air conditioner on Thursday', body: 'Hi,\n\nI’m home on Thursday between 9 and 11. Just ring the bell.\n\nThank you', reply_to: 'm1' }]] }
    if (last) return { text: 'Two that matter:\n\n- **Your landlord**: the air conditioner gets fixed on Thursday between 9 and 11. Are you home?\n- **Bright Smile Dental**: a reminder about tomorrow at 11:00' + replies('Tell the landlord I’m home', 'Move the dentist to 15:30') }
    return { text: '', calls: [['mail_search', /landlord/i.test(text) ? { from: 'landlord' } : { limit: 5 }]] }
  }
  if (/\b(notion|notes?)\b/i.test(text)) {
    if (did('service_call')) return { text: 'It’s in Notion.' + replies('Add another one', 'What’s on tomorrow?') }
    if (did('service_tools')) return { text: '', calls: [['service_call', { service: 'notion', tool: 'create_page', summary: 'Create the page “Shopping list” in Notion', args: { title: 'Shopping list', content: 'Iced coffee, sparkling water, crisps' } }]] }
    return { text: '', calls: [['service_tools', { service: 'notion' }]] }
  }
  if (/\b(weather|rain|cold|hot)\b/i.test(text)) return last ? { text: '**24 to 30 degrees today, cloudy, no rain**, and a bit windy in the evening. A light jacket is enough.' + replies('And tomorrow?', 'Tell me every morning at 8') } : { text: '', calls: [['weather', { place: 'Lisbon', days: 2 }]] }
  if (/\b(lights?|air con|at home)\b/i.test(text)) {
    if (did('home_control')) return { text: 'The living room light is off.' + replies('Set the bedroom to 26°', 'Is the door locked?') }
    if (did('home_devices')) return { text: '', calls: [['home_control', { id: 'light.living_room', action: 'off', name: 'Living room light' }]] }
    return { text: '', calls: [['home_devices', {}]] }
  }
  if (/\b(songs?|music|play)\b/i.test(text)) return last ? { text: 'It’s playing.' + replies('Next song', 'Pause') } : { text: '', calls: [['music_play', { query: 'calm evening music by the sea', type: 'playlist' }]] }
  if (/\b(ride|taxi|uber|get to)\b/i.test(text)) return last ? { text: 'The destination is filled in. One click and you can book it.' } : { text: '', calls: [['hand_off', { app: 'uber', title: 'Ride to Bright Smile Dental', note: 'Check the pickup point, then book. You pay in Uber.', to: 'Bright Smile Dental' }]] }
  return { text: 'This is the demo. The AI follows a script, but every button works. Try one of these:' + replies('What’s on tomorrow?', 'Order me something to eat', 'Anything in my mail?') }
}
