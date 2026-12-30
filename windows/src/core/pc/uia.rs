//! 看窗口里有什么：走 Windows 的界面自动化，读不到的就认字。给 AI 的是一张短表，不是整棵树。
// 系统给这些编号起的名字就是大小写混着的
#![allow(non_upper_case_globals)]

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, SAFEARRAY};
use windows::Win32::System::Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetUBound};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::core::{BSTR, Interface};

use super::super::lang::tr;
use super::wins::{self, Win, handle};
use super::{Done, Job, Trouble, bad, blocked, changed, fence, gone, screen};
use crate::tf;

type Element = IUIAutomationElement;

/// 一次最多给多少个
const MANY: usize = 200;
/// 看一个窗口最多花多久
const LONG: Duration = Duration::from_millis(1500);
const NAME: usize = 200;
const VALUE: usize = 500;

/// 这些属性一次全问来，不一个一个跨程序去要
const ASK: &[UIA_PROPERTY_ID] = &[
    UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_BoundingRectanglePropertyId, UIA_IsOffscreenPropertyId, UIA_IsEnabledPropertyId, UIA_IsPasswordPropertyId, UIA_HasKeyboardFocusPropertyId, UIA_ClassNamePropertyId, UIA_AutomationIdPropertyId,
    UIA_FrameworkIdPropertyId, UIA_IsInvokePatternAvailablePropertyId, UIA_ValueValuePropertyId, UIA_ToggleToggleStatePropertyId, UIA_SelectionItemIsSelectedPropertyId, UIA_ExpandCollapseExpandCollapseStatePropertyId,
];

/// 从那边一次问来的样子
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face {
    pub kind: i32,
    pub name: String,
    pub class: String,
    pub auto: String,
    web: bool,
    pub rect: RECT,
    pub away: bool,
    pub enabled: bool,
    pub secret: bool,
    focused: bool,
    invoke: bool,
    value: String,
    on: Option<bool>,
    /// 下拉、菜单、能展开的一段：开着没有
    open: Option<bool>,
}

/// 编号背后的东西
#[derive(Clone)]
pub enum What {
    Element(Element),
    /// 认出来的一行字，在窗口里的位置
    Words(RECT),
}
#[derive(Clone)]
pub struct Seen {
    pub window: isize,
    pub what: What,
    /// 看的时候它叫什么。动手时不一样了，就是换了东西
    pub name: String,
    pub kind: i32,
}

/// 给 AI 的一行
struct Line {
    face: Face,
    el: Option<Element>,
    depth: u8,
    /// 只是个框，里面没有东西就不要
    frame: bool,
}

pub struct Eye {
    pub uia: IUIAutomation2,
    /// 一个东西和它下面一层
    pub near: IUIAutomationCacheRequest,
    pub one: IUIAutomationCacheRequest,
    refs: HashMap<String, Seen>,
    ids: HashMap<(isize, Vec<i32>), String>,
    next: u32,
    /// 这一次看的时候已经给出去的编号
    used: HashSet<String>,
    /// 上一步没动鼠标就点了的那个。再点同一个，说明刚才没有用，这次真的点
    pub last_quiet: Option<String>,
    /// 没说是哪个的时候看到的光标，和那时的窗口
    pub aimed: Option<(String, Element)>,
    /// 剪贴板变到第几次是它自己复制的
    pub copied: u32,
    /// 上次看的、动的是哪个窗口。没说是哪个的时候就是它，而不是这时候碰巧在前面的那个
    pub last: Option<String>,
}

pub fn word(e: windows::core::Error) -> Trouble {
    match e.code().0 as u32 {
        // 东西不在了、那边的程序退出了
        0x8004_0201 | 0x800706BA | 0x800706BE | 0x80010108 | 0x80010012 => gone(tr("这个东西已经不在了，重新看一下窗口。", "This item is gone. Look at the window again.")),
        0x8004_0200 => bad(tr("它现在是灰的，点不了。", "It is greyed out right now.")),
        0x8013_1505 | 0x80010105 => bad(tr("这个程序没有反应，等一下再试。", "This app is not responding. Try again in a moment.")),
        _ => bad(tf!("没做成：{}", "It did not work: {}", e.message().trim())),
    }
}

fn flag(e: &Element, p: UIA_PROPERTY_ID) -> Option<i32> {
    number(&unsafe { e.GetCachedPropertyValueEx(p, true) }.ok()?)
}
/// 「是」在系统里写成 -1，这里当作 1
fn number(v: &VARIANT) -> Option<i32> {
    i32::try_from(v).ok().map(i32::abs)
}
fn string(e: &Element, p: UIA_PROPERTY_ID) -> String {
    unsafe { e.GetCachedPropertyValue(p) }.ok().and_then(|v| BSTR::try_from(&v).ok()).map(|b| b.to_string()).unwrap_or_default()
}
/// 去掉换行、多余的空格和看不见的字
pub fn tidy(s: &str, most: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    for c in s.chars() {
        let c = if c.is_whitespace() || c.is_control() { ' ' } else { c };
        if matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{fffc}' | '\u{e000}'..='\u{f8ff}') || c == ' ' && (out.is_empty() || out.ends_with(' ')) {
            continue;
        }
        if n == most {
            out.push('…');
            break;
        }
        out.push(c);
        n += 1;
    }
    out.trim_end().into()
}

impl Face {
    pub fn of(e: &Element) -> Face {
        unsafe {
            // 问不出来的，当作是密码框
            let secret = !e.CachedIsPassword().is_ok_and(|x| !x.as_bool());
            let kind = e.CachedControlType().map_or(0, |k| k.0);
            let toggle = flag(e, UIA_ToggleToggleStatePropertyId).map(|s| s == ToggleState_On.0);
            let picked = flag(e, UIA_SelectionItemIsSelectedPropertyId).map(|s| s != 0);
            let open = flag(e, UIA_ExpandCollapseExpandCollapseStatePropertyId).filter(|s| *s != ExpandCollapseState_LeafNode.0).map(|s| s != 0);
            let class = string(e, UIA_ClassNamePropertyId);
            Face {
                kind,
                // 一段正文比按钮的名字长
                name: tidy(&string(e, UIA_NamePropertyId), if kind == UIA_TextControlTypeId.0 { NAME * 2 } else { NAME }),
                auto: string(e, UIA_AutomationIdPropertyId),
                web: matches!(string(e, UIA_FrameworkIdPropertyId).as_str(), "Chrome" | "Gecko" | "InternetExplorer"),
                class,
                rect: e.CachedBoundingRectangle().unwrap_or_default(),
                away: e.CachedIsOffscreen().is_ok_and(|x| x.as_bool()),
                enabled: e.CachedIsEnabled().is_ok_and(|x| x.as_bool()),
                secret,
                focused: e.CachedHasKeyboardFocus().is_ok_and(|x| x.as_bool()),
                invoke: flag(e, UIA_IsInvokePatternAvailablePropertyId) == Some(1),
                value: if secret { String::new() } else { tidy(&string(e, UIA_ValueValuePropertyId), VALUE) },
                on: toggle.or(picked),
                open,
            }
        }
    }
    fn is(&self, k: &[UIA_CONTROLTYPE_ID]) -> bool {
        k.iter().any(|k| k.0 == self.kind)
    }
    /// 真的按钮、菜单项或者链接
    pub fn real(&self) -> bool {
        self.is(&[UIA_ButtonControlTypeId, UIA_SplitButtonControlTypeId, UIA_MenuItemControlTypeId, UIA_HyperlinkControlTypeId])
    }
    /// 点了会有反应的
    fn live(&self) -> bool {
        self.real()
            || self.is(&[
                UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId, UIA_EditControlTypeId, UIA_ListItemControlTypeId, UIA_RadioButtonControlTypeId, UIA_SliderControlTypeId, UIA_SpinnerControlTypeId, UIA_TabItemControlTypeId, UIA_TreeItemControlTypeId,
                UIA_DataItemControlTypeId, UIA_HeaderItemControlTypeId,
            ])
            || self.invoke
    }
    /// 网页里只因为「点了有反应」才算能点的一块。整个表单、整页也常常是这样
    fn loose(&self) -> bool {
        self.web && self.invoke && !Face { invoke: false, ..self.clone() }.live()
    }
    /// 能打字的
    pub fn writes(&self) -> bool {
        self.is(&[UIA_EditControlTypeId, UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId, UIA_SpinnerControlTypeId]) && !self.page()
    }
    fn lists(&self) -> bool {
        self.is(&[UIA_ListControlTypeId, UIA_TreeControlTypeId, UIA_TableControlTypeId, UIA_DataGridControlTypeId])
    }
    /// 搜索框下面给你挑的一条
    pub fn offered(&self) -> bool {
        !self.secret && self.is(&[UIA_ListItemControlTypeId, UIA_DataItemControlTypeId, UIA_TreeItemControlTypeId, UIA_MenuItemControlTypeId])
    }
    /// 里面能滚的那种大块
    pub fn holds(&self) -> bool {
        self.lists() || self.is(&[UIA_DocumentControlTypeId, UIA_PaneControlTypeId])
    }
    /// 整个网页，它的值是网址
    fn page(&self) -> bool {
        self.web && self.is(&[UIA_DocumentControlTypeId])
    }
    fn text(&self) -> bool {
        self.is(&[UIA_TextControlTypeId])
    }
    fn role(&self) -> &'static str {
        match UIA_CONTROLTYPE_ID(self.kind) {
            UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId => "按钮",
            UIA_CheckBoxControlTypeId => "勾选框",
            UIA_ComboBoxControlTypeId => "下拉框",
            UIA_EditControlTypeId => "输入框",
            UIA_HyperlinkControlTypeId => "链接",
            UIA_ImageControlTypeId => "图片",
            UIA_ListItemControlTypeId => "列表项",
            UIA_ListControlTypeId => "列表",
            UIA_MenuControlTypeId | UIA_MenuBarControlTypeId => "菜单",
            UIA_MenuItemControlTypeId => "菜单项",
            UIA_ProgressBarControlTypeId => "进度条",
            UIA_RadioButtonControlTypeId => "单选",
            UIA_SliderControlTypeId => "滑块",
            UIA_SpinnerControlTypeId => "数字框",
            UIA_StatusBarControlTypeId => "状态栏",
            UIA_TabControlTypeId => "标签栏",
            UIA_TabItemControlTypeId => "标签页",
            UIA_TreeControlTypeId => "树",
            UIA_TreeItemControlTypeId => "树节点",
            UIA_DataGridControlTypeId | UIA_TableControlTypeId => "表格",
            UIA_DataItemControlTypeId => "行",
            UIA_HeaderItemControlTypeId => "列头",
            UIA_DocumentControlTypeId if self.web => "网页",
            UIA_DocumentControlTypeId => "文档",
            UIA_WindowControlTypeId => "窗口",
            UIA_TextControlTypeId | WORDS => "文字",
            _ if self.invoke => "可点的",
            _ => "一组",
        }
    }
    pub fn json(&self, id: &str, depth: u8) -> Value {
        let mut v = json!({ "ref": id, "role": self.role(), "name": self.name, "depth": depth });
        if !self.value.is_empty() && self.value != self.name {
            v["value"] = json!(self.value);
        }
        if let Some(on) = self.on {
            v["on"] = json!(on);
        }
        for (k, on) in [("off", !self.enabled), ("open", self.open == Some(true)), ("focused", self.focused), ("secret", self.secret)] {
            if on {
                v[k] = json!(true);
            }
        }
        v
    }
}
/// 认出来的字，不是真的控件
pub const WORDS: UIA_CONTROLTYPE_ID = UIA_CONTROLTYPE_ID(-1);

pub fn overlap(a: &RECT, b: &RECT) -> bool {
    !empty(a) && !empty(b) && a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}
fn empty(r: &RECT) -> bool {
    r.right <= r.left || r.bottom <= r.top
}
pub fn middle(r: &RECT) -> POINT {
    POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 }
}

/// 一趟看下来
struct Walk<'a> {
    eye: &'a Eye,
    job: &'a Job<'a>,
    out: Vec<Line>,
    end: Instant,
    /// 窗口的范围，外面的不看
    room: RECT,
    most: usize,
    /// 滚到外面的也要。找东西时才用
    far: bool,
    /// 没看完
    more: bool,
    /// 看到了不能看的网页
    hidden: Option<&'static str>,
}

impl Walk<'_> {
    fn down(&mut self, e: &Element, depth: u8) -> Done<()> {
        self.job.go()?;
        if self.out.len() >= self.most || Instant::now() > self.end || depth > 60 {
            self.more = true;
            return Ok(());
        }
        let Ok(kids) = (unsafe { e.BuildUpdatedCache(&self.eye.near).and_then(|e| e.GetCachedChildren()) }) else { return Ok(()) };
        for i in 0..unsafe { kids.Length() }.unwrap_or(0) {
            if let Ok(k) = unsafe { kids.GetElement(i) } {
                self.see(k, depth)?;
            }
        }
        Ok(())
    }

    fn see(&mut self, e: Element, depth: u8) -> Done<()> {
        let f = Face::of(&e);
        // 滚动条、分隔线、标题栏上的三个按钮：没有用，关窗口另有办法
        if f.is(&[UIA_ScrollBarControlTypeId, UIA_ThumbControlTypeId, UIA_SeparatorControlTypeId, UIA_TitleBarControlTypeId, UIA_ToolTipControlTypeId]) {
            return Ok(());
        }
        if f.page()
            && let Some(why) = fence::page(&f.value, self.job.server())
        {
            self.hidden = Some(why);
            return Ok(());
        }
        // 没有大小的壳，里面的可能看得见；没有大小的按钮、列表项，是滚到外面去了
        let shell = empty(&f.rect) && !f.live() && !f.text();
        if !self.far && !shell && (f.away && !f.is(&[UIA_WindowControlTypeId, UIA_PaneControlTypeId]) || !overlap(&f.rect, &self.room)) {
            return Ok(());
        }
        let named = !f.name.is_empty();
        // 菜单打开以后，有的程序把里面的几项放在菜单项下面，所以它不算到底了
        let menu = f.is(&[UIA_MenuItemControlTypeId]);
        let leaf = f.text() || f.is(&[UIA_ImageControlTypeId, UIA_ProgressBarControlTypeId]) || f.writes() || named && f.real() && !menu || named && f.is(&[UIA_CheckBoxControlTypeId, UIA_RadioButtonControlTypeId, UIA_TabItemControlTypeId, UIA_SliderControlTypeId, UIA_HeaderItemControlTypeId]);
        let group = f.page()
            || named && f.is(&[UIA_WindowControlTypeId, UIA_GroupControlTypeId, UIA_ListControlTypeId, UIA_TreeControlTypeId, UIA_TableControlTypeId, UIA_DataGridControlTypeId, UIA_MenuControlTypeId, UIA_TabControlTypeId, UIA_ToolBarControlTypeId, UIA_StatusBarControlTypeId]);
        let keep = f.live() || f.text() && named || f.writes() || f.is(&[UIA_ImageControlTypeId, UIA_ProgressBarControlTypeId]) && (named || !f.value.is_empty());
        let at = self.out.len();
        if keep || group {
            self.out.push(Line { face: f.clone(), el: Some(e.clone()), depth, frame: !keep });
        }
        if !leaf {
            // 列表这些里面，只看露出来的那几项
            let room = self.room;
            // 网页自己会说哪些滚到外面去了；从列表里弹出来的菜单就在列表的范围外面，不能裁掉
            if !empty(&f.rect) && f.lists() && !f.web {
                self.room = RECT { left: room.left.max(f.rect.left), top: room.top.max(f.rect.top), right: room.right.min(f.rect.right), bottom: room.bottom.min(f.rect.bottom) };
            }
            self.down(&e, depth + (keep || group) as u8)?;
            self.room = room;
            if keep && !group {
                self.adopt(at, f.loose());
            }
        }
        // 记事本、Word 的正文没有「值」，只能问文字
        if f.writes()
            && !f.secret
            && f.value.is_empty()
            && let Some(t) = written(&e, VALUE as i32 * 2)
            && let Some(l) = self.out.get_mut(at)
        {
            l.face.value = tidy(&t, VALUE);
        }
        Ok(())
    }

    /// 没有名字的按钮、列表项，用里面的字当名字；名字里已经有的字不再说一遍
    fn adopt(&mut self, at: usize, loose: bool) {
        let mut kids = self.out.split_off(at + 1);
        // 里面还有好几样能点的、或者有能填的：它只是个框，不能把里面的字都收成它的名字。点里面的字照样点得到它
        if loose && (kids.iter().any(|k| k.face.writes()) || kids.iter().filter(|k| k.face.live()).count() > 1) {
            self.out.pop();
            kids.iter_mut().for_each(|k| k.depth = k.depth.saturating_sub(1));
            self.out.extend(kids);
            return;
        }
        let me = &mut self.out[at];
        if me.face.name.is_empty() {
            let words: Vec<&str> = kids.iter().filter(|k| k.face.text() || k.face.is(&[UIA_ImageControlTypeId])).map(|k| k.face.name.as_str()).collect();
            me.face.name = tidy(&words.join(" "), NAME);
        }
        let name = me.face.name.clone();
        self.out.extend(kids.into_iter().filter(|k| !(k.face.text() || k.face.is(&[UIA_ImageControlTypeId])) || !name.contains(&k.face.name)));
    }
}

/// 正文里的字
pub fn written(e: &Element, most: i32) -> Option<String> {
    unsafe { e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?.DocumentRange().ok()?.GetText(most).ok() }.map(|b| b.to_string())
}

/// 同一个网站的链接只留后面那一截，一页几十个，全写出来太长
fn shorter(link: &str, page: &str) -> String {
    let here = page.split(['#', '?']).next().unwrap_or_default();
    let site = page.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
    let near = link.strip_prefix(here).filter(|r| r.starts_with(['#', '?']));
    tidy(near.or_else(|| link.strip_prefix(&site).filter(|r| r.starts_with('/'))).unwrap_or(link), 80)
}

/// 把标签并到它说的那一格里，零碎的字连成一句，去掉空的框
fn compact(mut all: Vec<Line>) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let needs = |f: &Face| f.name.is_empty() && f.is(&[UIA_EditControlTypeId, UIA_ComboBoxControlTypeId, UIA_CheckBoxControlTypeId, UIA_RadioButtonControlTypeId, UIA_SliderControlTypeId, UIA_SpinnerControlTypeId]);
    let mut page = String::new();
    let mut it = all.drain(..).peekable();
    while let Some(mut l) = it.next() {
        if l.face.page() {
            page = l.face.value.clone();
        } else if l.face.is(&[UIA_HyperlinkControlTypeId]) {
            l.face.value = shorter(&l.face.value, &page);
        }
        if needs(&l.face) {
            let after = l.face.is(&[UIA_CheckBoxControlTypeId, UIA_RadioButtonControlTypeId]);
            let close = |t: &Line| t.face.text() && t.face.name.chars().count() < 40 && t.depth.abs_diff(l.depth) <= 1;
            if after && let Some(t) = it.next_if(&close) {
                l.face.name = t.face.name;
            } else if !after && let Some(t) = out.pop_if(|t| close(t)) {
                l.face.name = t.face.name;
            }
        }
        if let Some(last) = out.last_mut() {
            let (a, b) = (&last.face, &l.face);
            // 标签和格子的名字一样，或者图片和旁边的字一样
            if a.text() && !b.text() && a.name.trim_end_matches([':', '：', '*', ' ']) == b.name.trim_end_matches([':', '：', '*', ' ']) && !l.frame {
                out.pop();
            } else if b.text() && a.name == b.name {
                continue;
            } else if a.text() && b.text() && last.depth == l.depth && a.name.chars().count() + b.name.chars().count() < 160 {
                let joined = format!("{} {}", a.name, b.name);
                last.face.name = joined;
                continue;
            }
        }
        // 没有名字的图标按钮，留一点线索
        if l.face.name.is_empty() && !l.frame && l.face.value.is_empty() && !l.face.writes() {
            let hint = tidy(&l.face.auto, 40);
            if hint.is_empty() || !hint.contains(char::is_alphabetic) {
                if !l.face.real() {
                    continue;
                }
                l.face.name = tr("没有名字", "No name").into();
            } else {
                l.face.name = tf!("没有名字，{hint}", "No name, {hint}");
            }
        }
        out.push(l);
    }
    // 从后往前看，后面没有更深的，框里就是空的
    let mut i = out.len();
    while i > 0 {
        i -= 1;
        if out[i].frame && !out[i].face.page() && out.get(i + 1).is_none_or(|n| n.depth <= out[i].depth) {
            out.remove(i);
        }
    }
    out
}

impl Eye {
    pub fn new() -> Done<Eye> {
        unsafe {
            let uia: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).map_err(word)?;
            // 按下去的时候别把窗口拉到前面，也别等一个死掉的程序太久
            _ = uia.SetAutoSetFocus(false);
            _ = uia.SetConnectionTimeout(1500);
            _ = uia.SetTransactionTimeout(2500);
            let ask = |scope: TreeScope| {
                let c = uia.CreateCacheRequest()?;
                for p in ASK {
                    c.AddProperty(*p)?;
                }
                c.SetTreeScope(scope)?;
                Ok(c)
            };
            let near = ask(TreeScope(TreeScope_Element.0 | TreeScope_Children.0)).map_err(word)?;
            let one = ask(TreeScope_Element).map_err(word)?;
            Ok(Eye { uia, near, one, refs: HashMap::new(), ids: HashMap::new(), next: 0, used: HashSet::new(), last_quiet: None, aimed: None, copied: 0, last: None })
        }
    }

    fn runtime(&self, e: &Element) -> Vec<i32> {
        unsafe {
            let Ok(a) = e.GetRuntimeId() else { return Vec::new() };
            let out = numbers(a);
            _ = SafeArrayDestroy(a);
            out
        }
    }

    /// 同一个窗口里再看一次，还在的东西编号不变。有的老程序每次给的记号都不一样，就认样子：同一个位置、同样的名字
    fn name(&mut self, key: Vec<i32>, at: &RECT, seen: Seen) -> String {
        let room = wins::frame(handle(seen.window));
        let looks = (seen.window, vec![-2, seen.kind, short(&seen.name), at.left - room.left, at.top - room.top]);
        let key = (seen.window, key);
        let known = self.ids.get(&key).filter(|_| !key.1.is_empty()).or_else(|| self.ids.get(&looks).filter(|id| !self.used.contains(*id))).cloned();
        let id = known.unwrap_or_else(|| {
            self.next += 1;
            format!("e{}", self.next)
        });
        self.ids.insert(key, id.clone());
        self.ids.insert(looks, id.clone());
        self.used.insert(id.clone());
        self.refs.insert(id.clone(), seen);
        id
    }
    /// 窗口关了的、太多的，都不留
    fn forget(&mut self) {
        let alive: HashSet<isize> = self.refs.values().map(|s| s.window).filter(|w| unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(handle(*w))) }.as_bool()).collect();
        if self.refs.len() > 6000 {
            (self.refs, self.ids) = Default::default();
        }
        self.refs.retain(|_, s| alive.contains(&s.window));
        self.ids.retain(|k, _| alive.contains(&k.0));
    }

    fn walk(&self, job: &Job, w: &Win, most: usize, far: bool) -> Done<(Vec<Line>, bool)> {
        // 菜单和下拉在自己的小窗口里，盖在最上面，先看它们
        let mut roots = wins::popups(w);
        roots.push(handle(w.hwnd));
        let mut k = Walk { eye: self, job, out: Vec::new(), end: Instant::now() + LONG, room: RECT::default(), most, far, more: false, hidden: None };
        for h in roots {
            k.room = wins::frame(h);
            if let Ok(e) = unsafe { self.uia.ElementFromHandle(h) } {
                k.down(&e, 0)?;
            }
        }
        match k.hidden {
            Some(why) => Err(blocked(why)),
            None => Ok((k.out, k.more)),
        }
    }

    pub fn look(&mut self, job: &Job, w: Win, find: &str, max: usize) -> Done {
        if wins::minimized(w.hwnd) {
            return Err(bad("这个窗口收在任务栏里，看不到。先用 focus 把它放到前面。"));
        }
        if unsafe { windows::Win32::UI::WindowsAndMessaging::IsHungAppWindow(handle(w.hwnd)) }.as_bool() {
            return Err(bad("这个程序没有反应，等一下再看。"));
        }
        self.forget();
        self.last = Some(w.id());
        let max = if max == 0 { MANY } else { max.min(600) };
        let words: Vec<String> = find.to_lowercase().split_whitespace().map(Into::into).collect();
        let (most, far) = if words.is_empty() { (max * 2, false) } else { (4000, true) };
        let (mut all, mut more) = self.walk(job, &w, most, far)?;
        // Chromium 做的程序，有人来问才开始准备网页那一块。等一下再看，最多三次；别的程序再看一次就够
        let web = w.class.starts_with("Chrome_WidgetWin");
        let blank = |all: &[Line]| all.iter().position(|l| l.face.page()).is_none_or(|i| i + 1 >= all.len());
        for i in 0..if web { 3 } else { 1 } {
            if all.iter().any(|l| l.face.live()) && !(web && blank(&all)) {
                break;
            }
            if i == 1 && blank(&all) && !wins::buried(&w) {
                wins::stir(job, &w)?;
            }
            job.rest(if web { 500 } else { 250 })?;
            (all, more) = self.walk(job, &w, most, far)?;
        }
        // 新开的网页整个被盖住，浏览器就不画它，看到的只有标题栏。不说清楚，会以为网页是空的
        if web && blank(&all) && wins::buried(&w) {
            return Err(bad("这个窗口整个被别的窗口盖住了，里面还没有画出来，看不到。先用 focus 把它放到前面，再看。"));
        }
        let mut all = compact(all);
        let mut kind = "uia";
        if !all.iter().any(|l| l.face.live()) && all.len() < 4 {
            let read = screen::read(job, self, &w)?;
            if read.len() > all.len() {
                (kind, more) = ("ocr", false);
                all = read.into_iter().map(|(name, rect)| Line { face: Face { kind: WORDS.0, name, rect, enabled: true, ..Default::default() }, el: None, depth: 0, frame: false }).collect();
            }
        }
        if !words.is_empty() {
            all.retain(|l| {
                let s = format!("{} {} {}", l.face.role(), l.face.name, l.face.value).to_lowercase();
                words.iter().all(|w| s.contains(w))
            });
        }
        // 打开的菜单，有的程序在两个地方都说一遍
        let mut once = HashSet::new();
        all.retain(|l| !l.face.is(&[UIA_MenuItemControlTypeId]) || once.insert((l.face.name.clone(), l.face.rect.left, l.face.rect.top)));
        if all.len() > max {
            (more, _) = (true, all.truncate(max));
        }
        let room = wins::frame(handle(w.hwnd));
        let mut twins: HashMap<String, i32> = HashMap::new();
        self.used.clear();
        // 去掉了一些框，深浅重新数
        let mut above: Vec<u8> = Vec::new();
        // 同一个东西，小窗口里说一遍，大窗口里又说一遍
        let mut told: HashSet<Vec<i32>> = HashSet::new();
        let nodes: Vec<Value> = all
            .into_iter()
            .filter_map(|l| {
                above.retain(|d| *d < l.depth);
                let depth = above.len() as u8;
                above.push(l.depth);
                let at = l.face.rect;
                let (key, what) = match l.el {
                    Some(e) => (self.runtime(&e), What::Element(e)),
                    None => {
                        let n = twins.entry(l.face.name.clone()).or_default();
                        *n += 1;
                        let r = l.face.rect;
                        (vec![-1, short(&l.face.name), *n], What::Words(RECT { left: r.left - room.left, right: r.right - room.left, top: r.top - room.top, bottom: r.bottom - room.top }))
                    }
                };
                if !key.is_empty() && !told.insert(key.clone()) {
                    return None;
                }
                let id = self.name(key, &at, Seen { window: w.hwnd, what, name: l.face.name.clone(), kind: l.face.kind });
                Some(l.face.json(&id, depth))
            })
            .collect();
        Ok(json!({ "window": w.json(), "kind": kind, "nodes": nodes, "more": more }))
    }

    /// 没说是哪个窗口：上次看的那个，还没看过就是最前面的
    pub fn here(&self) -> Done<Win> {
        self.last.as_ref().and_then(|id| Win::find(id).ok()).map_or_else(wins::top, Ok)?.open()
    }

    /// 编号对应的东西，和它所在的窗口。窗口每次都重新过一遍围栏
    pub fn get(&self, id: &str) -> Done<(Seen, Win)> {
        let s = self.refs.get(id.trim()).cloned().ok_or_else(|| gone(tr("没有这个编号，重新看一下窗口。", "There is no item with this number. Look at the window again.")))?;
        let w = wins::info(handle(s.window)).ok_or_else(|| gone(tr("这个窗口已经关了。", "This window has been closed.")))?.open()?;
        Ok((s, w))
    }

    /// 它现在的样子
    pub fn now(&self, e: &Element) -> Done<(Element, Face)> {
        let e = unsafe { e.BuildUpdatedCache(&self.one) }.map_err(word)?;
        let f = Face::of(&e);
        Ok((e, f))
    }
    /// 和看的时候是不是同一个。列表滚动时，同一格会换成别的内容
    pub fn same(&self, s: &Seen, f: &Face) -> Done<()> {
        // 名字可能是从里面的字、旁边的标签借来的，原来没有名字的不比
        if f.kind != s.kind || !f.name.is_empty() && !alike(&s.name, &f.name) {
            return Err(changed(tf!("这里现在是「{}」，和看的时候不一样了。重新看一下。", "This is now “{}”, not what was there before. Look again.", if f.name.is_empty() { tr(f.role(), "something else") } else { &f.name })));
        }
        Ok(())
    }

    pub fn parent(&self, e: &Element) -> Option<(Element, Face)> {
        let e = unsafe { self.uia.ControlViewWalker().ok()?.GetParentElementBuildCache(e, &self.one).ok()? };
        let f = Face::of(&e);
        Some((e, f))
    }
    /// 在一个能看的网页里面，不是浏览器自己的地址栏
    pub fn in_page(&self, job: &Job, e: &Element) -> bool {
        let mut at = self.parent(e);
        for _ in 0..200 {
            let Some((e, f)) = at else { return false };
            if f.page() {
                return fence::page(&f.value, job.server()).is_none();
            }
            at = self.parent(&e);
        }
        false
    }
    pub fn is(&self, a: &Element, b: &Element) -> bool {
        unsafe { self.uia.CompareElements(a, b) }.is_ok_and(|b| b.as_bool())
    }
    /// `e` 就是 `of`，或者在它里面
    pub fn within(&self, e: &Element, of: &Element) -> bool {
        let mut at = Some(e.clone());
        for _ in 0..24 {
            let Some(x) = at else { return false };
            if self.is(&x, of) {
                return true;
            }
            at = unsafe { self.uia.RawViewWalker().and_then(|w| w.GetParentElement(&x)) }.ok();
        }
        false
    }
    /// 光标在的那个，要在这个窗口里
    pub fn focused(&self, w: &Win) -> Option<(Element, Face)> {
        let e = unsafe { self.uia.GetFocusedElementBuildCache(&self.one) }.ok()?;
        let f = Face::of(&e);
        (unsafe { e.CurrentProcessId() }.ok()? as u32 == w.pid || w.class == "ApplicationFrameWindow").then_some((e, f))
    }

    /// 字和图片点下去，真正反应的是外面的按钮。找到它
    pub fn actual(&self, e: Element, f: Face) -> (Element, Face) {
        if f.live() || f.writes() {
            return (e, f);
        }
        let mut at = e.clone();
        for _ in 0..4 {
            let Some((p, x)) = self.parent(&at) else { break };
            if x.live() {
                return (p, x);
            }
            at = p;
        }
        (e, f)
    }

    pub fn aim(&mut self, job: &Job, id: Option<&str>, window: Option<Win>) -> Done {
        let (w, e, f) = match id {
            Some(id) => {
                let (s, w) = self.get(id)?;
                match &s.what {
                    What::Element(e) => {
                        let (e, f) = self.now(e)?;
                        self.same(&s, &f)?;
                        let (e, mut f) = if f.secret { (e, f) } else { self.actual(e, f) };
                        if f.name.is_empty() {
                            f.name = s.name;
                        }
                        (w, e, f)
                    }
                    What::Words(r) => {
                        let lines = screen::read(job, self, &w)?;
                        let near: Vec<&str> = lines.iter().map(|l| l.0.as_str()).collect();
                        if !near.contains(&s.name.as_str()) {
                            return Err(gone(tr("这行字已经不在了，重新看一下窗口。", "This text is gone. Look at the window again.")));
                        }
                        let f = Face { kind: WORDS.0, name: s.name.clone(), rect: *r, enabled: true, ..Default::default() };
                        return Ok(json!({ "node": f.json(id, 0), "window": w.json(), "around": around(&near, &s.name), "real": false, "place": w.place() }));
                    }
                }
            }
            None => {
                let w = match window {
                    Some(w) => w,
                    None => self.here()?,
                };
                // 按键只会到最前面的窗口，所以先放到前面，再看光标在哪
                job.turn()?;
                wins::bring(job, w.hwnd)?;
                let (e, f) = self.focused(&w).ok_or_else(|| bad(tr("光标没有停在这个窗口里。", "The cursor is not in this window.")))?;
                self.aimed = Some((w.place(), e.clone()));
                (w, e, f)
            }
        };
        let near = self.around(job, &e, &f)?;
        self.used.clear();
        let id = self.name(self.runtime(&e), &f.rect, Seen { window: w.hwnd, what: What::Element(e), name: f.name.clone(), kind: f.kind });
        Ok(json!({ "node": f.json(&id, 0), "window": w.json(), "around": near, "real": f.real(), "place": w.place() }))
    }

    /// 所在对话框里的字，或者附近的字
    fn around(&self, job: &Job, e: &Element, f: &Face) -> Done<String> {
        let mut at = e.clone();
        let mut words = Vec::new();
        for _ in 0..6 {
            let Some((p, x)) = self.parent(&at) else { break };
            let mut k = Walk { eye: self, job, out: Vec::new(), end: Instant::now() + Duration::from_millis(300), room: x.rect, most: 120, far: true, more: false, hidden: None };
            k.down(&p, 0)?;
            words = k.out.into_iter().filter(|l| !l.face.name.is_empty() && !l.frame).map(|l| l.face.name).collect::<Vec<_>>();
            if words.iter().map(|w| w.chars().count()).sum::<usize>() > 80 || x.is(&[UIA_WindowControlTypeId]) || x.page() {
                break;
            }
            at = p;
        }
        Ok(around(&words.iter().map(String::as_str).collect::<Vec<_>>(), &f.name))
    }

    /// 窗口里的密码框在哪里，拍的时候涂掉。开着不能看的网页，或者问不出来，就不拍
    pub fn secrets(&self, job: &Job, w: &Win) -> Done<Vec<RECT>> {
        unsafe {
            let root = self.uia.ElementFromHandle(handle(w.hwnd)).map_err(word)?;
            let secret = self.uia.CreatePropertyCondition(UIA_IsPasswordPropertyId, &VARIANT::from(true)).map_err(word)?;
            let page = self.uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_DocumentControlTypeId.0)).map_err(word)?;
            let all = root.FindAllBuildCache(TreeScope_Descendants, &self.uia.CreateOrCondition(&secret, &page).map_err(word)?, &self.one).map_err(word)?;
            let mut out = Vec::new();
            for f in (0..all.Length().unwrap_or(0)).filter_map(|i| all.GetElement(i).ok()).map(|e| Face::of(&e)) {
                if f.secret {
                    out.push(f.rect);
                } else if let Some(why) = fence::page(&f.value, job.server()).filter(|_| f.page()) {
                    return Err(blocked(why));
                }
            }
            Ok(out)
        }
    }
    pub fn pattern<T: Interface>(&self, e: &Element, id: UIA_PATTERN_ID) -> Option<T> {
        unsafe { e.GetCurrentPatternAs(id) }.ok()
    }
}

/// 看的时候叫 `was`，现在叫 `now`，是不是同一个。未读数、时间会变，不算；日历上的 15 和 18、订单 1001 和 1002 不是同一个
fn alike(was: &str, now: &str) -> bool {
    let strip = |s: &str| s.chars().filter(|c| c.is_alphabetic()).take(60).collect::<String>();
    let long = |s: &str| s.split(|c: char| !c.is_ascii_digit()).filter(|n| n.len() > 2).map(String::from).collect::<Vec<_>>();
    let name = strip(now);
    if name.is_empty() {
        return was.contains(now.trim());
    }
    strip(was).contains(&name) && long(now).iter().all(|n| was.contains(n.as_str()))
}

/// 它前后的字，一共 400 个以内
fn around(all: &[&str], me: &str) -> String {
    let at = all.iter().position(|x| *x == me).unwrap_or(all.len() / 2);
    let (mut a, mut b, mut n) = (at, at, 0);
    loop {
        let before = n;
        if a > 0 && n + all[a - 1].chars().count() < 400 {
            a -= 1;
            n += all[a].chars().count() + 1;
        }
        if b < all.len() && n + all[b].chars().count() < 400 {
            n += all[b].chars().count() + 1;
            b += 1;
        }
        if n == before {
            return all[a..b].join(" ");
        }
    }
}

fn short(s: &str) -> i32 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish() as i32
}
fn numbers(a: *const SAFEARRAY) -> Vec<i32> {
    unsafe {
        let last = SafeArrayGetUBound(a, 1).unwrap_or(-1);
        (0..=last)
            .map(|i| {
                let mut v = 0i32;
                _ = SafeArrayGetElement(a, &i, (&raw mut v).cast());
                v
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: UIA_CONTROLTYPE_ID, name: &str, depth: u8) -> Line {
        Line { face: Face { kind: kind.0, name: name.into(), enabled: true, ..Default::default() }, el: None, depth, frame: false }
    }
    fn names(all: Vec<Line>) -> Vec<String> {
        compact(all).iter().map(|l| format!("{} {}", l.face.role(), l.face.name)).collect()
    }

    #[test]
    fn labels_belong_to_their_boxes() {
        let (text, edit, check) = (UIA_TextControlTypeId, UIA_EditControlTypeId, UIA_CheckBoxControlTypeId);
        assert_eq!(names(vec![line(text, "姓名", 1), line(edit, "", 1), line(check, "", 1), line(text, "记住我", 1)]), ["输入框 姓名", "勾选框 记住我"]);
        assert_eq!(names(vec![line(text, "邮箱：", 1), line(edit, "邮箱", 1)]), ["输入框 邮箱"]);
        assert_eq!(names(vec![line(text, "共", 2), line(text, "3", 2), line(text, "件", 2), line(UIA_ButtonControlTypeId, "付款", 2)]), ["文字 共 3 件", "按钮 付款"]);
    }

    #[test]
    fn empty_frames_go_away() {
        let mut a = line(UIA_GroupControlTypeId, "外面", 0);
        let mut b = line(UIA_ListControlTypeId, "空的", 1);
        (a.frame, b.frame) = (true, true);
        assert!(names(vec![a, b]).is_empty());
        let mut a = line(UIA_ListControlTypeId, "收件箱", 0);
        a.frame = true;
        assert_eq!(names(vec![a, line(UIA_ListItemControlTypeId, "第一封", 1)]), ["列表 收件箱", "列表项 第一封"]);
        let mut icon = line(UIA_ButtonControlTypeId, "", 0);
        icon.face.auto = "btnSend".into();
        assert_eq!(names(vec![icon, line(UIA_ButtonControlTypeId, "", 0), line(UIA_ListItemControlTypeId, "", 0)]), ["按钮 没有名字，btnSend", "按钮 没有名字"]);
    }

    #[test]
    fn links_are_short() {
        let s = |l| shorter(l, "https://a.com/list?page=2#top");
        assert_eq!([s("https://a.com/list#x"), s("https://a.com/list?page=3"), s("https://a.com/b/c?d=1"), s("https://a.com.evil.cn/x"), s("https://b.com/")], ["#x", "?page=3", "/b/c?d=1", "https://a.com.evil.cn/x", "https://b.com/"]);
        assert_eq!(shorter("https://b.com/x", ""), "https://b.com/x");
    }

    #[test]
    fn yes_and_no() {
        assert_eq!([number(&true.into()), number(&false.into()), number(&3.into()), number(&BSTR::from("字").into())], [Some(1), Some(0), Some(3), None]);
    }

    #[test]
    fn a_password_has_no_value() {
        let f = Face { kind: UIA_EditControlTypeId.0, name: "密码".into(), secret: true, enabled: false, on: None, ..Default::default() };
        assert_eq!(f.json("e1", 2), json!({ "ref": "e1", "role": "输入框", "name": "密码", "depth": 2, "secret": true, "off": true }));
    }

    #[test]
    fn the_same_one() {
        for (was, now) in [("收件箱 (3)", "收件箱 (4)"), ("小王 晚上见 12:30", "小王 晚上见 12:41"), ("姓名 必填", "姓名"), ("15", "15")] {
            assert!(alike(was, now), "{was} {now}");
        }
        for (was, now) in [("15", "18"), ("订单 1001", "订单 1002"), ("保存", "删除"), ("+", "−")] {
            assert!(!alike(was, now), "{was} {now}");
        }
    }

    #[test]
    fn words_around_the_button() {
        let long = "字".repeat(400);
        let all = ["很远", &long, "确定要删除吗？", "删除", "取消", &long, "更远"];
        assert_eq!(around(&all, "删除"), "确定要删除吗？ 删除 取消");
        assert_eq!(around(&["甲", "乙"], "没有"), "甲 乙");
        assert_eq!(around(&[], "没有"), "");
        assert_eq!(tidy(" 一\n\n二\u{200b}\t三  ", 3), "一 二…");
    }
}
