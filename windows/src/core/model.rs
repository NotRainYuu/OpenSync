//! 与 server/src/protocol.ts 一一对应。遇到不认识的内容跳过，不让整个界面打不开。
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::lang::tr;

pub type Millis = f64;

/// 逐个解码，读不懂的一条跳过，不影响其他的
pub(super) fn list<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(Vec::<Value>::deserialize(d)?.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}
/// 读不懂就当作没有，不影响外面那一层
fn maybe<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Option<T>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).ok())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectorStatus {
    #[default]
    Off,
    Connecting,
    On,
    Expired,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Scope {
    pub id: String,
    pub label: String,
    /// read 或 write
    pub kind: String,
    #[serde(default)]
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Field {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub placeholder: String,
    #[serde(default)]
    pub secret: bool,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Link {
    pub label: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Setup {
    pub steps: Vec<String>,
    pub link: Option<Link>,
    pub fields: Vec<Field>,
    /// 点了同意，它会自己去弄好。这是它要做的几件事；空的就只能照着填
    #[serde(default)]
    pub auto: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Connector {
    pub id: String,
    pub name: String,
    pub category: String,
    pub blurb: String,
    /// "brand:gmail" 用 shared/icons 里的官方图标；"symbol:mail" 用 SynexUI 的图标
    pub icon: String,
    pub can: Vec<String>,
    pub cannot: Option<String>,
    pub scopes: Vec<Scope>,
    /// direct、mcp 或 handoff
    pub route: String,
    /// oauth、fields 或 none
    pub auth: String,
    pub setup: Option<Setup>,
    pub event: Option<String>,
    pub status: ConnectorStatus,
    pub granted: Vec<String>,
    /// some 改动前问；always 每一步都问
    pub ask: String,
    pub events: bool,
    pub since: Option<Millis>,
    pub account: Option<String>,
    pub error: Option<String>,
    #[serde(default)]
    pub custom: bool,
    /// 你点了同意，它正在自己去连
    #[serde(default)]
    pub linking: bool,
}

impl Connector {
    pub fn is_handoff(&self) -> bool {
        self.route == "handoff"
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectStatus {
    Idle,
    Connecting,
    On,
    Expired,
    Declined,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ApprovalStatus {
    Waiting,
    Sending,
    Done,
    Denied,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StepState {
    Doing,
    Done,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CallStatus {
    Waiting,
    Denied,
    Dialing,
    Live,
    Ended,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Row {
    pub label: String,
    pub value: String,
    pub was: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectCard {
    pub connector_id: String,
    pub status: ConnectStatus,
    pub then: String,
    pub error: Option<String>,
    #[serde(default)]
    pub alternatives: Vec<String>,
    /// 缺的那种权限：read 或 write。已经连着、只是没给这个权限时也会弹卡片
    pub need: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalCard {
    pub connector_id: Option<String>,
    pub title: String,
    pub rows: Vec<Row>,
    pub body: Option<String>,
    #[serde(default)]
    pub editable: bool,
    pub confirm: String,
    pub deny: String,
    pub done: String,
    pub always: Option<String>,
    #[serde(default)]
    pub danger: bool,
    pub status: ApprovalStatus,
    #[serde(default)]
    pub auto: bool,
    pub undo_until: Option<Millis>,
    pub error: Option<String>,
    /// 确定没做成，可以照原样再做一次
    #[serde(default)]
    pub retry: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: String,
    pub label: String,
    pub state: StepState,
    pub connector_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ProgressCard {
    pub steps: Vec<Step>,
    pub done: bool,
    #[serde(default)]
    pub stopped: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgendaItem {
    pub id: String,
    pub start: Millis,
    pub end: Millis,
    #[serde(default)]
    pub all_day: bool,
    pub title: String,
    pub note: Option<String>,
    #[serde(default)]
    pub clash: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AgendaCard {
    pub title: String,
    pub items: Vec<AgendaItem>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ChoiceOption {
    pub id: String,
    pub title: String,
    pub meta: Vec<String>,
    pub tag: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ChoicesCard {
    pub title: String,
    pub options: Vec<ChoiceOption>,
    pub picked: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BasketItem {
    pub id: String,
    pub name: String,
    pub price: f64,
    pub qty: i64,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BasketCard {
    pub title: String,
    pub currency: String,
    pub items: Vec<BasketItem>,
    pub fee: f64,
    pub confirm: String,
    /// editing 或 confirmed
    pub status: String,
}

impl BasketCard {
    pub fn editing(&self) -> bool {
        self.status == "editing"
    }
    pub fn total(&self) -> f64 {
        self.fee + self.items.iter().map(|i| i.price * i.qty as f64).sum::<f64>()
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandoffCard {
    pub connector_id: String,
    pub title: String,
    pub note: String,
    pub button: String,
    pub url: String,
    pub fallback_url: Option<String>,
    #[serde(default)]
    pub opened: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderCard {
    pub reminder_id: String,
}

/// 计划的内容在 `State::goals` 里
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanCard {
    pub goal_id: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Source {
    pub title: String,
    pub url: String,
    pub site: String,
}

/// 推荐的几样东西，点一下打开
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LinksCard {
    pub title: Option<String>,
    pub items: Vec<Link1>,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Link1 {
    #[serde(default)]
    pub id: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub site: String,
    pub note: Option<String>,
    pub price: Option<String>,
    pub tag: Option<String>,
    /// 封面，在服务器上的地址
    pub image: Option<String>,
    #[serde(default)]
    pub video: bool,
}

/// 搜以前的对话找到的一条
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Found {
    pub id: String,
    pub at: Millis,
    #[serde(default)]
    pub mine: bool,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SourcesCard {
    pub items: Vec<Source>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CallShare {
    pub id: String,
    pub label: String,
    pub value: String,
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CallLine {
    /// ai 或 them
    pub who: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallCard {
    pub name: String,
    pub number: String,
    pub purpose: String,
    pub shares: Vec<CallShare>,
    pub status: CallStatus,
    pub started_at: Option<Millis>,
    pub ended_at: Option<Millis>,
    pub lines: Vec<CallLine>,
    pub result: Option<String>,
    #[serde(default)]
    pub cut: bool,
    #[serde(default)]
    pub simulated: bool,
    /// 用你自己的号码或者 App 打。没有就是 Twilio
    pub app: Option<CallApp>,
    /// 现在要你做什么
    #[serde(default)]
    pub guide: String,
}

/// 从你的电脑上打出去的几种办法
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CallApp {
    Phone,
    Whatsapp,
    Wechat,
}

impl CallApp {
    /// 电脑上那个程序的名字
    pub fn title(self) -> &'static str {
        match self {
            CallApp::Phone => tr("手机连接", "Phone Link"),
            CallApp::Whatsapp => "WhatsApp",
            CallApp::Wechat => tr("微信", "WeChat"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrowserStatus {
    /// 它在操作
    Working,
    /// 停下来等你
    Blocked,
    /// 你在操作
    User,
    Done,
    Stopped,
}

/// 停下来等你做的那一步
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Block {
    /// code、login、captcha、confirm 或 other
    pub kind: String,
    pub title: String,
    pub hint: Option<String>,
    pub error: Option<String>,
    /// 验证码正在填
    #[serde(default)]
    pub sending: bool,
    /// 它可以自己去拿这个验证码。老的服务器没有
    #[serde(default, deserialize_with = "maybe")]
    pub auto: Option<Auto>,
}
impl Block {
    /// 它自己在等验证码，不用你管
    pub fn looking(&self) -> bool {
        self.auto.as_ref().is_some_and(|a| a.state == AutoState::Looking)
    }
}

/// 它自己去拿验证码，到哪一步了
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Auto {
    pub state: AutoState,
    /// 从哪里找，例如「Gmail、电脑通知」
    #[serde(default)]
    pub from: String,
    /// 收到的那一条写了什么，验证码已经盖住
    #[serde(default)]
    pub text: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AutoState {
    /// 问你让不让
    Ask,
    /// 正在等
    Looking,
    /// 收到一个，看不出是不是这个网站的
    Found,
    /// 等了几分钟没有
    None,
}

/// 它在自己的浏览器里办的一件事
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct BrowserCard {
    pub title: String,
    pub site: String,
    pub url: String,
    /// 正在做哪一步
    pub step: Option<String>,
    /// 网页的小图。换一张就换一个地址
    pub shot: Option<String>,
    pub status: BrowserStatus,
    pub block: Option<Block>,
}

impl BrowserCard {
    pub fn over(&self) -> bool {
        matches!(self.status, BrowserStatus::Done | BrowserStatus::Stopped)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PcStatus {
    Working,
    Done,
    Stopped,
}

/// 它在你的电脑上办的一件事
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PcCard {
    pub title: String,
    /// 哪台电脑
    pub host: String,
    /// 正在哪个程序里
    pub app: Option<String>,
    pub step: Option<String>,
    /// 窗口的小图，换一张就换一个地址
    pub shot: Option<String>,
    pub status: PcStatus,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Card {
    Connect(ConnectCard),
    Approval(ApprovalCard),
    Progress(ProgressCard),
    Agenda(AgendaCard),
    Choices(ChoicesCard),
    Basket(BasketCard),
    Handoff(HandoffCard),
    Reminder(ReminderCard),
    Plan(PlanCard),
    Sources(SourcesCard),
    Links(LinksCard),
    Call(CallCard),
    Browser(BrowserCard),
    Pc(PcCard),
    Made(MadeCard),
    #[serde(other)]
    Unknown,
}

/// 它做好的一样东西
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MadeCard {
    pub made: Made,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MadeKind {
    /// 小工具，在浏览器里打开
    App,
    Pdf,
    Word,
    Sheet,
    Text,
    Audio,
    /// 以后才有的种类
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Made {
    pub id: String,
    pub kind: MadeKind,
    pub title: String,
    #[serde(default)]
    pub note: Option<String>,
    pub file: FileRef,
    /// 只有小工具有：接在服务器地址后面，里面带着钥匙
    #[serde(default)]
    pub link: Option<String>,
    #[serde(default)]
    pub at: Millis,
}

/// 「点子」页里的一条
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Idea {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub connector_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Ideas {
    #[serde(deserialize_with = "list")]
    pub ideas: Vec<Idea>,
    pub at: Millis,
    /// 正在想新的
    pub making: bool,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    User,
    Agent,
    Card,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FileRef {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemEvent {
    pub label: String,
    pub connector_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ItemError {
    pub code: String,
    /// settings 去设置；retry 重试；none 没有按钮
    pub action: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Item {
    pub id: String,
    pub at: Millis,
    pub kind: ItemKind,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub files: Vec<FileRef>,
    #[serde(default)]
    pub streaming: bool,
    #[serde(default)]
    pub replies: Vec<String>,
    pub event: Option<ItemEvent>,
    pub error: Option<ItemError>,
    pub card: Option<Card>,
    /// 通话里说的
    #[serde(default)]
    pub voice: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    #[default]
    Idle,
    Thinking,
    Tool,
    Writing,
    Waiting,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub state: Phase,
    pub label: Option<String>,
    pub waiting_item_id: Option<String>,
    /// 轮到你了：要你点卡片、在电脑上弄一步，或者它做到一半问了你一句
    #[serde(default)]
    pub yours: bool,
}

impl Run {
    pub fn busy(&self) -> bool {
        matches!(self.state, Phase::Thinking | Phase::Tool | Phase::Writing)
    }
}

/// 你在卡片上做的操作
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum CardAction {
    Declined,
    Approve {
        #[serde(skip_serializing_if = "Option::is_none")]
        body: Option<String>,
        always: bool,
    },
    Deny,
    Undo,
    Pick { id: String },
    Qty { id: String, qty: i64 },
    Confirm,
    Opened,
    Share { id: String, on: bool },
    Call,
    Hangup,
    /// 验证码
    Code { code: String },
    /// 让它自己去拿验证码；就用收到的这个；再等一次
    Autocode {
        /// 这个网站以后都这样
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        always: bool,
    },
    /// 你弄好了，接着做
    Resume,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReminderKind {
    Time,
    Task,
    Watch,
    Event,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Repeat {
    Daily,
    Weekdays,
    Weekly,
    Monthly,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub text: String,
    pub kind: ReminderKind,
    pub at: Millis,
    pub repeat: Option<Repeat>,
    pub when: Option<String>,
    /// 每月几号。小月没有 31 号时，at 落在月底，下个月再回到 31 号
    pub day: Option<u32>,
    /// 到时候要它做的事，和标题不一样时才有
    pub task: Option<String>,
    /// 盯不了的原因
    pub problem: Option<String>,
    pub connector_id: Option<String>,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub done: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GoalStepState {
    Todo,
    Doing,
    /// 在等时间、等回信，或者等你
    Waiting,
    Done,
    Skipped,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalStep {
    pub id: String,
    pub title: String,
    pub state: GoalStepState,
    /// 做完的写结果，在等的写在等什么
    pub note: Option<String>,
    /// 等的是你
    #[serde(default)]
    pub you: bool,
    pub reminder_id: Option<String>,
}

impl GoalStep {
    /// 不用再管的：做完了，或者不做了
    pub fn over(&self) -> bool {
        matches!(self.state, GoalStepState::Done | GoalStepState::Skipped)
    }
    pub fn needs_you(&self) -> bool {
        self.state == GoalStepState::Waiting && self.you
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GoalState {
    /// 列好了，等你点开始
    Draft,
    Active,
    Paused,
    Done,
}

/// 一件要分好几步、可能跨好几天的事。它自己一步步往前做
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    pub id: String,
    pub title: String,
    /// 做成什么样算完成
    pub aim: Option<String>,
    pub state: GoalState,
    /// 先停着的时候，为什么停着
    pub why: Option<String>,
    #[serde(deserialize_with = "list")]
    pub steps: Vec<GoalStep>,
    pub at: Millis,
    /// 最后一次有进展
    pub updated: Millis,
    /// 对话里的那张卡片
    pub item_id: Option<String>,
}

impl Goal {
    /// 做完几步
    pub fn done(&self) -> usize {
        self.steps.iter().filter(|s| s.over()).count()
    }
    /// 停下来等你的那一步
    pub fn needs_you(&self) -> Option<&GoalStep> {
        self.steps.iter().find(|s| s.needs_you()).filter(|_| self.state == GoalState::Active)
    }
}

/// 配对过的设备
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub at: Millis,
    /// 就是现在这台
    #[serde(default)]
    pub current: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub id: String,
    pub at: Millis,
    /// read write call perm remind error
    pub kind: String,
    pub title: String,
    pub detail: Option<String>,
    pub connector_id: Option<String>,
    pub item_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Memory {
    pub id: String,
    pub text: String,
    pub from: String,
    pub at: Millis,
    /// 在 MEMORY.md 的哪一段：likes open，别的都算「关于你」
    #[serde(default)]
    pub group: Option<String>,
}

/// 它的人设。`by`：start 还没改过，you 你改的，it 它自己改的
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Soul {
    pub text: String,
    pub at: Millis,
    pub by: String,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct FileText {
    pub text: String,
    pub at: Millis,
}
/// 它自己的两个文件，和它们在服务器的哪个文件夹里
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct OwnFiles {
    pub soul: Soul,
    pub memory: FileText,
    pub folder: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OwnFile {
    #[default]
    Soul,
    Memory,
}
impl OwnFile {
    pub fn name(self) -> &'static str {
        match self {
            OwnFile::Soul => "SOUL.md",
            OwnFile::Memory => "MEMORY.md",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub key: String,
    pub label: String,
    pub connector_id: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Persona {
    pub name: String,
    pub avatar: Option<String>,
    pub tone: String,
    pub call_me: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Prefs {
    /// 动手前问多少：ask auto full open。老的服务器没有，就是 auto
    #[serde(default = "auto")]
    pub mode: String,
    /// off important all
    pub proactive: String,
    pub quiet: bool,
    pub quiet_from: String,
    pub quiet_to: String,
    pub timezone: String,
    pub bark: String,
    /// 它说话的声音：stella 女声，tide 男声，el: 开头的是 ElevenLabs 上的
    #[serde(default = "stella")]
    pub voice: String,
    /// 说多快，平常是 1
    #[serde(default = "one")]
    pub voice_speed: f32,
    /// 高几个半音，平常是 0
    pub voice_pitch: f32,
    /// 服务器在云上时，浏览器开在哪里：auto 它看着办，cloud 云端，pc 你的电脑
    #[serde(default = "auto")]
    pub place: String,
    /// 服务器写的字用哪种语言。老的服务器没有，还没有人定过也没有
    pub lang: Option<String>,
    /// 早上第一条消息的时间，例如 08:10，空的是不要。老的服务器没有这一项
    pub morning: Option<String>,
    /// 不看这些程序的通知
    #[serde(deserialize_with = "list")]
    pub mute: Vec<String>,
}
fn auto() -> String {
    "auto".into()
}
/// 你的电脑
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct PcHost {
    /// 连着的话，叫什么
    pub name: Option<String>,
    /// 服务器不在这台电脑上，有两个地方可以选
    pub away: bool,
}
fn stella() -> String {
    "stella".into()
}
fn one() -> f32 {
    1.0
}

/// 可以选的声音
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Voices {
    pub voices: Vec<VoiceChoice>,
    pub styles: Vec<VoiceStyle>,
    /// 更多的声音没取到，为什么
    pub error: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VoiceChoice {
    pub id: String,
    pub name: String,
    pub note: Option<String>,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VoiceStyle {
    pub name: String,
    pub speed: f32,
    pub pitch: f32,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiPreset {
    pub id: String,
    pub name: String,
    pub api: String,
    pub base_url: String,
    pub models: Vec<String>,
    pub needs_key: bool,
    pub key_url: Option<String>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AiFailure {
    pub code: String,
    pub message: String,
}

/// 用订阅账号的一家。登录和运行都在官方自己的程序里
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AiAccount {
    pub id: String,
    pub name: String,
    /// unknown missing out busy in
    pub state: String,
    pub plan: Option<String>,
    #[serde(default)]
    pub models: Vec<AiModel>,
    /// 官方的安装说明
    pub install: String,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AiModel {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AiChosen {
    pub id: String,
    pub model: String,
    pub effort: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ai {
    pub accounts: Vec<AiAccount>,
    /// 聊天正在用哪个账号。没有就是用密钥
    pub account: Option<AiChosen>,
    /// 账号这会儿用不了，先换成密钥的原因
    pub account_note: Option<String>,
    pub configured: bool,
    pub preset: String,
    pub name: String,
    pub model: String,
    pub base_url: String,
    pub key_hint: String,
    /// none low high max
    pub effort: String,
    pub presets: Vec<AiPreset>,
    pub last_error: Option<AiFailure>,
    /// 能听能说
    pub voice: bool,
    /// 看得了画面
    pub sees: bool,
}

impl Ai {
    /// 填好了密钥的那家能用
    pub fn keyed(&self) -> bool {
        self.configured && !self.model.is_empty()
    }
    /// 正在用哪家的哪个模型
    pub fn using(&self) -> (String, String) {
        let Some(c) = &self.account else { return (self.name.clone(), self.model.clone()) };
        let a = self.accounts.iter().find(|a| a.id == c.id);
        let model = a.and_then(|a| a.models.iter().find(|m| m.id == c.model)).map_or(c.model.clone(), |m| m.name.clone());
        (a.map_or(c.id.clone(), |a| a.name.clone()), model)
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AiCheck {
    pub label: String,
    pub ok: bool,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AiTest {
    pub ok: bool,
    pub message: String,
    pub ms: Option<f64>,
    pub checks: Vec<AiCheck>,
}

/// 谁在操作它的浏览器
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Hand {
    #[default]
    Agent,
    User,
}

/// 它自己的浏览器现在的情况
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Browser {
    /// 服务器上装了 Chrome
    pub ready: bool,
    pub open: bool,
    pub url: String,
    pub title: String,
    pub control: Hand,
    /// 正在办的那张卡片
    pub item_id: Option<String>,
    /// 开在你的电脑上，不是服务器上
    #[serde(default)]
    pub on_pc: bool,
}

/// 资料库里的一页
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub kind: String,
    /// Markdown
    pub text: String,
    /// 别的叫法，找的时候用
    #[serde(deserialize_with = "list")]
    pub keys: Vec<String>,
    /// 怎么来的
    pub from: String,
    pub at: Millis,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub seq: i64,
    pub now: Millis,
    pub version: String,
    pub demo: bool,
    pub run: Run,
    #[serde(deserialize_with = "list")]
    pub items: Vec<Item>,
    pub has_more: bool,
    #[serde(deserialize_with = "list")]
    pub connectors: Vec<Connector>,
    #[serde(deserialize_with = "list")]
    pub reminders: Vec<Reminder>,
    /// 老的服务器没有这一项
    #[serde(default, deserialize_with = "list")]
    pub goals: Vec<Goal>,
    #[serde(deserialize_with = "list")]
    pub activities: Vec<Activity>,
    #[serde(deserialize_with = "list")]
    pub memories: Vec<Memory>,
    #[serde(deserialize_with = "list")]
    pub grants: Vec<Grant>,
    pub persona: Persona,
    /// 老的服务器没有这一项
    #[serde(default)]
    pub soul: Soul,
    pub prefs: Prefs,
    pub ai: Ai,
    /// 老的服务器没有这一项
    #[serde(default)]
    pub browser: Browser,
    #[serde(default)]
    pub pc: PcHost,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    #[serde(deserialize_with = "list")]
    pub items: Vec<Item>,
    pub has_more: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Event {
    Item { item: Item },
    Delta { id: String, text: String },
    ItemRemoved { id: String },
    Run { run: Run },
    Connector { connector: Connector },
    ConnectorRemoved { id: String },
    Reminder { reminder: Reminder },
    ReminderRemoved { id: String },
    Goal { goal: Goal },
    GoalRemoved { id: String },
    Activity { activity: Activity },
    Memory { memory: Memory },
    MemoryRemoved { id: String },
    Page { page: Entry },
    PageRemoved { id: String },
    Made { made: Made },
    MadeRemoved { id: String },
    Ideas(Ideas),
    Grants { grants: Vec<Grant> },
    Persona { persona: Persona },
    Soul { soul: Soul },
    Prefs { prefs: Prefs },
    Ai { ai: Ai },
    Demo { demo: bool },
    Browser { browser: Browser },
    Pc { pc: PcHost },
    Notify { title: String, body: String, item_id: Option<String> },
    Reset,
    #[serde(other)]
    Unknown,
}

/// 序号和内容分开读：内容读不懂时序号照样往前走
#[derive(Clone, Debug)]
pub struct Stamped {
    pub seq: i64,
    pub event: Event,
}

impl Stamped {
    pub fn parse(json: &str) -> Option<Stamped> {
        let v: Value = serde_json::from_str(json).ok()?;
        let seq = v.get("seq")?.as_i64()?;
        Some(Stamped { seq, event: serde_json::from_value(v).unwrap_or(Event::Unknown) })
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectResult {
    pub ok: bool,
    #[serde(default)]
    pub status: String,
    pub auth_url: Option<String>,
    pub error: Option<String>,
    pub field: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_shared_fixture() {
        let s: State = serde_json::from_str(include_str!("../../../shared/fixtures/state.json")).unwrap();
        assert!(s.items.len() > 20);
        assert!(!s.items.iter().any(|i| i.card == Some(Card::Unknown)));
        assert!(s.connectors.len() >= 20);
        assert_eq!(s.reminders.len(), 4);
        assert!(s.browser.ready && s.browser.item_id.as_deref() == Some("w4"));
    }

    #[test]
    fn a_server_without_a_browser_still_works() {
        let mut v: Value = serde_json::from_str(include_str!("../../../shared/fixtures/state.json")).unwrap();
        v.as_object_mut().unwrap().remove("browser");
        let s: State = serde_json::from_value(v).unwrap();
        assert_eq!(s.browser, Browser::default());
        assert!(!s.browser.ready && !s.browser.open);
    }

    #[test]
    fn plans_are_read_and_an_old_server_has_none() {
        let mut v: Value = serde_json::from_str(include_str!("../../../shared/fixtures/state.json")).unwrap();
        v.as_object_mut().unwrap().remove("goals");
        assert!(serde_json::from_value::<State>(v.clone()).unwrap().goals.is_empty());
        v["goals"] = serde_json::json!([
            { "id": "g1", "title": "去东京", "state": "active", "at": 1, "updated": 2, "itemId": "i1", "steps": [
                { "id": "s1", "title": "查机票", "state": "done", "note": "¥2,300" },
                { "id": "s2", "title": "选酒店", "state": "waiting", "you": true, "note": "三选一" },
                { "id": "s3", "title": "以后才有的样子", "state": "somethingNew" },
            ] },
            { "id": "g2", "title": "读不懂的", "state": "somethingNew" },
        ]);
        let s: State = serde_json::from_value(v).unwrap();
        assert_eq!(s.goals.len(), 1);
        let g = &s.goals[0];
        assert_eq!((g.done(), g.steps.len(), g.needs_you().unwrap().id.as_str()), (1, 2, "s2"));
        let e = Stamped::parse(r#"{"seq":9,"type":"goalRemoved","id":"g1"}"#).unwrap();
        assert!(matches!(e.event, Event::GoalRemoved { id } if id == "g1"));
    }

    #[test]
    fn unknown_things_do_not_break_it() {
        let e = Stamped::parse(r#"{"seq":7,"type":"somethingNew","x":1}"#).unwrap();
        assert_eq!(e.seq, 7);
        assert!(matches!(e.event, Event::Unknown));
        let i: Item = serde_json::from_str(r#"{"id":"a","at":1,"kind":"card","card":{"type":"hologram","z":2}}"#).unwrap();
        assert_eq!(i.card, Some(Card::Unknown));
        let e = Stamped::parse(r#"{"seq":8,"type":"notify","title":"a","body":"b","itemId":"c"}"#).unwrap();
        assert!(matches!(e.event, Event::Notify { item_id: Some(_), .. }));
    }

    #[test]
    fn actions_are_written_as_the_server_reads_them() {
        let j = |a: CardAction| serde_json::to_string(&a).unwrap();
        assert_eq!(j(CardAction::Hangup), r#"{"type":"hangup"}"#);
        assert_eq!(j(CardAction::Code { code: "123456".into() }), r#"{"type":"code","code":"123456"}"#);
        assert_eq!(j(CardAction::Resume), r#"{"type":"resume"}"#);
        assert_eq!(j(CardAction::Qty { id: "b".into(), qty: 2 }), r#"{"type":"qty","id":"b","qty":2}"#);
        assert_eq!(j(CardAction::Approve { body: None, always: true }), r#"{"type":"approve","always":true}"#);
    }

    #[test]
    fn what_is_new_is_read_and_an_old_server_has_none_of_it() {
        let mut v: Value = serde_json::from_str(include_str!("../../../shared/fixtures/state.json")).unwrap();
        let s: State = serde_json::from_value(v.clone()).unwrap();
        assert_eq!((s.prefs.morning.as_deref(), s.prefs.mute.len()), (Some("08:10"), 1));
        for k in ["morning", "mute"] {
            v["prefs"].as_object_mut().unwrap().remove(k);
        }
        let s: State = serde_json::from_value(v).unwrap();
        assert_eq!((s.prefs.morning, s.prefs.mute.len()), (None, 0));

        let block = |more: &str| serde_json::from_str::<Block>(&format!(r#"{{"kind":"code","title":"填一下验证码"{more}}}"#)).unwrap().auto;
        assert_eq!(block(""), None);
        assert_eq!(block(r#","auto":{"state":"looking","from":"Gmail"}"#), Some(Auto { state: AutoState::Looking, from: "Gmail".into(), text: None }));
        // 以后才有的样子：那一条路不显示，自己填的框照旧
        assert_eq!(block(r#","auto":{"state":"somethingNew","from":"Gmail"}"#), None);

        let file = r#""file":{"id":"f","name":"a.zip","mime":"x","size":1,"url":"/v1/files/f"}"#;
        let m: Made = serde_json::from_str(&format!(r#"{{"id":"m","kind":"somethingNew","title":"a",{file}}}"#)).unwrap();
        assert_eq!((m.kind, m.link, m.note), (MadeKind::Other, None, None));
        let e = Stamped::parse(r#"{"seq":9,"type":"ideas","ideas":[{"id":"a","title":"排一下周末","text":"","say":"x","connectorId":"gmail"},{"id":"b"}],"at":1,"making":true}"#).unwrap();
        assert!(matches!(e.event, Event::Ideas(i) if i.ideas.len() == 1 && i.making && i.ideas[0].connector_id.as_deref() == Some("gmail")));
        assert!(matches!(Stamped::parse(r#"{"seq":9,"type":"madeRemoved","id":"m"}"#).unwrap().event, Event::MadeRemoved { id } if id == "m"));
        assert_eq!(serde_json::to_string(&CardAction::Autocode { always: false }).unwrap(), r#"{"type":"autocode"}"#);
        assert_eq!(serde_json::to_string(&CardAction::Autocode { always: true }).unwrap(), r#"{"type":"autocode","always":true}"#);
    }
}
