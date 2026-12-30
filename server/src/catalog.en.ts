/**
 * 连接器的英文。键是 catalog.ts 里的编号；网址、权限编号和逻辑都在那边，这里只有给人看的字。
 * 条数和顺序要和中文一样：少了哪条，test/english.test.ts 会说。
 */
export interface English {
  /** 牌子的名字两种语言一样的不写 */
  name?: string
  category: string
  blurb: string
  can: string[]
  cannot?: string
  /** 权限编号 → 名字 */
  scopes: Record<string, string>
  event?: string
  setup?: { steps: string[]; link?: string; fields: Record<string, { label: string; placeholder?: string }> }
}

const DAY = 'Calendar and email'
const TALK = 'Chat and notifications'
const LIFE = 'Everyday life'
const WORK = 'Work'
const APPS = 'Apps it opens for you'

const GOOGLE: English['setup'] = {
  steps: [
    'Use the button below to open Google’s “Personal” mode. Only your own account can use it, so there is no review',
    'For Application type choose “Desktop app”, tick the terms, then “Continue”',
    'Copy the client ID and client secret that pop up into the fields below. The secret is shown only this once',
    'Under “APIs & Services”, open “Library” and enable Gmail API, Google Calendar API and Google Drive API for this project',
  ],
  link: 'Open Personal mode',
  fields: {
    clientId: { label: 'Client ID', placeholder: '….apps.googleusercontent.com' },
    clientSecret: { label: 'Client secret' },
  },
}
const MAIL = {
  category: DAY,
  can: ['Find emails and sum up long ones', 'Write replies and send them once you approve', 'Tell you when something important arrives'],
  cannot: 'The AI never sees emails with verification codes or password resets. If you allow it, the program itself puts the code into the page that is signing in.',
  scopes: { read: 'Read email', write: 'Send email' },
  event: 'New email',
}
const app = (blurb: string, can: string[], cannot: string, name?: string): English => ({ ...(name ? { name } : {}), category: APPS, blurb, can, cannot, scopes: { open: 'Open the app on your device' } })

export const EN: Record<string, English> = {
  googlecalendar: {
    name: 'Google Calendar',
    category: DAY,
    blurb: 'See, add and move events',
    can: ['See when you are free', 'Add and change events', 'Tell you when an event changes'],
    scopes: { read: 'See events', write: 'Add and change events' },
    event: 'Event changes',
    setup: GOOGLE,
  },
  gmail: { ...MAIL, blurb: 'Read email and write replies', setup: GOOGLE },
  mailbox: {
    ...MAIL,
    name: 'Other email',
    blurb: 'iCloud, Yahoo, QQ, 163 or work email',
    setup: {
      steps: [
        'Turn on IMAP/SMTP in the settings of your mailbox, on its website',
        'Create an app password there (some call it an authorization code) and enter it below. Do not use the password you sign in with',
      ],
      fields: {
        email: { label: 'Email address', placeholder: 'name@icloud.com' },
        password: { label: 'App password' },
        imap: { label: 'IMAP server', placeholder: 'Filled in for common providers' },
        smtp: { label: 'SMTP server', placeholder: 'Filled in for common providers' },
      },
    },
  },
  telegram: {
    category: TALK,
    blurb: 'Reach it from Telegram, and get reminders there',
    can: ['Send it messages from Telegram', 'Get reminders and important messages in Telegram'],
    cannot: 'It cannot see your chats with other people.',
    scopes: { write: 'Chat with you through a bot' },
    setup: {
      steps: ['In Telegram, find @BotFather, send /newbot and pick a name when it asks', 'Enter the token it gives you below', 'Connecting opens your bot. Tap “Start” there and you are done'],
      link: 'Open BotFather',
      fields: { token: { label: 'Bot token', placeholder: '123456:ABC…' } },
    },
  },
  pc: {
    name: 'This PC',
    category: 'PC',
    blurb: 'See windows, use apps, tidy up files',
    can: ['Open apps, click buttons and type on your PC', 'Run PowerShell in the background: check the system, run scripts, build code, change files in bulk', 'Find and organize files, and send them to your phone', 'Stop as soon as you touch the mouse. Esc stops it at once'],
    cannot: 'It asks every time before it sends, pays or deletes. Money transfers and password changes are yours to click. It cannot touch password managers, online banking or Windows Security.',
    scopes: { read: 'See windows and files', write: 'Click, type and organize files', run: 'Run commands (asks before anything that makes changes)' },
  },
  notices: {
    name: 'PC notifications',
    category: TALK,
    blurb: 'Messages that pop up from WhatsApp, WeChat and others',
    can: ['Go through messages you have not seen for a few minutes, and tell you only what matters', 'Answer “who is looking for me?”', 'Use a texted code that Phone Link shows, if you allow it'],
    cannot: 'It sees only the few lines in the notification, not the whole chat, and it does not reply for you. The text goes through your server, and the AI you chose decides what matters.',
    scopes: { read: 'See the notifications Windows shows' },
    event: 'New notifications',
  },
  sms: {
    name: 'iPhone text codes',
    category: TALK,
    blurb: 'Fills in the code from a text when a site asks for it',
    can: ['Get texts with a verification code from your iPhone on their own', 'Put the code into the page it is signing in to, if you allow it'],
    cannot: 'It gets only texts with words like “code”. The AI never sees the code, and it is forgotten after 10 minutes.',
    scopes: { read: 'Get the code texts you forward' },
  },
  mycall: {
    name: 'My number',
    category: TALK,
    blurb: 'It talks for you on phone, WhatsApp or WeChat calls',
    can: ['Call with your own number, WhatsApp or WeChat', 'You start the call and it talks. You can take over at any time', 'Show the words as you go, and the result at the end'],
    cannot: 'You start and end the call yourself. It needs a Windows PC, and for calls with your own number also Phone Link between phone and PC. It never calls emergency numbers.',
    scopes: { write: 'Talk for you on calls' },
  },
  elevenlabs: {
    name: 'More voices',
    category: TALK,
    blurb: 'Use voices from ElevenLabs, or your own',
    can: ['Pick a voice from your ElevenLabs account', 'Clone your own voice on ElevenLabs and it will speak with it', 'Listen first in Settings'],
    cannot: 'What it says is sent to ElevenLabs to be spoken, and ElevenLabs charges for that. Free accounts cannot use voices from the voice library. For Thai it keeps the built-in voice.',
    scopes: { write: 'Speak its answers' },
    setup: {
      steps: ['Sign in to ElevenLabs and add voices you like to “My Voices”, or clone your own voice there', 'Under Developers, open API Keys, create a key and give it access to “Text to Speech” and read access to “Voices”', 'Enter the key below, then pick a voice in Settings'],
      link: 'Open ElevenLabs',
      fields: { key: { label: 'API key', placeholder: 'sk_…' } },
    },
  },
  phone: {
    name: 'Internet calls',
    category: TALK,
    blurb: 'Calls businesses to book or change a time',
    can: ['Call the public number of a business', 'Show the words as it talks', 'Tell you the result afterwards'],
    cannot: 'You approve every call. It never calls emergency numbers. It needs a public https address. With your own number it cannot call mainland China or Thailand.',
    scopes: { write: 'Call from your Twilio number' },
    setup: {
      steps: [
        'Sign up for Twilio. Buy a number there, or use your own for free: verify it under Phone Numbers, “Verified Caller IDs”',
        'In the Voice settings, under Privacy & Security, accept the addendum for AI features',
        'Enter your account details below',
      ],
      link: 'Open the Twilio console',
      fields: {
        accountSid: { label: 'Account SID', placeholder: 'AC…' },
        authToken: { label: 'Auth Token' },
        from: { label: 'Number the other side sees', placeholder: '+1…' },
      },
    },
  },
  homeassistant: {
    category: LIFE,
    blurb: 'Lights, air conditioning and other devices',
    can: ['See how your devices at home are doing', 'Switch lights, set the temperature, run scenes'],
    scopes: { read: 'See device states', write: 'Control devices' },
    setup: {
      steps: ['On your profile page in Home Assistant, create a long-lived access token', 'Enter the address and the token below'],
      fields: {
        url: { label: 'Address', placeholder: 'http://homeassistant.local:8123' },
        token: { label: 'Long-lived access token' },
      },
    },
  },
  spotify: {
    category: LIFE,
    blurb: 'Play music, skip songs, make playlists',
    can: ['Find, play and skip songs', 'Make a playlist from your description'],
    cannot: 'Controlling playback needs Premium and at least one device with Spotify open.',
    scopes: { read: 'See playback and playlists', write: 'Control playback, make playlists' },
    setup: {
      steps: ['Create an app on the Spotify developer site', 'For the Redirect URI enter http://127.0.0.1:8787/oauth/callback (keep the port as it is, it works for PC and phone)', 'Enter the Client ID below'],
      link: 'Open the Spotify developer site',
      fields: { clientId: { label: 'Client ID' } },
    },
  },
  notion: {
    category: WORK,
    blurb: 'Look up pages, take notes',
    can: ['Search your pages', 'Create and update pages'],
    scopes: { read: 'See the pages you pick', write: 'Create and change pages' },
  },
  todoist: {
    category: WORK,
    blurb: 'Manage your to-do list',
    can: ['See and add tasks', 'Write down what comes up in chat'],
    scopes: { read: 'See tasks', write: 'Add and complete tasks' },
  },
  googledrive: {
    name: 'Google Drive',
    category: WORK,
    blurb: 'Find files, read documents',
    can: ['Find files by what is in them', 'Read documents and sheets and sum them up'],
    cannot: 'It can only look. It never changes or deletes your files.',
    scopes: { read: 'See files' },
    setup: GOOGLE,
  },
  github: {
    category: WORK,
    blurb: 'Repositories, issues and pull requests',
    can: ['Look through code, issues and pull requests', 'Open and answer issues'],
    scopes: { read: 'See repositories', write: 'Open and answer issues' },
    setup: {
      steps: ['Create a fine-grained access token on GitHub, with only the repositories you want it to see', 'Enter the token below'],
      link: 'Create an access token',
      fields: { token: { label: 'Access token', placeholder: 'github_pat_…' } },
    },
  },
  linear: {
    category: WORK,
    blurb: 'Find and create issues',
    can: ['See and create issues', 'Update their status'],
    scopes: { read: 'See issues', write: 'Create and change issues' },
  },
  canva: {
    category: WORK,
    blurb: 'Find designs, make new ones',
    can: ['Search your designs', 'Make a new design from a description', 'Export files'],
    scopes: { read: 'See your designs', write: 'Create and change designs' },
  },
  airtable: {
    category: WORK,
    blurb: 'Look up tables, change records',
    can: ['Look up what is in your tables', 'Add and change records'],
    scopes: { read: 'See tables', write: 'Add and change records' },
  },
  grab: app('Food, shopping and rides', ['Compare options and make a list', 'Open Grab for you to order'], 'Grab has no interface for personal use, so you order and pay in Grab yourself.'),
  googlemaps: app('Find places, see routes', ['Find shops nearby', 'Open directions'], 'Navigation runs in Google Maps.', 'Google Maps'),
  uber: app('Rides', ['Fill in the destination, then open Uber'], 'You request the ride and pay in Uber yourself.'),
  line: app('Send messages', ['Write the message. You pick who gets it'], 'It cannot see your chats, and you send the message yourself.'),
  whatsapp: app('Send messages', ['Write the message and open the chat, ready to send'], 'It cannot see your chats, and you send the message yourself.'),
  youtube: app('Find videos', ['Find a video from your description and open it'], 'Videos play in YouTube.'),
  shopee: app('Online shopping', ['Work out what to search for, then open it'], 'You order and pay in Shopee yourself.'),
  agoda: app('Book hotels', ['Compare hotels and list what matters', 'Open Agoda for you to book'], 'You book and pay in Agoda yourself.'),
  airbnb: app('Book homes', ['Open the results for a place'], 'You book and pay in Airbnb yourself.'),
}
