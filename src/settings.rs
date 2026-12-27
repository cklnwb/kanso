use crate::app::{Ev, post_from};
use crate::lang::{Text, pick};
use crate::layout::Rc4;
use crate::ui::{Colors, Font, Painter, cref, paint, text_width};
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const CLASS: PCWSTR = w!("KansoSettings");

pub const PAGES: [(&str, Text); 6] = [
    ("\u{E790}", ["Appearance", "見た目", "外观"]),
    ("\u{E721}", ["Startup and search", "起動と検索", "启动和搜索"]),
    ("\u{E72E}", ["Privacy and history", "安全と履歴", "安全和记录"]),
    ("\u{EA86}", ["Extensions", "拡張機能", "扩展程序"]),
    ("\u{E950}", ["Memory", "メモリ", "内存"]),
    ("\u{E712}", ["Other", "その他", "其他"]),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Id {
    Language,
    Theme,
    NewTheme,
    EditTheme,
    Font,
    FontSize,
    Size,
    Address,
    Marks,
    SideList,
    Dark,
    Browser,
    Search,
    Startup,
    AskProfile,
    WarnHttp,
    SavePasswords,
    Import,
    ClearLogins,
    ClearHistory,
    AdBlock,
    Extensions,
    Limit,
    Target,
    Suspend,
    Discard,
    KeepSite,
    FreeNow,
    AutoUpdate,
    Update,
    Setup,
    Config,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Pick(usize),
    Turn(bool),
    Step(i32),
    Press,
}

pub enum Control {
    Choice(Vec<String>, usize),
    Switch(bool),
    Step(String, bool, bool),
    Button(String),
}

pub fn retitle() {
    let h = S.with(|s| s.try_borrow().ok().and_then(|s| s.as_ref().map(|s| s.hwnd)));
    if let Some(h) = h {
        unsafe {
            let _ = SetWindowTextW(h, &HSTRING::from(title()));
        }
    }
}

fn title() -> &'static str {
    tr!("Kanso Settings", "Kanso の設定", "Kanso 设置")
}

pub struct Row {
    pub id: Id,
    pub label: String,
    pub note: String,
    pub control: Control,
    pub swatch: Vec<([u8; 3], [u8; 3])>,
}

pub fn row(id: Id, label: &str, note: &str, control: Control) -> Row {
    Row { id, label: label.into(), note: note.into(), control, swatch: vec![] }
}

pub fn next(list: &[u64], now: u64, dir: i32) -> Option<u64> {
    if dir < 0 { list.iter().rev().find(|v| **v < now) } else { list.iter().find(|v| **v > now) }.copied()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Page(usize),
    Close,
    Row(usize, Change),
}

struct Settings {
    hwnd: HWND,
    owner: HWND,
    pages: Vec<Vec<Row>>,
    page: usize,
    colors: Colors,
    font: Font,
    size: f32,
    notice: String,
    sel: usize,
    keys: bool,
    hot: Option<Spot>,
    scroll: i32,
    query: String,
    found: Vec<(usize, usize)>,
}

thread_local! {
    static S: RefCell<Option<Settings>> = const { RefCell::new(None) };
    static LAST: Cell<usize> = const { Cell::new(0) };
    static FIELD: Cell<Field> = const { Cell::new(Field { hwnd: HWND(std::ptr::null_mut()), back: COLORREF(0), text: COLORREF(0), dim: COLORREF(0), brush: HBRUSH(std::ptr::null_mut()), old: 0 }) };
}

#[derive(Clone, Copy)]
struct Field {
    hwnd: HWND,
    back: COLORREF,
    text: COLORREF,
    dim: COLORREF,
    brush: HBRUSH,
    old: isize,
}

struct Place {
    all: Rc4,
    label: Rc4,
    note: Rc4,
    spots: Vec<(Change, Rc4)>,
}

fn side(f: &Font) -> i32 {
    PAGES.iter().map(|p| text_width(f, pick(p.1))).max().unwrap_or(0) + f.lh + 7 * f.cw
}

fn head(f: &Font) -> i32 {
    f.lh * 9 / 4
}

fn foot(f: &Font) -> i32 {
    f.lh * 7 / 4
}

fn places(f: &Font, rows: &[&Row], x: i32, w: i32) -> (Vec<Place>, i32) {
    let (cw, lh) = (f.cw, f.lh);
    let pad = lh / 2;
    let h = lh * 5 / 4;
    let mut y = 0;
    let mut out = vec![];
    for r in rows.iter().copied() {
        let top = y;
        y += pad;
        let line = Rc4 { x, y, w, h: lh };
        let text = lh * if r.note.is_empty() { 1 } else { 2 };
        let mid = |bh: i32| y + (text - bh) / 2;
        let mut spots = vec![];
        let used = match &r.control {
            Control::Choice(..) => 0,
            Control::Switch(on) => {
                let sw = Rc4 { x: x + w - lh * 7 / 4, y: mid(lh * 9 / 10), w: lh * 7 / 4, h: lh * 9 / 10 };
                spots.push((Change::Turn(!on), sw));
                sw.w + text_width(f, tr!("Off", "オフ", "关")) + 2 * cw
            }
            Control::Step(v, ..) => {
                let v = (text_width(f, v) + 2 * cw).max(12 * cw);
                let more = Rc4 { x: x + w - h, y: mid(h), w: h, h };
                spots.push((Change::Step(-1), Rc4 { x: more.x - v - h, ..more }));
                spots.push((Change::Step(1), more));
                v + 2 * h
            }
            Control::Button(s) => {
                let b = (text_width(f, s) + 4 * cw).min(w / 2);
                spots.push((Change::Press, Rc4 { x: x + w - b, y: mid(h), w: b, h }));
                b
            }
        };
        let w1 = w - used - if used > 0 { 2 * cw } else { 0 };
        let label = Rc4 { w: w1, ..line };
        let note = Rc4 { y: y + lh, ..label };
        y += text;
        if let Control::Choice(v, _) = &r.control {
            y += lh / 4;
            let mut at = x;
            for (j, o) in v.iter().enumerate() {
                let b = text_width(f, o) + 3 * cw + if r.swatch.is_empty() { 0 } else { lh };
                if at > x && at + b > x + w {
                    at = x;
                    y += h + lh / 4;
                }
                spots.push((Change::Pick(j), Rc4 { x: at, y, w: b.min(w), h }));
                at += b + cw;
            }
            y += h;
        }
        y += pad;
        out.push(Place { all: Rc4 { x, y: top, w, h: y - top }, label, note, spots });
        y += 1;
    }
    (out, y)
}

impl Settings {
    fn rows(&self) -> Vec<&Row> {
        if self.query.is_empty() {
            return self.pages[self.page].iter().collect();
        }
        self.found.iter().filter_map(|(p, i)| self.pages.get(*p)?.get(*i)).collect()
    }

    fn look_for(&mut self) {
        self.found = find(&self.pages, &self.query);
    }

    fn field_rect(&self) -> Rc4 {
        let f = &self.font;
        Rc4 { x: f.cw, y: head(f), w: side(f) - 2 * f.cw, h: f.lh * 3 / 2 }
    }

    fn view(&self, all: Rc4) -> Rc4 {
        let (f, x) = (&self.font, side(&self.font) + 3 * self.font.cw);
        Rc4 { x, y: head(f), w: (all.w - x - 4 * f.cw).max(1), h: (all.h - head(f) - foot(f)).max(1) }
    }

    fn places(&self, all: Rc4) -> (Vec<Place>, i32) {
        let v = self.view(all);
        places(&self.font, &self.rows(), v.x, v.w)
    }

    fn page_rect(&self, i: usize) -> Rc4 {
        let (f, h) = (&self.font, self.font.lh * 3 / 2);
        Rc4 { x: f.cw, y: head(f) + 2 * f.lh + i as i32 * (h + f.lh / 8), w: side(f) - 2 * f.cw, h }
    }

    fn close_rect(&self, all: Rc4) -> Rc4 {
        let d = self.font.lh * 3 / 2;
        Rc4 { x: all.w - d - self.font.cw, y: (head(&self.font) - d) / 2, w: d, h: d }
    }

    fn at(&self, all: Rc4, x: i32, y: i32) -> Option<Spot> {
        if self.close_rect(all).contains(x, y) {
            return Some(Spot::Close);
        }
        if let Some(i) = (0..PAGES.len()).find(|i| self.page_rect(*i).contains(x, y)) {
            return Some(Spot::Page(i));
        }
        let v = self.view(all);
        if y < v.y || y >= v.y + v.h {
            return None;
        }
        let y = y - v.y + self.scroll;
        self.places(all).0.iter().enumerate().find_map(|(i, p)| {
            let whole = matches!(self.rows()[i].control, Control::Switch(_)) && p.all.contains(x, y);
            p.spots.iter().find(|s| whole || s.1.contains(x, y)).map(|s| Spot::Row(i, s.0))
        })
    }

    fn scroll_to(&mut self, all: Rc4, y: i32) {
        self.scroll = y.min(self.places(all).1 - self.view(all).h).max(0);
    }

    fn turn_page(&mut self, i: usize) {
        self.page = i;
        LAST.set(i);
        (self.sel, self.scroll) = (0, 0);
    }

    fn move_sel(&mut self, all: Rc4, d: i32) {
        if self.rows().is_empty() {
            return;
        }
        if self.keys {
            self.sel = (self.sel as i32 + d).clamp(0, self.rows().len() as i32 - 1) as usize;
        }
        self.keys = true;
        let (r, h) = (self.places(all).0[self.sel].all, self.view(all).h);
        let y = self.scroll.min(r.y).max(r.y + r.h - h);
        self.scroll_to(all, y);
    }

    fn key_change(&self, d: i32) -> Option<Change> {
        match &self.rows().get(self.sel)?.control {
            Control::Choice(v, now) => {
                let n = v.len() as i32;
                Some(Change::Pick((*now as i32 + if d == 0 { 1 } else { d }).rem_euclid(n.max(1)) as usize))
            }
            Control::Switch(on) => match d {
                0 => Some(Change::Turn(!on)),
                _ => Some(Change::Turn(d > 0)).filter(|_| *on != (d > 0)),
            },
            Control::Step(_, less, more) => (d < 0 && *less || d > 0 && *more).then_some(Change::Step(d)),
            Control::Button(_) => (d == 0).then_some(Change::Press),
        }
    }

    fn draw(&self, p: &Painter, all: Rc4) {
        let (c, f) = (self.colors, &self.font);
        let (cw, lh) = (f.cw, f.lh);
        let on_accent = if c.accent.iter().map(|v| *v as u32).sum::<u32>() > 420 { [0x10; 3] } else { [0xFF; 3] };
        p.fill(all, c.panel);
        let view = self.view(all);
        let (list, total) = self.places(all);
        let up = view.y - self.scroll;
        for (i, (r, a)) in self.rows().into_iter().zip(&list).enumerate() {
            let at = |q: Rc4| Rc4 { y: q.y + up, ..q };
            let whole = at(a.all);
            if whole.y + whole.h < view.y || whole.y > view.y + view.h {
                continue;
            }
            if i > 0 {
                p.fill(Rc4 { y: whole.y - 1, h: 1, ..whole }, c.sel);
            }
            if self.keys && i == self.sel {
                p.fill(Rc4 { x: whole.x - 3 * cw / 2, y: whole.y + lh / 2, w: (cw / 3).max(2), h: whole.h - lh }, c.accent);
            }
            p.text(at(a.label), &r.label, c.text);
            p.text(at(a.note), &r.note, c.dim);
            for (what, q) in &a.spots {
                let q = at(*q);
                let hot = self.hot == Some(Spot::Row(i, *what));
                match (&r.control, what) {
                    (Control::Choice(v, now), Change::Pick(j)) => {
                        let on = now == j;
                        p.pill(q, if on { c.accent } else if hot { c.line } else { c.sel });
                        let mut t = q;
                        if let Some((bg, accent)) = r.swatch.get(*j) {
                            let d = lh * 4 / 5;
                            let o = Rc4 { x: q.x + cw, y: q.y + (q.h - d) / 2, w: d, h: d };
                            p.round(o, d, if on { on_accent } else { c.dim });
                            let g = (d / 12).max(1);
                            p.round(Rc4 { x: o.x + g, y: o.y + g, w: d - 2 * g, h: d - 2 * g }, d, *bg);
                            let e = d / 2;
                            p.round(Rc4 { x: o.x + (d - e) / 2, y: o.y + (d - e) / 2, w: e, h: e }, e, *accent);
                            t = Rc4 { x: q.x + lh, w: q.w - lh, ..q };
                        }
                        p.text_center(t, &v[*j], if on { on_accent } else { c.text });
                    }
                    (Control::Switch(on), _) => {
                        p.round(q, q.h, if *on { c.accent } else if hot { c.dim } else { c.line });
                        let g = (q.h / 7).max(2);
                        let d = q.h - 2 * g;
                        p.round(Rc4 { x: if *on { q.x + q.w - g - d } else { q.x + g }, y: q.y + g, w: d, h: d }, d, if *on { on_accent } else { c.panel });
                        let t = Rc4 { x: q.x - 11 * cw, w: 10 * cw, ..q };
                        p.text_right(t, if *on { tr!("On", "オン", "开") } else { tr!("Off", "オフ", "关") }, c.dim);
                    }
                    (Control::Step(_, less, more), Change::Step(d)) => {
                        let can = if *d < 0 { *less } else { *more };
                        p.pill(q, if can && hot { c.line } else { c.sel });
                        p.glyph(q, if *d < 0 { "\u{E738}" } else { "\u{E710}" }, if can { c.text } else { c.line }, false);
                    }
                    (Control::Button(s), _) => {
                        p.pill(q, if hot { c.line } else { c.sel });
                        p.text_center(Rc4 { x: q.x + cw, w: q.w - 2 * cw, ..q }, s, c.text);
                    }
                    _ => {}
                }
            }
            if let (Control::Step(v, ..), [(_, l), (_, m)]) = (&r.control, a.spots.as_slice()) {
                p.text_center(at(Rc4 { x: l.x + l.w, w: m.x - l.x - l.w, ..*l }), v, c.text);
            }
        }
        let x = side(f);
        p.fill(Rc4 { x, y: 0, w: all.w - x, h: view.y }, c.panel);
        p.fill(Rc4 { x, y: view.y + view.h, w: all.w - x, h: foot(f) }, c.panel);
        p.fill(Rc4 { x: 0, y: 0, w: x, h: all.h }, c.bg);
        p.text(Rc4 { x: 3 * cw, y: 0, w: x - 3 * cw, h: head(f) }, tr!("Settings", "設定", "设置"), c.text);
        for (i, (mark, name)) in PAGES.iter().enumerate() {
            let r = self.page_rect(i);
            let on = i == self.page && self.query.is_empty();
            if on || self.hot == Some(Spot::Page(i)) {
                p.pill(r, if on { c.tab } else { c.bar });
            }
            p.glyph(Rc4 { x: r.x + cw, w: lh, ..r }, mark, if on { c.text } else { c.dim }, false);
            p.text(Rc4 { x: r.x + lh + 5 * cw / 2, w: r.w - lh - 5 * cw / 2, ..r }, pick(*name), c.text);
        }
        let title = if self.query.is_empty() { pick(PAGES[self.page].1) } else { tr!("Search results", "検索結果", "搜索结果") };
        p.text(Rc4 { y: 0, h: head(f), ..view }, title, c.dim);
        if list.is_empty() {
            p.text(Rc4 { h: 2 * lh, ..view }, tr!("Nothing found", "見つかりませんでした", "未找到"), c.dim);
        }
        let q = self.field_rect();
        p.pill(q, c.well);
        p.glyph(Rc4 { x: q.x + cw, w: lh, ..q }, "\u{E721}", c.dim, true);
        let q = self.close_rect(all);
        p.glyph(q, "\u{E8BB}", if self.hot == Some(Spot::Close) { c.text } else { c.dim }, true);
        let last = Rc4 { y: view.y + view.h, h: foot(f), ..view };
        if self.notice.is_empty() {
            p.text(last, tr!("↑↓ item   ←→ change   Tab next section   Esc close", "↑↓ 項目   ←→ 変える   Tab 次の分類   Esc 閉じる", "↑↓ 项目   ←→ 更改   Tab 下一分类   Esc 关闭"), c.dim);
        } else {
            p.text(last, &self.notice, c.accent);
        }
        if total > view.h {
            let h = (view.h * view.h / total).max(lh);
            let y = view.y + (view.h - h) * self.scroll / (total - view.h);
            let w = (cw / 2).max(3);
            p.round(Rc4 { x: all.w - w - cw / 2, y, w, h }, w, c.dim);
        }
    }

    fn arrange(&self) {
        let f = &self.font;
        let w = side(f) + 104 * f.cw;
        let inner = w - side(f) - 7 * f.cw;
        let tall = self.pages.iter().map(|p| places(f, &p.iter().collect::<Vec<_>>(), 0, inner).1).max().unwrap_or(0);
        let h = head(f) + foot(f) + tall;
        unsafe {
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(self.owner, MONITOR_DEFAULTTONEAREST), &mut mi);
            let m = mi.rcWork;
            let mut o = RECT::default();
            let _ = GetWindowRect(self.owner, &mut o);
            let (w, h) = (w.min(m.right - m.left), h.min((m.bottom - m.top) * 9 / 10));
            let x = ((o.left + o.right - w) / 2).min(m.right - w).max(m.left);
            let y = ((o.top + o.bottom - h) / 2).min(m.bottom - h).max(m.top);
            let _ = SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            let (q, e) = (self.field_rect(), FIELD.get().hwnd);
            let _ = SetWindowPos(e, None, q.x + f.cw + f.lh + f.cw / 2, q.y + (q.h - f.th) / 2, q.w - f.lh - 5 * f.cw / 2, f.th, SWP_NOZORDER | SWP_NOACTIVATE);
            let line = cref(self.colors.line).0;
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_BORDER_COLOR, &line as *const _ as *const _, 4);
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
}

fn find(pages: &[Vec<Row>], query: &str) -> Vec<(usize, usize)> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    let mut out = vec![];
    for (p, page) in pages.iter().enumerate() {
        for (i, r) in page.iter().enumerate() {
            let mut t = format!("{} {} {}", pick(PAGES[p].1), r.label, r.note);
            if let Control::Choice(v, _) = &r.control {
                t.extend(v.iter().flat_map(|s| [" ", s]));
            }
            let t = t.to_lowercase();
            if words.iter().all(|w| t.contains(w)) {
                out.push((p, i));
            }
        }
    }
    out
}

fn typed(e: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetWindowTextW(e, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n]).trim().into()
}

fn color_field(c: Colors) {
    let old = FIELD.get();
    unsafe {
        let _ = DeleteObject(old.brush.into());
        FIELD.set(Field { back: cref(c.well), text: cref(c.text), dim: cref(c.dim), brush: CreateSolidBrush(cref(c.well)), ..old });
    }
}

unsafe extern "system" fn field_proc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let f = FIELD.get();
        let old = std::mem::transmute::<isize, WNDPROC>(f.old);
        let r = CallWindowProcW(old, hwnd, m, wp, lp);
        if m == WM_PAINT && GetWindowTextLengthW(hwnd) == 0 {
            let _ = HideCaret(Some(hwnd));
            let dc = GetDC(Some(hwnd));
            let font = HGDIOBJ(SendMessageW(hwnd, WM_GETFONT, None, None).0 as *mut _);
            let was = SelectObject(dc, font);
            SetTextColor(dc, f.dim);
            SetBkMode(dc, TRANSPARENT);
            let t: Vec<u16> = tr!("Search settings", "設定を検索", "搜索设置").encode_utf16().collect();
            let _ = TextOutW(dc, 1, 0, &t);
            SelectObject(dc, was);
            ReleaseDC(Some(hwnd), dc);
            let _ = ShowCaret(Some(hwnd));
        }
        r
    }
}

pub fn key(m: &MSG) -> bool {
    let e = FIELD.get().hwnd;
    if m.message != WM_KEYDOWN || e.is_invalid() || m.hwnd != e {
        return false;
    }
    let (empty, keys) = (typed(e).is_empty(), S.with_borrow(|s| s.as_ref().is_some_and(|s| s.keys)));
    unsafe {
        let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
        let top = match VIRTUAL_KEY(m.wParam.0 as u16) {
            VK_ESCAPE if !empty => {
                let _ = SetWindowTextW(e, w!(""));
                return true;
            }
            VK_ESCAPE | VK_TAB | VK_NEXT | VK_PRIOR | VK_UP | VK_DOWN | VK_RETURN => true,
            VK_LEFT | VK_RIGHT => !ctrl && (empty || keys),
            VK_SPACE => empty || keys,
            VK_W | VK_OEM_COMMA => ctrl,
            _ => false,
        };
        if top && let Ok(h) = GetParent(e) {
            let _ = PostMessageW(Some(h), WM_KEYDOWN, m.wParam, m.lParam);
        }
        top
    }
}

pub fn window(owner: HWND) -> Option<HWND> {
    S.with(|s| s.try_borrow().ok()?.as_ref().filter(|s| s.owner == owner).map(|s| s.hwnd))
}

pub fn font_size() -> Option<f32> {
    S.with(|s| s.try_borrow().ok()?.as_ref().map(|s| s.size))
}

pub fn open(owner: HWND, pages: Vec<Vec<Row>>, colors: Colors, font: Font, size: f32) {
    close();
    unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: inst.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let Ok(hwnd) = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, &HSTRING::from(tr!("Kanso Settings", "Kanso の設定", "Kanso 设置")), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 10, 10, Some(owner), None, Some(inst.into()), None)
        else {
            return;
        };
        let v = DWMWCP_ROUND.0;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &v as *const _ as *const _, 4);
        let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        let Ok(e) = CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), None, style, 0, 0, 10, 10, Some(hwnd), None, Some(inst.into()), None) else {
            let _ = DestroyWindow(hwnd);
            return;
        };
        SendMessageW(e, WM_SETFONT, Some(WPARAM(font.h.0 as usize)), None);
        SendMessageW(e, 0x00C5, Some(WPARAM(100)), None);
        let old = GetWindowLongPtrW(e, GWLP_WNDPROC);
        FIELD.set(Field { hwnd: e, old, ..FIELD.get() });
        color_field(colors);
        SetWindowLongPtrW(e, GWLP_WNDPROC, field_proc as *const () as isize);
        let s = Settings {
            hwnd, owner, pages, page: LAST.get(), colors, font, size, notice: String::new(), sel: 0, keys: false, hot: None, scroll: 0, query: String::new(), found: vec![],
        };
        s.arrange();
        S.set(Some(s));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(Some(e));
    }
}

pub fn update(pages: Vec<Vec<Row>>, colors: Colors, font: Font, notice: String) {
    S.with(|c| {
        let Ok(mut c) = c.try_borrow_mut() else { return };
        let Some(s) = c.as_mut() else { return };
        let moved = (s.font.cw, s.font.lh) != (font.cw, font.lh) || s.colors.line != colors.line;
        (s.pages, s.colors, s.font, s.notice) = (pages, colors, font, notice);
        color_field(colors);
        s.look_for();
        unsafe {
            let e = FIELD.get().hwnd;
            SendMessageW(e, WM_SETFONT, Some(WPARAM(s.font.h.0 as usize)), None);
            let _ = InvalidateRect(Some(e), None, true);
        }
        s.sel = s.sel.min(s.rows().len().saturating_sub(1));
        if moved {
            s.arrange();
        }
        s.scroll_to(client(s.hwnd), s.scroll);
        unsafe {
            let _ = InvalidateRect(Some(s.hwnd), None, false);
        }
    });
}

pub fn close() {
    if let Some(s) = S.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.take())) {
        unsafe {
            let _ = DestroyWindow(s.hwnd);
        }
    }
}

fn client(hwnd: HWND) -> Rc4 {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
    }
    Rc4 { x: 0, y: 0, w: r.right, h: r.bottom }
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_CTLCOLOREDIT {
            let f = FIELD.get();
            let dc = HDC(wp.0 as *mut _);
            SetTextColor(dc, f.text);
            SetBkColor(dc, f.back);
            return LRESULT(f.brush.0 as isize);
        }
        if m == WM_SETFOCUS && !FIELD.get().hwnd.is_invalid() {
            let _ = SetFocus(Some(FIELD.get().hwnd));
            return LRESULT(0);
        }
        let mut send = None;
        let mut empty = false;
        let known = S.with(|c| {
            let Ok(mut c) = c.try_borrow_mut() else { return false };
            let Some(s) = c.as_mut().filter(|s| s.hwnd == hwnd) else { return false };
            let all = client(hwnd);
            let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
            match m {
                WM_PAINT => {
                    paint(hwnd, &s.font, s.colors, |p, all| s.draw(p, all));
                    return true;
                }
                WM_ERASEBKGND => return true,
                WM_COMMAND if (wp.0 >> 16) as u32 == EN_CHANGE => {
                    let e = FIELD.get().hwnd;
                    s.query = typed(e);
                    s.look_for();
                    (s.sel, s.scroll, s.keys, s.hot) = (0, 0, false, None);
                    let _ = InvalidateRect(Some(e), None, true);
                }
                WM_MOUSEMOVE | WM_MOUSELEAVE => {
                    let hot = if m == WM_MOUSEMOVE { s.at(all, x, y) } else { None };
                    if m == WM_MOUSEMOVE {
                        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        let _ = TrackMouseEvent(&mut t);
                    }
                    if std::mem::replace(&mut s.hot, hot) == hot {
                        return true;
                    }
                }
                WM_LBUTTONUP => match s.at(all, x, y) {
                    Some(Spot::Close) => send = Some(Ev::SettingsClose),
                    Some(Spot::Page(i)) => {
                        s.keys = false;
                        empty = !s.query.is_empty();
                        s.query.clear();
                        s.turn_page(i);
                    }
                    Some(Spot::Row(i, ch)) => {
                        (s.sel, s.keys) = (i, false);
                        send = Some(Ev::Setting(s.rows()[i].id, ch));
                    }
                    None => {}
                },
                WM_MOUSEWHEEL => {
                    let d = (wp.0 >> 16) as i16 as i32;
                    s.scroll_to(all, s.scroll - d * s.font.lh * 3 / 120);
                    s.hot = None;
                }
                WM_KEYDOWN => {
                    let (ctrl, shift) = (GetKeyState(VK_CONTROL.0 as i32) < 0, GetKeyState(VK_SHIFT.0 as i32) < 0);
                    let n = PAGES.len();
                    let mut change = |s: &Settings, d| send = s.key_change(d).map(|ch| Ev::Setting(s.rows()[s.sel].id, ch));
                    match VIRTUAL_KEY(wp.0 as u16) {
                        VK_ESCAPE => send = Some(Ev::SettingsClose),
                        VK_W | VK_OEM_COMMA if ctrl => send = Some(Ev::SettingsClose),
                        VK_TAB | VK_NEXT | VK_PRIOR => {
                            let back = wp.0 as u16 == VK_PRIOR.0 || wp.0 as u16 == VK_TAB.0 && shift;
                            empty = !s.query.is_empty();
                            s.query.clear();
                            s.turn_page((s.page + if back { n - 1 } else { 1 }) % n);
                        }
                        VK_UP => s.move_sel(all, -1),
                        VK_DOWN => s.move_sel(all, 1),
                        k @ (VK_LEFT | VK_RIGHT | VK_RETURN | VK_SPACE) => {
                            if s.keys {
                                change(s, match k { VK_LEFT => -1, VK_RIGHT => 1, _ => 0 });
                            } else {
                                s.move_sel(all, 0);
                            }
                        }
                        _ => return false,
                    }
                }
                WM_CLOSE => send = Some(Ev::SettingsClose),
                _ => return false,
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            true
        });
        if empty {
            let _ = SetWindowTextW(FIELD.get().hwnd, w!(""));
        }
        if let Some(e) = send {
            post_from(hwnd, e);
        }
        if m == WM_DESTROY {
            FIELD.set(Field { hwnd: HWND::default(), ..FIELD.get() });
            let _old = S.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.take_if(|s| s.hwnd == hwnd)));
        }
        if known { LRESULT((m == WM_ERASEBKGND) as isize) } else { DefWindowProcW(hwnd, m, wp, lp) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps() {
        let v = [0, 100, 200];
        assert_eq!((next(&v, 100, -1), next(&v, 100, 1)), (Some(0), Some(200)));
        assert_eq!((next(&v, 150, -1), next(&v, 150, 1)), (Some(100), Some(200)));
        assert_eq!((next(&v, 0, -1), next(&v, 200, 1)), (None, None));
    }

    #[test]
    fn finds_by_any_word() {
        let b = |id, l: &str, n: &str| row(id, l, n, Control::Button(String::new()));
        let pages = [vec![b(Id::Theme, "Theme", ""), b(Id::Font, "Font", "Typeface")], vec![row(Id::Search, "Search engine", "", Control::Choice(vec!["Google".into()], 0))]];
        assert_eq!(find(&pages, "TYPE font"), [(0, 1)]);
        assert_eq!(find(&pages, "goog"), [(1, 0)]);
        assert_eq!(find(&pages, "appearance").len(), 2);
        assert!(find(&pages, "zzz").is_empty());
    }

    #[test]
    fn rows_do_not_overlap() {
        let f = Font::new(&crate::store::Theme::default(), 96);
        let names = |n: usize| (0..n).map(|i| format!("選択肢{i}")).collect();
        let rows = [
            row(Id::Theme, "a", "", Control::Choice(names(20), 0)),
            row(Id::Dark, "b", "説明", Control::Switch(true)),
            row(Id::Limit, "c", "説明", Control::Step("300 MB".into(), true, true)),
            row(Id::Import, "d", "", Control::Button("選ぶ".into())),
        ];
        let (v, h) = places(&f, &rows.iter().collect::<Vec<_>>(), 10, 400);
        let mut y = 0;
        for p in &v {
            assert!(p.all.y >= y);
            y = p.all.y + p.all.h;
            for (_, s) in &p.spots {
                assert!(s.x >= 10 && s.x + s.w <= 410 && s.y >= p.all.y && s.y + s.h <= y, "{s:?}");
            }
        }
        assert!(v[0].spots.last().unwrap().1.y > v[0].spots[0].1.y && h >= y);
    }
}
