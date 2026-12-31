# OpenSync guide

[中文](guide.zh-CN.md)

OpenSync has two parts that work together. The **app** is what you see. The **server** is the agent itself, and it has to be running for anything to happen. On Windows the app starts the server for you.

## 1. Connect an AI

There are two ways, both in **Settings → AI**.

**Sign in with an account, no API key.** Chat with the ChatGPT or Antigravity account you already have:

1. Install the official program on the PC: [Codex](https://learn.chatgpt.com/docs/codex/cli) for ChatGPT, or [Antigravity](https://antigravity.google/docs/getting-started/).
2. Click **Sign in**. The program's own sign-in opens in your browser.
3. Click **Use**, and pick a model if you like.

The official program runs on your PC and OpenSync talks to it. Your password and sign-in stay inside that program. Its own commands and file access are turned off, so it can only use OpenSync's tools, and those still ask you first. The PC has to be on. Your plan's limits and terms apply. If you also add an API key, it takes over when the account has reached its limit, and it is used for small background work. Calls need a DeepSeek key.

**Or add an API key.** Pick a provider, add your key, click **Test**. The test makes the model use one tool, so if it passes, everything else works too.

DeepSeek, Claude, OpenAI, Gemini, Qwen, Kimi, GLM, SiliconFlow and OpenRouter are built in. For a model on your own PC, use Ollama. For anything else, enter an address that speaks the OpenAI format. **Pick a model that supports tools (function calling).** Without that, connectors can't work.

Web search uses DeepSeek's key if you have one, or a free [Tavily](https://tavily.com) key.

**Name, tone and picture.** Change them in Settings, or just say "call me Sam" or "keep it short". It counts from the next sentence. Mail and messages it writes for you stay in a normal tone.

**Language.** Settings → Appearance → Language: Auto, 中文 or English. Auto is English, unless your PC is set up in Chinese: Windows itself is in Chinese, or the time zone is China or Taiwan and you have a Chinese keyboard or region format.

**Background.** Settings → Appearance. Pick a scene, or drop your own picture or video into the window.

## 2. Connect your services

You don't have to prepare anything. Ask "What's on tomorrow?" and a card appears where you connect the service. After that it carries on by itself.

Some services need a key: Gmail, Google Calendar and Drive, GitHub, ElevenLabs, Spotify and Telegram. For these you can click **Agree and connect**. It then opens the right pages in your normal browser, creates the key and fills it in. You only do three things: sign in, confirm on your phone, and accept the other side's terms. The program takes the key directly and the AI never sees it. If something gets stuck, the card says where, and you can fill it in yourself:

| Service | What you need |
| --- | --- |
| Gmail | An app password (2-step verification has to be on) |
| Google Calendar, Drive | Your own Google Cloud project. The card has the steps, about 3 minutes, once for both |
| Other mail | IMAP turned on, and an app password |
| Notion, Todoist, Linear, Canva, Airtable | Just sign in |
| GitHub | An access token |
| Telegram | A bot from @BotFather |
| Home Assistant | Its address and a long-lived access token |
| Spotify | Your own app with the callback `http://127.0.0.1:8787/oauth/callback`, and Premium |
| Internet calls | A Twilio account, and a server with a public https address |
| Anything with an MCP address | The address |
| Grab, Uber, Maps and others | Nothing. It prepares things and you finish in the app |

## 3. Its own browser

For things without a connector, it uses its own Chrome or Edge in the background. It is a separate copy, so it can't see your normal browser.

- **Watch or take over at any time.** Click the browser card in the chat. After **Take over**, clicks and typing are yours until you hand it back.
- **Sign-ins, codes and human checks:** it stops and shows a card. Type a code into the card. Passwords you type into the page yourself. As soon as it's through, it goes on. Waiting costs nothing.
- Passwords and codes go straight to the page. The AI doesn't see them and the chat doesn't keep them.
- **It can fetch codes itself** if you connected mail, iPhone texts or PC notifications, and you allow it. The program finds the code, not the AI. Codes for payments, transfers and password changes are never touched.
- Before it pays, orders, sends or deletes, it asks.

## 4. Your PC

Ask for something like "sort the invoices in Downloads by month". The first time, it asks for permission. You can turn this off in Settings.

- **Touch the mouse or keyboard and it stops.** **Esc** stops everything at once.
- It says what it's going to do before it starts. When it needs you, the window comes to the front.
- Deleted files go to the Recycle Bin. When it tidies files, you see every change first.
- It won't open programs, scripts or installers for you.
- Commands need a separate permission. Commands that only read run at once. Commands that change something are shown in full first.
- With [OpenCode](https://opencode.ai) 2.0 or newer installed, it can hand over programming work. OpenCode only gets the folder you approve.

## 5. How much it asks

Use the small shield next to the message box, or **Settings → Permissions**. The agent can't change this itself.

| | Open web pages | Send, change files, run commands | Spend money, delete for good | Transfers, password changes, wiping a disk |
| --- | --- | --- | --- | --- |
| **Ask** | New sites | Every time | Asks | Blocked |
| **Auto** (the default) | Doesn't ask | Asks, and you can tick "always allow" | Asks | Blocked |
| **Full** | Doesn't ask | Doesn't ask | Asks | Blocked |
| **No rejection** (dangerous) | Doesn't ask | Doesn't ask | Asks | Asks once, then does it |

- With **Full** and **No rejection**, text on a web page or in an email could trick it into acting. Go back to Auto when you're away from the PC.
- The program recognizes common dangerous commands, not all of them.
- It never calls emergency numbers, fills in your passwords, solves human checks, or touches its own windows and data.
- Everything it did is under **Upcoming → Activity**. Emails can be undone for 5 seconds.

## 6. Talk to it

Click the phone button next to the message box. Interrupt it whenever you like. **Ctrl+Shift+Space** starts or ends a call. **Ctrl+Shift+S** shows it your screen while you talk. Password managers, crypto wallets and online banking are blacked out, but it can read ordinary pages and chats, so share a single window if you prefer.

Listening and speaking use DeepSeek's voice service with the same key, and DeepSeek charges for it. More voices are available through ElevenLabs.

**Calls for you:** it can talk on your own phone number (through Windows Phone Link), WhatsApp or WeChat. You press call and hang up, it does the talking. This needs the free [VB-CABLE](https://vb-audio.com/Cable/) sound driver, and the app guides you through it. It starts by saying that it is an AI and that the call is written down. Keep that sentence: some places require it.

## 7. It comes to you

- **Reminders** at a time, or when something happens ("tell me when the flight drops below $300").
- **A morning message** with today's plans and what needs a decision. Set the time in Settings, or turn it off.
- **Mail and PC notifications**, if connected: it only speaks up about what matters. Quiet hours are respected.
- **When the app is closed**, it can reach you through Telegram, or Bark on iPhone.

## 8. Bigger jobs

Say "Plan 5 days in Tokyo from January 10, budget $1,200". It writes a plan, you click **Start**, and it works through the steps. It waits when it has to and asks when you need to decide. A plan is never a yes to paying, sending or deleting. After 20 rounds without you, it stops and asks.

It also makes files (PDF, Word, Excel, audio) and small web tools such as an expense log. They are in **Library → Made for you**. **Anyone with the link to a small tool can open and change it**, so only share it with people you trust.

**Memory and library.** What you mention is kept, and longer topics become pages. You can read, edit and delete all of it. Passwords, ID numbers and card numbers aren't stored.

**SOUL.md and MEMORY.md.** Both are in **Library → Memory**. `SOUL.md` says what it is like and how it treats you. `MEMORY.md` is the short list it reads before every message: about you, what you like, and what is still open. Change them there or in any text editor, and it counts from the next message. It may adjust its own `SOUL.md`, for example after you tell it how you want to be treated, and says so when it does.

## 9. Your data

- On Windows, everything is in `%LOCALAPPDATA%\PersonalAgent`. The portable version keeps it in `OpenSync-Data\user`, next to the program. If you run the server from the source folder, it's in `server/data`.
- Keys are stored encrypted, and the key for that is in the same folder. **Never share or upload that folder.**
- What you write, and what it reads for you, goes to the AI provider you chose.
- Windows may ask whether Node.js may use the network. You only need to allow it if you want to connect a phone. The app works without it.

## 10. Updates

- **Installed version:** it looks for a new version every few hours, downloads it in the background and installs it when you quit. A small card says when one is ready, and you can restart right away. Only versions signed by this project are installed. If a new version doesn't start, the old one comes back.
- Turn it off, or check now, in **Settings → About**.
- **Portable version:** it never updates itself. Quit it and replace `OpenSync-Portable.exe` with a newer one. Your data stays.
- **Remove it:** Windows Settings → Apps → OpenSync. Your data stays unless you tick the box.

## 11. Run it on your own server

Then it keeps working while your PC is off. You need an Ubuntu server, a domain that points to it, and ports 80 and 443 open.

```bash
tar -czf agent.tgz --exclude=server/node_modules --exclude=server/data --exclude=server/.env server shared
# copy agent.tgz and server/deploy/ubuntu.sh to the server, then there:
sudo bash ubuntu.sh agent.tgz your.domain
```

The script installs Node, Chrome and Caddy (which takes care of HTTPS), and starts the server. Run it again to update. Your data stays. Then show a pairing code with `npm run pair` and enter it in the app under **Settings → Server**.

Doing it by hand: set `HOST=127.0.0.1` and `PUBLIC_URL=https://your.domain` in `server/.env`. **You need both lines**, because `PUBLIC_URL` is what closes the pairing page to strangers.

## 11. iPhone

The app is in `ios/`, in Swift. It isn't in the App Store and is only in Chinese for now. **Actions → iOS → Run workflow → ipa** builds an unsigned `Agent.ipa` that you can install with a tool such as Sideloadly and your own Apple ID.
