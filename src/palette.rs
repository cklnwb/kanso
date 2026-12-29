use crate::app::Ev;
use crate::ext::{self, Added, Found};
use crate::lang::pick;
use crate::webstore::is_ad_block;
use crate::keys::{Action, CTRL, KeyMap};
use crate::layout::{Rc4, TabId};
use crate::search::{self, pretty, score};
use crate::store::{Profile, Store, now};
use crate::ui::{Colors, Font, Painter, paint, wide};
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

pub const ROWS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    All,
    Open,
    Commands,
    Tabs,
    Bookmarks,
    History,
    Links,
    Profiles,
    Themes,
    Fonts,
    Logins,
    Extensions,
    Downloads,
    Rename,
    BookUrl,
    Engines,
    Startup,
    ConfirmClear,
    ConfirmLogins,
}

impl Mode {
    fn title(self) -> &'static str {
        match self {
            Mode::All => tr!("Palette", "パレット", "面板"),
            Mode::Open => tr!("Open", "開く", "打开"),
            Mode::Commands => tr!("Commands", "コマンド", "命令"),
            Mode::Tabs => tr!("Tabs", "タブ", "标签页"),
            Mode::Bookmarks => tr!("Bookmarks", "ブックマーク", "书签"),
            Mode::History => tr!("History", "履歴", "浏览记录"),
            Mode::Links => tr!("Link", "リンク", "链接"),
            Mode::Profiles => tr!("Profiles", "プロファイル", "用户配置"),
            Mode::Themes => tr!("Theme", "テーマ", "主题"),
            Mode::Fonts => tr!("Font", "フォント", "字体"),
            Mode::Engines => tr!("Search engine", "検索エンジン", "搜索引擎"),
            Mode::Startup => tr!("Startup", "起動したとき", "启动时"),
            Mode::Logins => tr!("Fill in password", "パスワードを入力", "填入密码"),
            Mode::Extensions => tr!("Extensions", "拡張機能", "扩展程序"),
            Mode::Downloads => tr!("Downloads", "ダウンロード", "下载"),
            Mode::Rename => tr!("Name", "名前", "名称"),
            Mode::BookUrl => tr!("Link", "リンク", "链接"),
            Mode::ConfirmLogins => tr!("Delete all imported passwords? This cannot be undone", "インポートしたパスワードをすべて削除しますか？ 元に戻せません", "要删除全部导入的密码吗？此操作无法撤销"),
            Mode::ConfirmClear => tr!("Clear all browsing history? This cannot be undone", "閲覧履歴の一覧をすべて消しますか？ 元に戻せません", "要清除全部浏览记录吗？此操作无法撤销"),
        }
    }
}

#[derive(Clone, Debug)]
pub enum What {
    Tab(TabId),
    Act(Action),
    Url(String),
    Book(String),
    Hist(String),
    Link(usize, String),
    Profile(String),
    NewProfile(String),
    Login(String),
    Ext(String, Option<String>),
    Pin(String),
    AddExt(String),
    PickExt,
    Got(String),
    GotDir,
    WebStore,
    Engine(String, String),
    Startup(crate::store::Startup),
    Rename(String),
    BookUrl(String),
    Theme(String),
    Font(String),
    ClearLogins,
    ClearHistory,
    Cancel,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub what: What,
    tag: &'static str,
    title: String,
    sub: String,
}

pub struct Link {
    pub index: usize,
    pub text: String,
    pub url: String,
    pub field: bool,
    pub visible: bool,
}

pub struct TabInfo {
    pub id: TabId,
    pub title: String,
    pub url: String,
    pub current: bool,
}

pub struct Source<'a> {
    pub tabs: Vec<TabInfo>,
    pub store: &'a Store,
    pub keys: &'a KeyMap,
    pub search: &'a str,
    pub profiles: Vec<Profile>,
    pub logins: &'a [String],
    pub themes: Vec<String>,
    pub theme: &'a str,
    pub fonts: &'a [String],
    pub font: &'a str,
    pub own_search: &'a str,
    pub startup: crate::store::Startup,
    pub added: &'a [Added],
    pub found: &'a [Found],
    pub downloads: &'a [crate::downloads::Got],
    pub secret: bool,
    pub profile: &'a str,
}

#[derive(Clone, Copy)]
pub enum Move {
    By(i32),
}

pub struct Palette {
    pub hwnd: HWND,
    edit: HWND,
    base: Mode,
    pub mode: Mode,
    pub items: Vec<Item>,
    pub sel: usize,
    top: usize,
    rows: usize,
    pub hot: Option<usize>,
    hints: std::cell::RefCell<Vec<(i32, i32, &'static str)>>,
    query: String,
    pub links: Option<Vec<Link>>,
    pub open: bool,
    place: (i32, i32, i32, i32),
    span: Option<(i32, i32)>,
}

thread_local! {
    static LAST_MOUSE: Cell<isize> = const { Cell::new(-1) };
    static EDIT_COLORS: Cell<(COLORREF, COLORREF, HBRUSH)> = const { Cell::new((COLORREF(0), COLORREF(0), HBRUSH(std::ptr::null_mut()))) };
}

impl Palette {
    pub fn new(owner: HWND, inst: HINSTANCE, c: Colors) -> windows::core::Result<Self> {
        unsafe {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: inst,
                lpszClassName: w!("KansoPalette"),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW, w!("KansoPalette"), w!("Kanso Palette"), WS_POPUP | WS_CLIPCHILDREN,
                0, 0, 10, 10, Some(owner), None, Some(inst), None,
            )?;
            let edit = CreateWindowExW(
                WINDOW_EX_STYLE(0), w!("EDIT"), PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0, 0, 10, 10, Some(hwnd), None, Some(inst), None,
            )?;
            let v = DWMWCP_ROUND.0;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &v as *const _ as *const _, 4);
            let _ = SetWindowSubclass(edit, Some(editproc), 1, 0);
            let p = Palette {
                hwnd, edit, base: Mode::All, mode: Mode::All, items: vec![], sel: 0, top: 0, rows: ROWS, hot: None, hints: Default::default(),
                query: String::new(), links: None, open: false, place: (0, 0, 10, 10), span: None,
            };
            p.set_colors(c);
            Ok(p)
        }
    }

    pub fn set_colors(&self, c: Colors) {
        unsafe {
            let (fg, bg, line) = (crate::ui::cref(c.text), crate::ui::cref(c.panel), crate::ui::cref(c.line).0);
            let old = EDIT_COLORS.replace((fg, bg, CreateSolidBrush(bg)));
            if !old.2.is_invalid() {
                let _ = DeleteObject(old.2.into());
            }
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_BORDER_COLOR, &line as *const _ as *const _, 4);
            let _ = InvalidateRect(Some(self.hwnd), None, false);
            let _ = InvalidateRect(Some(self.edit), None, true);
        }
    }

    pub fn show(&mut self, mode: Mode, text: &str, area: Rc4, origin: (i32, i32), f: &Font) {
        self.base = mode;
        self.mode = if mode == Mode::Links { Mode::All } else { mode };
        self.sel = 0;
        self.top = 0;
        self.open = true;
        let w = (area.w - 4 * f.cw).min(96 * f.cw).max(20 * f.cw);
        let x = origin.0 + (area.w - w) / 2;
        self.place = (x, origin.1, w, f.lh);
        self.rows = ((area.h - f.lh / 2) / f.lh - 4).clamp(3, ROWS as i32) as usize;
        self.span = Some((origin.1, area.h));
        unsafe {
            self.place_edit(f);
            let t = wide(text);
            let _ = SetWindowTextW(self.edit, PCWSTR(t.as_ptr()));
            SendMessageW(self.edit, 0x00B1 , Some(WPARAM(0)), Some(LPARAM(-1)));
        }
    }

    fn place_edit(&self, f: &Font) {
        let w = self.place.2;
        unsafe {
            SendMessageW(self.edit, WM_SETFONT, Some(WPARAM(f.h.0 as usize)), Some(LPARAM(1)));
            let ex = 2 * f.cw;
            let _ = SetWindowPos(
                self.edit, None, ex, f.lh / 2 + (f.lh - f.th) / 2, w - ex - 18 * f.cw, f.th, SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    pub fn set_font(&mut self, f: &Font) {
        self.place.3 = f.lh;
        self.place_edit(f);
        let (x, y, w, _) = self.place;
        let h = height(self.items.len().min(self.rows), f.lh);
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.redraw();
    }

    pub fn reveal(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetFocus(Some(self.edit));
        }
    }

    pub fn hide(&mut self) {
        self.open = false;
        self.items = vec![];
        self.links = None;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub fn text(&self) -> String {
        let mut b = vec![0u16; unsafe { GetWindowTextLengthW(self.edit) } as usize + 1];
        let n = unsafe { GetWindowTextW(self.edit, &mut b) } as usize;
        String::from_utf16_lossy(&b[..n])
    }

    pub fn read_input(&mut self) -> bool {
        let t = self.text();
        let before = self.mode;
        self.mode = self.base;
        let old = std::mem::replace(&mut self.query, t.trim().to_string());
        if matches!(self.base, Mode::All | Mode::Open) {
            let m = match t.chars().next() {
                Some('>') => Some(Mode::Commands),
                Some('@') => Some(Mode::Tabs),
                Some('*') => Some(Mode::Bookmarks),
                Some('!') => Some(Mode::History),
                Some('#') => Some(Mode::Links),
                _ => None,
            };
            if let Some(m) = m {
                self.mode = m;
                self.query = t[1..].trim().to_string();
            }
        }
        if self.query != old || self.mode != before {
            self.sel = 0;
            self.top = 0;
        }
        self.mode == Mode::Links && before != Mode::Links
    }

    pub fn type_char(&self, c: u16) {
        unsafe {
            SendMessageW(self.edit, WM_CHAR, Some(WPARAM(c as usize)), None);
        }
    }

    pub fn refresh(&mut self, s: &Source) {
        self.items = self.build(s);
        self.hot = None;
        self.sel = self.sel.min(self.items.len().saturating_sub(1));
        self.step(Move::By(0));
        let h = height(self.items.len().min(self.rows), self.place.3);
        if let Some((top, all)) = self.span.take() {
            let y = ((all - h) / 2).min(all - height(self.rows, self.place.3)).max(0);
            self.place.1 = top + y;
        }
        let (x, y, w, _) = self.place;
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.redraw();
    }

    pub fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn step(&mut self, m: Move) {
        let Move::By(d) = m;
        let n = self.items.len() as i32;
        if n == 0 {
            return;
        }
        let page = self.rows as i32;
        let d = if d.abs() == ROWS as i32 { d.signum() * page } else { d };
        let s = self.sel as i32 + d;
        self.sel = if d.abs() == 1 { s.rem_euclid(n) } else { s.clamp(0, n - 1) } as usize;
        if self.sel < self.top {
            self.top = self.sel;
        } else if self.sel >= self.top + self.rows {
            self.top = self.sel + 1 - self.rows;
        }
        self.redraw();
    }

    pub fn wheel(&mut self, d: i32, y: i32) {
        let max = self.items.len().saturating_sub(self.rows);
        self.top = if d > 0 { self.top.saturating_sub(3) } else { (self.top + 3).min(max) };
        if !self.items.is_empty() {
            self.sel = self.sel.clamp(self.top, (self.top + self.rows).min(self.items.len()) - 1);
        }
        self.hot = self.row_at(y);
        self.redraw();
    }

    pub fn hover(&mut self, y: i32) {
        let h = self.row_at(y);
        if h != self.hot {
            self.hot = h;
            self.redraw();
        }
    }

    pub fn click_hint(&self, x: i32, y: i32) {
        let shown = self.items.len().clamp(1, self.rows) as i32;
        if y < self.place.3 * (2 + shown) {
            return;
        }
        let Some(s) = self.hints.borrow().iter().find(|h| (h.0..h.1).contains(&x)).map(|h| h.2) else { return };
        unsafe {
            let t = wide(s);
            let _ = SetWindowTextW(self.edit, PCWSTR(t.as_ptr()));
            SendMessageW(self.edit, 0x00B1 , Some(WPARAM(1)), Some(LPARAM(1)));
        }
    }

    pub fn row_at(&self, y: i32) -> Option<usize> {
        let r = y.div_euclid(self.place.3) - 2;
        let i = self.top + usize::try_from(r).ok()?;
        (r < self.rows as i32 && i < self.items.len()).then_some(i)
    }

    fn build(&self, s: &Source) -> Vec<Item> {
        let q = self.query.as_str();
        match self.mode {
            Mode::Commands => ranked(commands(s, q)),
            Mode::Tabs => ranked(tabs(s, q)),
            Mode::Bookmarks => ranked(bookmarks(s, q)),
            Mode::History => ranked(history(s, q)),
            Mode::Links => {
                let v = self.links.iter().flatten().filter_map(|l| {
                    let p = score(q, &l.text, &l.url, false)?;
                    let it = Item {
                        what: What::Link(l.index, l.url.clone()),
                        tag: if l.field { tr!("Input", "入力", "输入") } else if l.url.is_empty() { tr!("Button", "ボタン", "按钮") } else { tr!("Link", "リンク", "链接") },
                        title: l.text.clone(),
                        sub: pretty(&l.url).into(),
                    };
                    Some((p + if l.visible { 1000 } else { 0 }, it))
                });
                ranked(v.collect())
            }
            Mode::Profiles => {
                let list = s.profiles.iter().filter(|p| score(q, &p.name, "", false).is_some()).map(|p| Item {
                    what: What::Profile(p.id.clone()),
                    tag: "",
                    title: p.name.clone(),
                    sub: if p.id == s.profile { tr!("In use", "使用中", "使用中").into() } else { String::new() },
                });
                let mut v: Vec<Item> = list.collect();
                let name = if q.is_empty() {
                    Store::next_name(&s.profiles)
                } else {
                    q.to_string()
                };
                if !s.profiles.iter().any(|p| p.name == name) {
                    v.push(Item { title: trf!("Create “{name}”", "「{name}」を新しく作る", "新建“{name}”"), what: What::NewProfile(name), tag: "", sub: String::new() });
                }
                v
            }
            Mode::Themes => {
                let list = s.themes.iter().filter(|n| score(q, crate::theme::label(n), "", false).is_some());
                list.map(|n| Item {
                    what: What::Theme(n.clone()),
                    tag: "",
                    title: crate::theme::label(n).into(),
                    sub: if n == s.theme { tr!("In use", "使用中", "使用中").into() } else { String::new() },
                })
                .collect()
            }
            Mode::Fonts => {
                let list = s.fonts.iter().filter(|n| score(q, n, "", false).is_some());
                list.map(|n| Item {
                    what: What::Font(n.clone()), tag: "", title: n.clone(), sub: if n.eq_ignore_ascii_case(s.font) { tr!("In use", "使用中", "使用中").into() } else { String::new() },
                })
                .collect()
            }
            Mode::Engines => search::engines(s.own_search)
                .into_iter()
                .filter(|e| score(q, e.0, "", false).is_some())
                .map(|e| Item {
                    what: What::Engine(e.0.into(), e.1.into()), tag: "", title: e.0.into(), sub: if e.1 == s.search { tr!("In use", "使用中", "使用中").into() } else { String::new() },
                })
                .collect(),
            Mode::Startup => crate::store::Startup::ALL
                .iter()
                .filter(|v| score(q, pick(v.2), "", false).is_some())
                .map(|v| Item {
                    what: What::Startup(v.0), tag: "", title: pick(v.2).into(), sub: if v.0 == s.startup { tr!("In use", "使用中", "使用中").into() } else { String::new() },
                })
                .collect(),
            Mode::Logins => {
                let list = s.logins.iter().filter(|u| score(q, u, "", false).is_some());
                list.map(|u| Item {
                    what: What::Login(u.clone()),
                    tag: "",
                    title: if u.is_empty() { tr!("(no name)", "（名前なし）", "（无名称）").into() } else { u.clone() },
                    sub: String::new(),
                })
                .collect()
            }
            Mode::Extensions => {
                let mut v = vec![];
                for e in s.added {
                    let (popup, options) = ext::pages(&e.dir);
                    let both = popup.is_some() && options.is_some();
                    let sub = if popup.is_none() && options.is_none() { tr!("No page to open", "開く画面なし", "没有可打开的页面") } else { tr!("Added", "追加済み", "已添加") };
                    v.push(Item {
                        what: What::Ext(e.id.clone(), popup.or_else(|| options.clone())), tag: "", title: e.name.clone(), sub: sub.into(),
                    });
                    if both {
                        v.push(Item { what: What::Ext(e.id.clone(), options), tag: "", title: trf!("{} settings", "{} の設定", "{} 的设置", e.name), sub: String::new() });
                    }
                    let title = if e.pin { trf!("Unpin {}", "{} のピン留めを外す", "取消固定 {}", e.name) } else { trf!("Pin {} to the top bar", "{} を上にピン留めする", "将 {} 固定到顶部", e.name) };
                    v.push(Item { what: What::Pin(e.id.clone()), tag: "", title, sub: String::new() });
                }
                for f in s.found.iter().filter(|f| !s.added.iter().any(|e| e.id == f.id || is_ad_block(&e.id) && is_ad_block(&f.id))) {
                    let title = trf!("Add “{}”", "「{}」を追加する", "添加“{}”", f.name);
                    v.push(Item { what: What::AddExt(f.id.clone()), tag: "", title, sub: trf!("From {}", "{} から", "来自 {}", f.from) });
                }
                v.push(Item { what: What::WebStore, tag: "", title: tr!("Find in the Chrome Web Store", "Chrome ウェブストアで探す", "在 Chrome 应用商店中查找").into(), sub: String::new() });
                v.push(Item { what: What::PickExt, tag: "", title: tr!("Add from a folder", "フォルダーを選んで追加する", "选择文件夹添加").into(), sub: String::new() });
                v.retain(|i| score(q, &i.title, "", false).is_some());
                v
            }
            Mode::Downloads => {
                let list = s.downloads.iter().filter(|g| g.secret == s.secret && score(q, g.name(), "", false).is_some());
                let list = list.map(|g| Item { what: What::Got(g.path.clone()), tag: "", title: g.name().into(), sub: g.state() });
                let dir = Item { what: What::GotDir, tag: "", title: tr!("Open the downloads folder", "保存先のフォルダーを開く", "打开下载文件夹").into(), sub: String::new() };
                list.chain(std::iter::once(dir).filter(|_| q.is_empty())).collect()
            }
            Mode::Rename if q.is_empty() => vec![],
            Mode::Rename => vec![Item { what: What::Rename(q.into()), tag: "", title: trf!("Rename to “{q}”", "「{q}」にする", "改为“{q}”"), sub: String::new() }],
            Mode::BookUrl => crate::search::as_url(q)
                .map(|u| Item { title: trf!("Change link to “{u}”", "リンクを「{u}」にする", "将链接改为“{u}”"), what: What::BookUrl(u), tag: "", sub: String::new() })
                .into_iter()
                .collect(),
            Mode::ConfirmLogins => vec![
                Item { what: What::Cancel, tag: "", title: tr!("Cancel", "やめる", "取消").into(), sub: String::new() },
                Item { what: What::ClearLogins, tag: "", title: tr!("Delete all", "すべて消す", "全部删除").into(), sub: String::new() },
            ],
            Mode::ConfirmClear => vec![
                Item { what: What::Cancel, tag: "", title: tr!("Cancel", "やめる", "取消").into(), sub: String::new() },
                Item { what: What::ClearHistory, tag: "", title: tr!("Delete all", "すべて消す", "全部删除").into(), sub: trf!("{} entries", "{}件", "{} 条", s.store.history.len()) },
            ],
            Mode::All | Mode::Open => {
                let mut out = vec![];
                if q.is_empty() {
                    if self.mode == Mode::All {
                        out.extend(ranked(tabs(s, q)));
                    }
                    out.extend(ranked(history(s, q)).into_iter().take(40));
                    return out;
                }
                let search = Item {
                    what: What::Url(search::search_url(s.search, q)),
                    tag: tr!("Search", "検索", "搜索"), title: q.into(), sub: String::new(),
                };
                let go = search::as_url(q).map(|u| Item { sub: String::new(), title: u.clone(), what: What::Url(u), tag: tr!("Open", "開く", "打开") });
                let mut v = tabs(s, q);
                v.iter_mut().for_each(|x| x.0 += 30);
                if self.mode == Mode::All {
                    v.extend(commands(s, q));
                }
                let books = bookmarks(s, q);
                v.extend(history(s, q).into_iter().filter(|h| !s.store.bookmarked(url_of(&h.1))));
                v.extend(books.into_iter().map(|(p, i)| (p + 25, i)));
                let found = ranked(v);
                let first = self.mode != Mode::All;
                match go {
                    Some(g) => {
                        out.push(g);
                        if first { out.push(search); out.extend(found) } else { out.extend(found); out.push(search) }
                    }
                    None if first => { out.push(search); out.extend(found) }
                    None => { out.extend(found); out.insert(out.len().min(self.rows - 1), search) }
                }
                out
            }
        }
    }

    pub fn draw(&self, f: &Font, c: Colors) {
        paint(self.hwnd, f, c, |p, all| self.content(p, all));
    }

    fn content(&self, p: &Painter, all: Rc4) {
        let (c, cw, lh) = (p.c, p.f.cw, p.f.lh);
        p.fill(all, c.panel);
        let row = |i: i32| Rc4 { x: cw * 2, y: lh * i, w: all.w - cw * 4, h: lh };
        p.text_right(Rc4 { y: lh / 2, ..row(0) }, if matches!(self.mode, Mode::ConfirmClear | Mode::ConfirmLogins) { "" } else { self.mode.title() }, c.dim);
        p.fill(Rc4 { x: 0, y: lh * 7 / 4, w: all.w, h: 1 }, c.line);
        for (i, it) in self.items.iter().enumerate().skip(self.top).take(self.rows) {
            let mut r = row(2 + (i - self.top) as i32);
            if i == self.sel {
                p.pill(Rc4 { x: cw, w: all.w - cw * 2, ..r }, c.sel);
                p.fill(Rc4 { x: cw, y: r.y + r.h / 5, w: (cw / 3).max(2), h: r.h * 3 / 5 }, c.accent);
            } else if self.hot == Some(i) {
                p.pill(Rc4 { x: cw, w: all.w - cw * 2, ..r }, c.bar);
            }
            if !it.tag.is_empty() {
                p.text(Rc4 { w: cw * 8, ..r }, it.tag, c.dim);
                r.x += cw * 9;
                r.w -= cw * 9;
            }
            let key = matches!(it.what, What::Act(_));
            let max = if key { r.w } else { r.w * 2 / 5 };
            let used = p.text_right(Rc4 { x: r.x + r.w - max, w: max, ..r }, &it.sub, c.dim);
            p.text(Rc4 { w: r.w - used - cw * 2, ..r }, &it.title, c.text);
        }
        if self.items.len() > self.rows {
            let (n, all_h) = (self.items.len() as i32, lh * self.rows as i32);
            let h = (all_h * self.rows as i32 / n).max(lh / 2);
            let y = lh * 2 + (all_h - h) * self.top as i32 / (n - self.rows as i32);
            let w = (cw / 2).max(3);
            p.round(Rc4 { x: all.w - w - 2, y, w, h }, w, c.dim);
        }
        if self.items.is_empty() {
            let s = match (self.mode, &self.links) {
                (Mode::Links, None) => tr!("Reading links", "リンクを読み取っています", "正在读取链接"),
                (Mode::BookUrl, _) => tr!("Enter a web address", "URLを入力してください", "请输入网址"),
                _ => tr!("No matches", "一致するものがありません", "没有匹配项"),
            };
            p.text(row(2), s, c.dim);
        }
        let help = match self.mode {
            Mode::ConfirmClear | Mode::ConfirmLogins => self.mode.title(),
            Mode::Extensions => tr!("Enter open or add   Ctrl+Delete remove   Esc close", "Enter 開く・追加   Ctrl+Delete 削除   Esc 閉じる", "Enter 打开或添加   Ctrl+Delete 删除   Esc 关闭"),
            Mode::Downloads => tr!("Enter open   Ctrl+Enter show in folder   Ctrl+Delete remove from list", "Enter 開く   Ctrl+Enter フォルダーで見る   Ctrl+Delete 一覧から外す", "Enter 打开   Ctrl+Enter 在文件夹中显示   Ctrl+Delete 从列表移除"),
            Mode::Logins => tr!("Enter fill in   Esc close", "Enter 入力する   Esc 閉じる", "Enter 填入   Esc 关闭"),
            Mode::Profiles => tr!("Enter open   Type a name to create another   Esc close", "Enter 開く   別の名前で作るときは入力   Esc 閉じる", "Enter 打开   输入名称可新建   Esc 关闭"),
            Mode::Themes | Mode::Fonts => tr!("↑↓ preview   Enter apply   Esc undo", "↑↓ 試す   Enter 決める   Esc 元に戻す", "↑↓ 预览   Enter 确定   Esc 还原"),
            Mode::Engines | Mode::Startup => tr!("Enter select   Esc close", "Enter 決める   Esc 閉じる", "Enter 确定   Esc 关闭"),
            Mode::Rename | Mode::BookUrl => tr!("Enter select   Esc cancel", "Enter 決める   Esc やめる", "Enter 确定   Esc 取消"),
            Mode::Commands => tr!("Enter run   Esc close", "Enter 実行   Esc 閉じる", "Enter 执行   Esc 关闭"),
            Mode::Tabs => tr!("Enter switch   Ctrl+Delete close tab   Esc close", "Enter 切り替え   Ctrl+Delete タブを閉じる   Esc 閉じる", "Enter 切换   Ctrl+Delete 关闭标签页   Esc 关闭"),
            Mode::Bookmarks | Mode::History => tr!("Enter open   Ctrl+Enter new tab   Alt+Enter split   Ctrl+Delete delete", "Enter 開く   Ctrl+Enter 新しいタブ   Alt+Enter 分割   Ctrl+Delete 削除", "Enter 打开   Ctrl+Enter 新标签页   Alt+Enter 分屏   Ctrl+Delete 删除"),
            _ if self.query.is_empty() && self.base != Mode::Links => "",
            _ => tr!("Enter open   Ctrl+Enter new tab   Alt+Enter split   Esc close", "Enter 開く   Ctrl+Enter 新しいタブ   Alt+Enter 分割   Esc 閉じる", "Enter 打开   Ctrl+Enter 新标签页   Alt+Enter 分屏   Esc 关闭"),
        };
        let shown = self.items.len().clamp(1, self.rows) as i32;
        let mut r = Rc4 { y: lh * (2 + shown) + lh / 4, ..row(0) };
        let mut hints = self.hints.borrow_mut();
        hints.clear();
        if help.is_empty() {
            for (s, name) in [(">", tr!("Commands", "コマンド", "命令")), ("@", tr!("Tabs", "タブ", "标签页")), ("*", tr!("Bookmarks", "ブックマーク", "书签")), ("!", tr!("History", "履歴", "浏览记录")), ("#", tr!("Link", "リンク", "链接"))] {
                let t = format!("{s} {name}");
                let w = p.width(&t);
                p.text(r, &t, c.dim);
                hints.push((r.x - cw, r.x + w + cw, s));
                r.x += w + cw * 3;
                r.w = (r.w - w - cw * 3).max(0);
            }
        } else {
            p.text(r, help, c.dim);
        }
    }
}

fn height(items: usize, lh: i32) -> i32 {
    lh * (3 + items.clamp(1, ROWS) as i32) + lh / 2
}

fn url_of(i: &Item) -> &str {
    match &i.what {
        What::Url(u) | What::Book(u) | What::Hist(u) | What::Link(_, u) => u,
        _ => "",
    }
}

fn ranked(mut v: Vec<(i32, Item)>) -> Vec<Item> {
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.truncate(300);
    v.into_iter().map(|x| x.1).collect()
}

fn commands(s: &Source, q: &str) -> Vec<(i32, Item)> {
    Action::ALL
        .iter()
        .filter(|a| !matches!(a, Action::Palette | Action::Commands))
        .filter_map(|&a| {
            let p = score(q, a.label(), "", true).max(score(q, a.id(), "", true))?;
            let it = Item { what: What::Act(a), tag: tr!("Cmd", "操作", "操作"), title: a.label().into(), sub: s.keys.name(a).into() };
            Some((p, it))
        })
        .collect()
}

fn tabs(s: &Source, q: &str) -> Vec<(i32, Item)> {
    s.tabs
        .iter()
        .filter_map(|t| {
            let p = score(q, &t.title, &t.url, false)?;
            let it = Item { what: What::Tab(t.id), tag: tr!("Tabs", "タブ", "标签页"), title: t.title.clone(), sub: pretty(&t.url).into() };
            Some((if t.current { p - 1000 } else { p }, it))
        })
        .collect()
}

fn bookmarks(s: &Source, q: &str) -> Vec<(i32, Item)> {
    crate::books::pages(&s.store.bookmarks)
        .into_iter()
        .filter_map(|b| {
            let p = score(q, &b.title, &b.url, false)?;
            let title = if b.title.is_empty() { b.url.clone() } else { b.title.clone() };
            Some((p, Item { what: What::Book(b.url.clone()), tag: tr!("Mark", "ブクマ", "书签"), title, sub: pretty(&b.url).into() }))
        })
        .collect()
}

fn history(s: &Source, q: &str) -> Vec<(i32, Item)> {
    let t = now();
    let mut v: Vec<_> = s
        .store
        .history
        .iter()
        .filter_map(|(u, h)| {
            let p = score(q, &h.title, u, false)?;
            let hours = (t.saturating_sub(h.last) / 3600) as i32;
            let p = if q.is_empty() { 0 } else { p + (h.count.min(64) as f32).log2() as i32 * 6 - (hours / 24).min(30) };
            Some((p, h.last, u, h))
        })
        .collect();
    v.sort_by_key(|x| std::cmp::Reverse((x.0, x.1)));
    v.truncate(300);
    v.into_iter()
        .map(|(p, _, u, h)| {
            let title = if h.title.is_empty() { u.clone() } else { h.title.clone() };
            (p, Item { what: What::Hist(u.clone()), tag: tr!("History", "履歴", "浏览记录"), title, sub: pretty(u).into() })
        })
        .collect()
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let post = |e| crate::app::post_from(hwnd, e);
    unsafe {
        match msg {
            m if m == WM_APP + 2 => {
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                crate::app::paint_palette(hwnd);
                return LRESULT(0);
            }
            WM_CTLCOLOREDIT => {
                let (fg, bg, br) = EDIT_COLORS.get();
                let dc = HDC(wp.0 as *mut _);
                SetTextColor(dc, fg);
                SetBkColor(dc, bg);
                return LRESULT(br.0 as isize);
            }
            WM_COMMAND if (wp.0 >> 16) as u32 == EN_CHANGE => post(Ev::PaletteInput),
            WM_ACTIVATE if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE => post(Ev::PaletteBlur),
            WM_LBUTTONUP => post(Ev::PaletteClick(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32)),
            WM_MOUSEMOVE => {
                if LAST_MOUSE.replace(lp.0) != lp.0 {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut t);
                    post(Ev::PaletteHover((lp.0 >> 16) as i16 as i32));
                }
            }
            windows::Win32::UI::Controls::WM_MOUSELEAVE => post(Ev::PaletteHover(-1)),
            WM_MOUSEWHEEL => {
                let mut p = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
                let _ = ScreenToClient(hwnd, &mut p);
                post(Ev::PaletteWheel((wp.0 >> 16) as i16 as i32, p.y));
                return LRESULT(0);
            }
            WM_CLOSE => {
                post(Ev::PaletteClose);
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

extern "system" fn editproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let mods = crate::web::mods();
    let post = |e| crate::app::post_from(hwnd, e);
    match msg {
        WM_MOUSEWHEEL => unsafe {
            if let Ok(p) = GetParent(hwnd) {
                SendMessageW(p, msg, Some(wp), Some(lp));
            }
            return LRESULT(0);
        },
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let ev = match VIRTUAL_KEY(wp.0 as u16) {
                VK_UP => Some(Ev::PaletteMove(-1)),
                VK_DOWN => Some(Ev::PaletteMove(1)),
                VK_TAB if mods == 0 => Some(Ev::PaletteMove(1)),
                VK_TAB if mods == crate::keys::SHIFT => Some(Ev::PaletteMove(-1)),
                VK_PRIOR => Some(Ev::PaletteMove(-(ROWS as i32))),
                VK_NEXT => Some(Ev::PaletteMove(ROWS as i32)),
                VK_RETURN => Some(Ev::PaletteEnter(mods)),
                VK_ESCAPE => Some(Ev::PaletteClose),
                VK_DELETE if mods == CTRL => Some(Ev::PaletteDelete),
                _ => None,
            };
            if let Some(e) = ev {
                post(e);
                return LRESULT(0);
            }
            if crate::app::palette_key(hwnd, mods, wp.0 as u16) {
                return LRESULT(0);
            }
        }
        WM_CHAR => match wp.0 {
            9 | 10 | 13 | 27 => return LRESULT(0),
            0x7F => {
                unsafe { delete_word(hwnd) };
                return LRESULT(0);
            }
            8 if mods & CTRL != 0 => return LRESULT(0),
            1 => {
                unsafe { SendMessageW(hwnd, 0x00B1 , Some(WPARAM(0)), Some(LPARAM(-1))) };
                return LRESULT(0);
            }
            3 | 8 | 22 | 24 | 26 => {}
            0..=31 => return LRESULT(0),
            _ => {}
        },
        WM_SYSCHAR => return LRESULT(0),
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

pub unsafe fn delete_word(edit: HWND) {
    unsafe {
        let mut b = vec![0u16; GetWindowTextLengthW(edit) as usize + 1];
        let n = GetWindowTextW(edit, &mut b) as usize;
        let (mut a, mut e) = (0u32, 0u32);
        SendMessageW(edit, 0x00B0 , Some(WPARAM(&mut a as *mut _ as usize)), Some(LPARAM(&mut e as *mut _ as isize)));
        let mut i = (e as usize).min(n);
        let sp = |c: u16| c == 32 || c == 0x3000 || c == b'/' as u16;
        if a == e {
            while i > 0 && sp(b[i - 1]) {
                i -= 1;
            }
            while i > 0 && !sp(b[i - 1]) {
                i -= 1;
            }
        } else {
            i = a as usize;
        }
        SendMessageW(edit, 0x00B1, Some(WPARAM(i)), Some(LPARAM(e as isize)));
        SendMessageW(edit, 0x00C2 , Some(WPARAM(1)), Some(LPARAM(w!("").as_ptr() as isize)));
    }
}
