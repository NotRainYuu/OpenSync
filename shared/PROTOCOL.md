# 接口

类型定义在 `server/src/protocol.ts`，样例在 `shared/fixtures/state.json`。默认地址 `http://127.0.0.1:8787`。
除 `/v1/health`、`/v1/pair` 外都要带 `Authorization: Bearer <token>`。出错时返回 `{"error":{"code","message"}}`，`message` 是能直接给用户看的中文。

| 方法 | 地址 | 内容 |
|---|---|---|
| GET | /v1/health | `{ok, version, name}` |
| POST | /v1/pair | `{code, device}` → `{token}` |
| POST | /v1/pair/code | 已经配对的设备要一个新的配对码 → `{code, url, qr}`，`qr` 是二维码，一行一个字符串，1 是黑的 |
| GET | /v1/state | 整个 `State`（最近 200 条） |
| GET | /v1/items?before=id | 更早的消息 `{items, hasMore}` |
| GET | /v1/items/search?q= | 搜以前的对话：`{found: Found[]}`，几个词都要有，新的在前，最多 60 条。`id` 太早、手上没有的，用 `before` 一直往前取到它 |
| GET | /v1/events?since=seq | SSE，每条 `data:` 是一个 `ServerEvent`；15 秒一次 `: ping` |
| POST | /v1/messages | `{id, text, files?: [id], fromReply?: bool}`，id 由客户端生成，先显示再发送 → `{item}` |
| POST | /v1/files?name=&mime= | 正文是文件本身，最大 20 MB → `FileRef` |
| GET | /v1/files/:id | 文件内容 |
| POST | /v1/items/:id/action | `CardAction` → `{ok}` |
| POST | /v1/items/:id/retry | 出错的回答重来 |
| POST | /v1/run/stop | 停下正在做的事。`{by: 'esc'}` 是在电脑上按 Esc 停的，服务器会在对话里说一声（那一下常常是在别的窗口里按的） |
| POST | /v1/connectors/:id/connect | `ConnectRequest` → `ConnectResult`。有 `authUrl` 就在系统浏览器里打开 |
| | | 有 `setup.auto` 的服务，可以只发 `{auto: true, granted}`：服务器让它自己去对方网站弄好再连上，回 `{ok, status: 'connecting'}`，没有 `authUrl`。进度在对话里，结果看 `connector` 事件（`on`，或者 `off` 加 `error`）。`setup.auto` 是它要做的几件事，写在同意按钮上面 |
| POST | /v1/connectors/:id/cancel | 放弃这次授权，或者让它停下别连了 |
| POST | /v1/connectors/:id/disconnect | |
| PATCH | /v1/connectors/:id | `{granted?, ask?, events?}` |
| POST | /v1/connectors | 加自己的 MCP 服务 `{name, url, token?}` → `Connector` |
| DELETE | /v1/connectors/:id | 删掉自己加的服务 |
| POST | /v1/oauth/complete | `{query}`：客户端自己收到回调时转交 |
| POST | /v1/reminders | `{text, at, repeat?, kind?}` → `Reminder` |
| PATCH / DELETE | /v1/reminders/:id | `{text?, at?, repeat?: string 或 null, paused?, task?, condition?}` |
| PATCH / DELETE | /v1/goals/:id | `GoalChange` → `Goal`。`steps` 要给全：带 `id` 的是原来那步，没有的是新加的，没列出来的就删掉。`state: 'active'` 是开始或继续 |
| POST / PATCH / DELETE | /v1/memories(/:id) | `{text}`。`Memory.group` 是它在 MEMORY.md 里的哪一节：`about` 关于你、`likes` 喜好、`open` 还没完的事 |
| GET | /v1/self | 它自己的两个文件 → `SelfFiles`：SOUL.md 和 MEMORY.md 的正文，还有它们在服务器上的位置 |
| PUT | /v1/self/soul | `{text}` 换掉 SOUL.md，最多 6000 字；空的就是换回原来的 |
| PUT | /v1/self/memory | `{text, was}` 改 MEMORY.md。`was` 是打开时看到的那一份：只动你改过的行，中间它自己记下的不会丢 |
| GET | /v1/library | `{pages: Page[]}` 资料库，新的在前。不在 `State` 里，打开那一页才取；之后的变化从事件流来：`{type:'page', page}`、`{type:'pageRemoved', id}` |
| POST / PATCH / DELETE | /v1/library(/:id) | `{title, text, kind?, keys?}`，`kind` 是 人、项目、事情、地点、喜好、资料 之一 |
| POST | /v1/library/learn | 把还没整理的对话现在就整理进资料库 → `{changed: 几页}` |
| DELETE | /v1/grants/:key | 收回一个「以后都允许」 |
| GET | /v1/ideas | 「点子」页 → `Ideas`。打开那一页才取；一天以上没换过的，服务器会自己想新的（`making: true`），想好了从 `ideas` 事件来 |
| POST | /v1/ideas | 换一批 → `Ideas`（`making: true`） |
| POST | /v1/ideas/:id/use | 就做这个：替你把 `say` 发出去，这条点子拿掉 → `{item}` |
| DELETE | /v1/ideas/:id | 不要这条 |
| GET | /v1/made | 它做过的文件和小工具 → `{made: Made[]}`，新的在前。之后的变化从 `made`、`madeRemoved` 来 |
| DELETE | /v1/made/:id | 删掉，小工具的链接马上失效 |
| POST | /v1/pc/notices | 电脑上的通知，见「电脑上的通知」 |
| PATCH | /v1/persona | `{name?, tone?, callMe?}` |
| POST / DELETE | /v1/persona/avatar | 正文是图片 |
| GET / PATCH | /v1/prefs | |
| GET | /v1/devices | 配对过的设备 `{devices: Device[]}`，`current` 是发请求的这台 |
| DELETE | /v1/devices/:id | 取消配对，令牌马上失效 |
| PUT | /v1/ai | `{preset, model, baseUrl?, apiKey?, effort?}` → `AiState`。`apiKey` 不传就保留原来的 |
| POST | /v1/ai/test | 同上但不保存，也可以不带正文 → `AiTestResult`。要真的问 AI 两次，慢的模型可能要 3 分钟，客户端的超时要设到 200 秒 |
| POST | /v1/ai/models | `{preset, baseUrl?, apiKey?}` → `{models}` |
| POST | /v1/ai/accounts | 看看电脑上装了哪几个官方程序、登录了没有 → `AiState`（`accounts`）。电脑没连着就报 `offline` |
| POST | /v1/ai/login | `{id}` → `AiState`。在电脑上打开官方自己的登录，登好了会推 `ai` 事件 |
| PUT | /v1/ai/account | `{id, model?, effort?}` → `AiState`。聊天改用这个账号；`id` 是 `null` 就换回密钥 |
| POST | /v1/demo | `{on}` |
| POST | /v1/reset | 清空对话 |
| GET | /v1/browser/live?w=&h=&dpr= | 浏览器的实时画面，一直连着，见下面 |
| POST | /v1/browser/control | `{to: 'user' 或 'agent', w?, h?, dpr?, phone?}` 接管 / 交还 → `BrowserState`。给了 w、h（CSS 像素）就把网页排成这么大，`phone: true` 按手机的宽度排，字才看得清 |
| POST | /v1/browser/input | `{events: LiveEvent[]}` 你的点击和打字，要先接管。里面有 Ctrl+C、Ctrl+X 时回 `{copied}`（选中的字），放进你这边的剪贴板 |
| POST | /v1/browser/open | `{url?, w?, h?, dpr?, phone?}` 你自己打开浏览器用（自动接管）→ `BrowserState` |
| POST | /v1/browser/close | 关掉浏览器。登录还在。关掉后几秒内连 `live` 会回 409 `closed`，等你再打开 |
| POST | /v1/browser/forget | 退出所有网站的登录，删掉浏览记录 |

规则：

- 客户端先取 `State`，再从 `state.seq` 开始接事件流。断线后带最后的 `seq` 重连；收到 `reset` 就重新取 `State`。
- `item` 事件是整条替换；`delta` 只在 `streaming` 的消息末尾追加文字。
- 人设：`State.soul` 是 SOUL.md 现在的样子，变了会来 `{type:'soul', soul}`。服务器的数据文件夹里真的有 `SOUL.md` 和 `MEMORY.md`，在外面用编辑器改了，下一次说话前会读进来。
- 图片：服务器看文件开头认格式，只有 JPEG、PNG、WebP、GIF 会当图片给 AI 看。一条消息最多 10 个附件。
- 推荐的东西：卡片 `type: 'links'`，每样有名字、网址，封面 `image` 在这个服务器上（要带授权头），没有就不留空位。封面可能晚一点才来，整张卡片会再发一次。点一下在系统浏览器里打开 `url`。
- 做好的东西：卡片 `type: 'made'`，内容在 `made` 里。`kind: 'app'` 是小工具，「打开」就是在系统浏览器里打开 `服务器地址 + link`（不用授权头，链接里带着钥匙）；其他的用 `made.file` 下载（要带授权头），存到「下载」再打开。`madeRemoved` 之后这张卡片还在对话里，打开会 404，显示「已经删掉了」。小工具的网页关在隔离的框里，它写的 `localStorage` 存到服务器（`/a/<id>/<钥匙>/data`），不经过 App。
- `Prefs.morning` 是每天早上第一条消息的时间（`08:10` 这样，空就是不要），`Prefs.mute` 是不看哪些程序的通知，都用 `PATCH /v1/prefs` 改，`mute` 要给全。
- 连接卡片上的 `need` 是缺的那种权限。服务已经连着、只是没给这个权限时也会弹，这时登录全程 `status` 都是 `on`，进度只写在卡片上。所以「连好了」要看 `status` 是 `on` 而且 `since` 变了。
- `connecting` 可能是别的设备留下的，或者登录到一半关掉了。只有自己正在登录时才锁住按钮，否则照样给「再试一次」和「先不连」。服务器 15 分钟后会自己复原。
- 权限：`Prefs.mode` 是它动手前问你多少，用 `PATCH /v1/prefs` 改，AI 自己改不了。`ask` 每个会动手的步骤、每个新网站都问；`auto`（平常）打开网页不问，发送、改文件、跑命令问；`full` 几乎不问，花钱和找不回来的删除还问；`open` 界面上叫 No rejection，原来被围栏拦下的改成一张 `danger` 的审批卡片。选 `open` 之前客户端要弹窗说清楚后果。
- 同意过的网站在 `grants` 里，`key` 是 `site:<网站>`（打开网页）和 `fill:<网站>`（填写内容），包括所有子域名，和别的 `grants` 一样收回。
- `run.yours`：轮到你了（要点卡片、在电脑上弄一步，或者它操控电脑到一半问了一句、出了错）。电脑版看到它从没有变成有、或者换了一条 `waitingItemId`，就把窗口放到最上面，不抢键盘；没有就不动。手机可以不理。
- 语言：`Prefs.lang`（`zh` 或 `en`）是服务器自己写的字用哪种语言：连接器、报错、通知、网页、卡片。没有就是还没说过（先按 `AGENT_LANG`；也没有就写英文，服务器自己是中文环境才写中文），第一台连上来的设备用 `PATCH /v1/prefs` 发自己界面的语言，之后在哪台设备上换都算数；换了会来一个 `reset`，已经写在对话里的不变。它回答时用哪种语言照你说的话来，不看这里。
- 时区：手机配对后，以及发现和 `prefs.timezone` 不一样时，用 `PATCH /v1/prefs` 发自己的时区（IANA 名字，例如 `Europe/London`）。服务器放在云上时，它自己的时区多半不对。
- 计划卡片（`plan`）只有 `goalId`，内容看 `State.goals`，之后的变化从 `goal`、`goalRemoved` 来；找不到就是删掉了。`draft` 时对这条消息 `approve` 是开始，`deny` 是先不做（目标会删掉）。新的目标由 AI 在对话里列，没有新建的接口。
- 每月重复的提醒看 `day`：31 号的提醒在小月落在月底，下个月要回到 31 号。
- 授权完成后不用客户端做任何事：服务器会发 `connector` 和 `item` 事件，并自动接着做原来的事。

## 它自己的浏览器

- 浏览器开在服务器上，登录一直记着。`State.browser` 和 `browser` 事件是现在的情况；`ready: false` 是服务器上没装 Chrome；演示模式里没有浏览器。
- 对话里的卡片 `type: 'browser'`：`working` 它在操作（`step` 是现在这一步）；`blocked` 停下来等你（`block`）；`user` 你在操作；`done`、`stopped` 是结束了，只留一张小图。`shot` 要带授权头取，换一张就换地址，旧地址 15 秒后失效。`status` 是 `user` 时也可能有 `block`：说明你接管是为了弄这一步。
- `blocked` 时的按钮：`kind: 'code'` 直接在卡片上填，发 `{type:'code', code}`，`sending: true` 时锁住；不对会有 `error`，可以再填。其他几种主要是「打开浏览器」（接管，在画面里自己弄）。`confirm`、`other`、`captcha`、`login` 都可以点「好了」发 `{type:'resume'}`；「先不做」发 `{type:'skip'}`。
- 验证码它能自己拿：`block.auto` 有的时候，在填写框下面多给一条路。`state`：`ask` 显示「让它自己填」的按钮和「这个网站以后都这样」的开关，点了发 `{type:'autocode', always?}`；`looking` 显示「正在等验证码」和从哪里等；`found` 是收到一个，但看不出是不是这个网站的，显示 `text`（码已经盖住），点「就用这个」也是发 `autocode`；`none` 是等了几分钟没有，可以「再等一次」（还是 `autocode`）。你自己填的那个框一直都在。验证码由服务器直接填进网页，不给 AI 看，也不存。
- **不用告诉服务器「弄好了」**：服务器自己每秒看一眼网页，登录成功或验证码通过就自动接着做，等的时候不用 AI。所以「好了」只是补充。验证码也可以直接当消息发出去，对话里会显示成「验证码 ••••••」；发「好了」和点「好了」一样，都不用问 AI。
- 等的时候 `block` 会自己变：登录完要验证码就变成 `code`，要在手机上点「是」就变成 `confirm`。找回密码、网页打不开、还在转圈、另开一页查邮件都不算弄好。验证码交出去以后网页还在转圈时，`sending` 一直是真。
- 付款、下单、发送、删除这类点了收不回来的，它做到那一步才弹审批卡片（前面几步已经做了）。你点同意时网页已经换了，就不点，卡片变成 `failed`；你正在操作浏览器时点同意，回 409 `control`，卡片留着。
- 实时画面 `/v1/browser/live`：HTTP 正文是一段接一段的数据。每段是 4 个字节的长度（大端，不含这 5 个字节的头）、1 个字节的种类、内容：
  - `0` 空的，只为了不断线；
  - `1` 画面：网页宽、高各 2 个字节（大端，CSS 像素），后面是 JPEG。网页没变就不发。`w`、`h`、`dpr` 是你显示的大小，服务器按它定清晰度；
  - `2` 状态 JSON：`{w, h, url, title, loading, control, tabs: [{id, title, on}], focus?: {kind, label, value}, dialog?: {type, message}}`。`focus` 是网页里光标所在的输入框，手机看到它就出键盘，`kind` 是 `text`、`password`（`value` 不给，只能盲打）、`code`、`email`、`tel`、`number`、`url`、`search`、`multi`（多行）；`dialog` 是网页的确认框，用 `{t:'dialog', ok}` 回答。
  - 可以几个设备同时看。断了就重连。
  - 同一个地址用 WebSocket 连更顺：每条二进制消息是 1 个字节的种类加内容，种类同上，另有 `3` 是 `{copied}` 或 `{error: {code, message}}`。收到一张画面就回 `{"seen":1}`（不回就只来两张）；操作发 `{"events": LiveEvent[]}`，不用等回话。
- `LiveEvent`（坐标都是 CSS 像素，按画面里的宽高换算）：
  - `{t:'click', x, y, n?: 2, b?: 'right'}`，`n` 是连着点的第几下（双击：先发一次不带 `n` 的，再发一次 `n: 2`）；拖动用 `down`、`move`、`up`，没按着时 `move` 是悬停；`{t:'wheel', x, y, dx, dy}` 滚动；
  - `{t:'text', s}` 在光标处打字；`{t:'key', k, mods?}` 按键（`Enter`、`Backspace`、`Tab`、`Escape`、`ArrowDown`、`a`……，mods：1 Alt、2 Ctrl、4 Meta、8 Shift）；
  - `{t:'fill', s, go?}` 把整个输入框换成 s，`go` 就接着按回车或跳到下一格，手机上用；
  - `{t:'back'}`、`forward`、`reload`、`{t:'goto', url}`、`{t:'tab', id}`、`{t:'close', id}`。
  - 一次最多 100 个，按顺序做。滚动和移动攒 30 到 50 毫秒一起发，不要一个事件一个请求。
- 没接管时画面只能看。点一下画面就先接管（不把这一下点进网页），界面上要看得出现在是谁在操作。

## 操控这台电脑

真正动手的是电脑上的 Windows 程序（服务器以后在云上），服务器只发指令。没有连上的电脑时，工具会说「先在电脑上打开 Agent」。

- 程序开着就一直连着 `GET /v1/pc/jobs?name=<电脑名>&allow=<0 或 1>`：正文是一行一个 JSON，空行是心跳（15 秒一次），断了隔 2 秒重连。`allow` 是这台电脑上的总开关「让它操控这台电脑」，默认关；改了就重连一次。同一台电脑后来的连接顶掉先来的。
- 每行是 `{id, op, args, ms}`，做完 `POST /v1/pc/result`，正文 `{id, ok: true, value}` 或 `{id, ok: false, code, message}`（`message` 用中文，会给 AI 看；正文最多 25 MB）。`ms` 是最多做多久。`{id, cancel: true}` 是不用做了。一次只来一个（`cancel` 除外）。
- `args.force: true` 是你看过为什么拦、点了「还是做」。电脑上也要在 App 里亲手选过 No rejection，围栏才放行这一件；没选过照样回 `blocked`。
- `code`：`blocked` 围栏挡住了；`never` 也是围栏，放行了也不做（OpenSync 自己的窗口、数据、程序和服务器，密码框，管理员的窗口，网络文件夹）；`user` 用户正在用电脑，等了一会儿也没停手；`stopped` 用户按了 Esc 或点了停；`gone` 编号或窗口不在了；`changed` 和看的时候不一样了；`off` 总开关没开；`bad` 其他。

| op | args | value |
|---|---|---|
| allow | | 弹窗问坐在电脑前的人「让它操控这台电脑？」→ `{allowed}`，最多等 60 秒。同意就把总开关打开。开关没开时只有这一个和 `windows` 能用 |
| windows | | `{windows: [{id, title, app, exe, active, minimized, blocked?}], idle, locked}`。`app` 是程序的名字（文件说明），`exe` 小写文件名；`idle` 多少毫秒没人碰键盘鼠标；`blocked` 是不能碰的原因 |
| begin | `{title}` | 开始操作：屏幕边上一圈光、上面一个小条「它在操作 · 按 Esc 停下」。`end` 收起来 |
| look | `{window?, find?, max?}` | `{window, kind: 'uia' 或 'ocr', nodes: [Node], more}` 不给 `window` 就是最前面的那个（不算 OpenSync 自己）。界面读不到内容（游戏、自己画的界面）就认字，`kind` 是 `ocr`，每行字一个 Node |
| aim | `{ref?, window?}` | `{node: Node, window, around, real, place}`：真正会按到的是什么。不给 `ref` 就是光标所在的那个。`around` 是所在对话框或附近的字（400 字内）；`real` 是真的按钮、菜单项或链接；`place` 是窗口和标题的指纹，变了说明换了地方 |
| step | `{do, ref?, text?, enter?, place?}` | `{}`。`do`：`click` `double` `right` `type`（先清空再写，`enter` 写完按回车） `press`（`text` 是 `Enter`、`Ctrl+S` 这样的） `scroll`（`text` 是 `up` 或 `down`，或列表里要滚到的字） `focus`（`ref` 或 `text` 里的窗口 id，把窗口放到前面） `close`（关窗口） `wait`（`text` 毫秒数）。给了 `place` 而且对不上，回 `changed`，什么都不做 |
| find_app | `{name}` | `{apps: [{name, id}]}` 开始菜单里名字最像的几个 |
| open | `{app?, path?, url?}` | `app` 是 `find_app` 给的 id；`path` 是文件或文件夹 → `{window?}` 新出来的窗口 |
| shot | `{window?, w?}` | `{jpeg, w, h}`：窗口的样子，base64，宽最多 `w`（默认 900）。不能碰的窗口和密码框不拍 |
| stat | `{path}` | `{exists, dir, size, items?, modified, path}`，`path` 是展开以后的完整路径。`~`、`桌面`、`下载`、`文档`、`图片` 开头的都认 |
| list | `{path}` | `{path, items: [{name, dir, size, modified}], more}` 最多 300 个 |
| find | `{query, in?, days?}` | `{items: [{path, dir, size, modified}], more}` 按名字找，最多 60 个。不给 `in` 就找用户自己的几个文件夹；最多找 15 秒 |
| read | `{path}` | `{name, size, data}` base64，最多 15 MB |
| file | `{do, path, to?, text?, find?}` | `do`：`edit` 只把 `find` 那一段换成 `text`，要正好出现一次 `write` 新建或覆盖文字文件 `append` `mkdir` `copy` `move`（也是改名） `trash`（放进回收站，没有别的删法）→ `{path}`。`to` 已经有同名的就回 `bad`，不覆盖 |
| run | `{command, cwd?, why?, background?}` | `{code, out, cut}` 用 PowerShell 跑，不弹窗口，输出合在一起最多 60 KB。`ms` 到了就结束掉它和它开的程序。`background`：先看 4 秒，还没跑完就留在后台，回 `Task`；跑完时 `POST /v1/pc/done`，正文是这个 `Task` |
| quiet | `{command, cwd?}` | `{ok}` 这条只看不改的命令读的是不是平常的地方。`ok` 才可以不问用户直接跑 |
| task | `{id?, stop?}` | 不给 `id` 是 `{tasks: [Task]}`；给了就是那一条，`stop` 停掉它 |
| code | `{folder, task, check?, why, pass}` | 交给电脑上装的 OpenCode 在后台写代码 → `Task`。只能碰 `folder`，命令只能跑 `check` 那一条；AI 走 `/v1/ai/lent`，`pass` 是一次一换的口令 |

### 用订阅的账号聊天

官方的程序（Codex、Antigravity）在电脑上跑，服务器经电脑和它说话。这几件不用总开关，也不排队：

| 事 | 参数 | |
|---|---|---|
| acc_check | `{}` | → `{accounts:[{id, state, plan?}]}`。不报邮箱 |
| acc_login | `{account}` | 打开官方自己的登录，登完或者关掉才回答 → `{id, state, plan?}` |
| acc_open | `{pipe, account, pass, model, effort}` | 开一个。`pass` 是拿工具的口令 |
| acc_say | `id` 就是 `pipe`，`{line}` | 对它说一行 JSON，不用回答。只放行聊天要用的几句，其余丢掉 |
| acc_close | `id` 就是 `pipe` | 关掉 |

它说的话用 `POST /v1/pc/pipe` 交上来：`{pipe, seq, lines?, end?}` → `{open}`；`seq` 从 1 往上加，重复的不算。
`POST /v1/ai/tools`（`Authorization: Bearer <pass>`）是给官方程序拿工具的 MCP 接口，一场对话一个口令，关了就作废。
| grep | `{query, path?, types?}` | `{hits: [{path, line, text}], more, looked}` 在文件内容里找，存密钥的文件跳过 |
| browser | `{id}` | 在这台电脑的后台开一个看不见的 Chrome，再连 `GET /v1/pc/browser?id=…`（WebSocket），把调试协议的消息原样传。用户在这台电脑上选过「自动」或「这台电脑」才行，不然回 `here`。`browser_forget` 退出所有网站的登录 |

`Task`：`{id, what, seconds, running, code, out?, cut?}`。

服务器在云上时（`State.pc.away`），`Prefs.place` 决定浏览器开在哪里：`auto`（它看着办，平常在云端）、`cloud`、`pc`。服务器就在这台电脑上时没得选，客户端不显示。`BrowserState.onPc` 是现在开在电脑上。

`Node`：`{ref, role, name, value?, on?, open?, off?, focused?, secret?, depth}`。`on` 是勾选、选中；`open` 是下拉、菜单现在展开着，收着的不写。`ref` 像 `e12`，同一个窗口里再看一次，还在的东西编号不变；`role` 是中文（按钮、输入框、菜单项、链接、勾选框、列表项、标签页、文字……）；`secret` 是密码框，不给 `value`。`on` 是勾上了、选中了或者展开了，`off` 是灰的点不了。窗口的 `id` 是一串字，照原样传回来。

**电脑这边自己的围栏**（服务器说什么都不能越过）：

- 这些窗口不看、不拍、不点、不打字：OpenSync 自己、密码管理器、加密货币钱包、网上银行客户端、Windows 安全中心、登录和 UAC 窗口。
- 不往密码框里写字。不往命令行窗口、「运行」框、开始菜单搜索框里打字（要跑命令用 `run`，每次都要用户点头），命令行窗口里也不点。
- 文件夹窗口里不双击、不按回车、不打字，打开东西用 `open`。Windows 键和系统的组合键、Shift+Delete 按不了；`Ctrl+V` 只贴它自己复制的。能运行的文件不新建、不打开。
- 命令：会删掉整个盘或整个用户文件夹的、要管理员的、关掉安全防护的、藏起来看不懂的、直接运行网上下载的、碰到密钥和 OpenSync 自己的，点了头也不跑。
- 文件：系统文件夹、程序文件夹、别的用户的文件夹、OpenSync 自己的 `data`、浏览器和密码管理器存密码的地方、`.ssh` 这类存密钥的地方，不读也不改。删除只放进回收站；`write` 盖掉的旧文件也放进回收站。
- 用户一碰鼠标或键盘就停手，等 2 秒没动静再接着；60 秒还在用就回 `user`。按 Esc（不管哪个窗口在前面）或点小条上的「停」就回 `stopped`，这一轮后面的都不做，并 `POST /v1/run/stop`。
- 锁屏时什么都不做（后台的浏览器除外，它碰不到这台电脑上的东西）。
- 你在用别的窗口时，能不用鼠标键盘的那几步照样做，要抢鼠标的才等。
- 后台浏览器：服务器说的每一句都对着一张清单看，只有浏览网页用得上的才传给 Chrome；`file://`、下载、上传本机文件都不行。网页出门只有一道门，连不到家里的路由器和别的电脑。
- OpenCode：开工前先扫一遍文件夹，有通到外面的链接就不开工，有存密钥的文件就不给它搜索；项目里夹带的插件和设置不认；`.git`、`.vscode` 这类改了会让别的程序跑东西的地方不能改。

对话里的卡片 `type: 'pc'`：`{title, host, app?, step?, shot?, status: 'working' | 'done' | 'stopped'}`，`shot` 和浏览器卡片一样取。连接器编号是 `pc`，权限有 `read`（看窗口和文件）、`write`（点击、打字、整理文件）、`run`（运行命令，每次都问）。

## 语音和视频通话

和它说话、让它替你打电话，用的是同一条线路：`GET /v1/voice`（WebSocket，请求头带 `Authorization: Bearer …`）。听写、想、念都在服务器上，客户端只管声音和画面的进出。

- `?kind=talk`：你和它通话。它听到的、说的都会出现在对话里（`item` 事件照常来，`Item.voice: true`），要点头的卡片也照常弹出来。**嘴上说「可以」不算点头**，卡片一定要点。同时只有一条，后来的顶掉先来的。
- `?kind=call&item=<卡片 id>`：电脑替你打电话时，把对方的声音接进来，见下一节。
- 它的声音是 `Prefs` 里的 `voice`、`voiceSpeed`（0.7～1.4，平常 1）、`voicePitch`（高几个半音，-5～5，平常 0），用 `PATCH /v1/prefs` 改，下一句就换。`voice` 是 `stella`（女声）、`tide`（男声）或 `el:…`（连着「更多声音」时，ElevenLabs 上的）。快慢高低在服务器上算好，客户端照常播。
- `GET /v1/voices` → `{voices: [{id, name, note?}], styles: [{name, speed, pitch}], error?}`，`error` 是 ElevenLabs 那边没取到的原因。`POST /v1/voice/sample {voice?, voiceSpeed?, voicePitch?}` → `{pcm, rate}`，base64 的 16 位单声道，念一句听听，不改设置。
- 打错了、演示模式、没有密钥时，接上后马上收到 `error` 和 `end`，`reason` 就是要给用户看的话。
- 能不能用看 `AiState.voice`（`false` 是还没有 DeepSeek 密钥，听写和念都要它）；`AiState.sees` 为假是现在的模型看不了画面，视频通话时提示换 `deepseek-flash`。

二进制消息，第一个字节是种类：

- 客户端 → 服务器：`0` 声音，后面是 16 kHz、单声道、16 位小端 PCM，每 20～60 毫秒发一段，**一直发**，没人说话也发（静音时发全零）；`1` 画面，后面是 JPEG，长边最多 1024，开着摄像头或共享屏幕时每秒最多 1 张（共享屏幕时长边到 1720，字才认得清；在鼠标的地方画一个红圈；存密码的、钱包、网上银行的窗口涂黑），画面没变就不发（服务器一直用最近的一张，直到你说 `off`）。
- 服务器 → 客户端：`0` 声音，后面是 24 kHz、单声道、16 位小端 PCM。来得比播得快，要排队播。

文字消息是 JSON：

| 方向 | 消息 | 说明 |
|---|---|---|
| ← | `{t:'state', state}` | `listening` 在听；`hearing` 听到你在说；`thinking` 在想或在办事（`label` 是在办什么）；`speaking` 在说。界面上的动画跟着它 |
| ← | `{t:'you', text}` | 听写出来的你说的话 |
| ← | `{t:'me', text}` | 它正要念的一小段，当字幕。`new: true` 是新的一句话开头 |
| ← | `{t:'duck', on}` | 像是有人开口了：把正在播的声音压到两成；`on: false` 恢复 |
| ← | `{t:'flush'}` | 真的被打断了：马上停，丢掉还没播的，然后回 `{t:'left', ms}` |
| ← | `{t:'error', message}` | 给用户看的中文。线路不一定断 |
| ← | `{t:'end', reason}` | 结束了，随后断开。`reason` 可能是空的 |
| → | `{t:'left', ms}` | 收到 `flush` 时还剩多少毫秒没播 |
| → | `{t:'video', on: 'camera' \| 'screen' \| 'off', title?}` | 画面是哪来的。只共享一个窗口时 `title` 是它的标题。关掉时服务器忘掉旧画面 |
| → | `{t:'text', text}` | 通话中打的字，和说的一样 |
| → | `{t:'take', on}` | 只在 `kind=call`：你自己接过来说。它闭嘴，但继续记 |
| → | `{t:'bye'}` | 挂断。直接断开也一样 |

回声要在客户端消掉（iOS 的 voice processing，Windows 的通信流 + AEC），不然它会被自己打断；服务器也会认出自己的话，当作没听见。断线后 10 秒内重连，服务器先发一个 `flush`，再从断开的那一句接着念；超过就算挂了。

## 用你自己的电话号码、WhatsApp、微信打

声音走你自己的电脑：电话用 Windows 的「手机连接」（和你的手机配好对，号码就是你自己的），WhatsApp 和微信用它们的电脑版。**拨打和挂断由你点，它只负责说和听**：不模拟点击，不碰它们的协议，免得账号被限制。

连接器编号 `mycall`，路线：`phone_call` 卡片 `call` 多了 `app: 'phone' | 'whatsapp' | 'wechat'`（没有就是 Twilio）和 `guide`（现在要你做什么，例如「在 WhatsApp 里点一下语音通话」，空的就不显示）。`{type:'call'}` 是「准备好了，开始」，`{type:'hangup'}` 是停下。

服务器通过 `/v1/pc/jobs` 发这几个（不需要「让它操控这台电脑」）：

| op | args | value |
|---|---|---|
| call_check | | `{cable: string 或空, apps: {phone, whatsapp, wechat: 装了没有}, build}`。`cable` 是虚拟声卡（VB-CABLE 这类）的名字 |
| call_open | `{item, app, name, number?}` | 打开那个 App，有号码的直接到那个人或拨号的地方，但是**不点拨打**；屏幕上浮一个小条，写着下一步做什么；然后自己连 `/v1/voice?kind=call&item=…`，把那个 App 播的声音传上来，收到的声音播进虚拟声卡，也在你的喇叭里小声放一份。接好了就回 `{}`；`code: 'no_cable'` 没有虚拟声卡，`'no_app'` 没装 |
| call_close | `{item}` | 断开线路，收起小条 |

小条上有「我来说」（发 `take`，同时把你真的麦克风接过去）和「停」（`{type:'hangup'}`）。线路断了、App 关了也要告诉服务器（断开就行）。说完以后服务器发 `{t:'end', reason: '说完了，点一下挂断。'}` 并断开：小条上显示这句话，几秒后收起；卡片的 `guide` 也会变成在哪里点挂断，40 秒后变空。对方出声以前（响铃时）卡片一直是 `dialing`。

那个 App 的麦克风要选成虚拟声卡，第一次用时界面上一步步带着做：装 VB-CABLE（自己去官网下，装完重启）→ 在 App 里把麦克风选成 `CABLE Output`（电话在 Windows 的「音量合成器」里给「手机连接」选）。

## 电脑上的通知

连接器编号 `notices`（「电脑通知」）。连上以后，电脑上的程序把 Windows 弹出来的通知交给服务器，服务器只在内存里留一天。

- 连接时服务器通过 `/v1/pc/jobs` 发 `notices`（不需要「让它操控这台电脑」），参数空，回 `{allowed}`：Windows 让不让读通知（`UserNotificationListener`，没问过就问一次）。
- `State.connectors` 里 `notices` 是 `on` 的时候，每 3 秒看一次通知中心，有变化才 `POST /v1/pc/notices`，正文 `{name, add: Notice[], gone: [id], idle, first?}`，`idle` 是多少毫秒没人碰键盘鼠标。`add` 是新来的，`gone` 是不见了的（你点开看过，或者清掉了）；`first: true` 是刚开始看时本来就在那里的。一次最多 50 条。`Notice.app` 是程序的名字，`text` 是通知上剩下的字，用换行接起来，最多 1000 字。
- 不交出去的：OpenSync 自己的、密码管理器和验证器的、Windows 安全中心的。
- 断开（不是 `on`）就马上停下不看。

## iPhone 上的短信验证码

连接器编号 `sms`。连接时打开一个网页（`ConnectResult.authUrl`），上面有给 iPhone 扫的二维码，照着在「快捷指令」里加一个自动化：收到带「验证码」的短信，就发到 `POST /sms/<钥匙>`（正文 `{text, from?}` 或纯文字）。这个地址只收短信，别的什么都做不了；里面的码只在内存里留 10 分钟，只用来填它正在登录的网页，AI 看不到。
