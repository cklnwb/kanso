use crate::app::{Ev, post_from};
use crate::books::{self, Bookmark};
use crate::layout::Rc4;
use crate::popup::{self, client};
use crate::search;
use crate::ui::{Colors, Font, Icon, Painter, cref, paint, text_width, wide};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const CLASS: PCWSTR = w!("KansoShelf");
const KEEP: usize = 50;

type Path = Vec<usize>;
pub type Pictures = HashMap<String, Rc<Icon>>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cmd {
    New,
    Sort,
    Import,
    Open,
    Delete,
    Gather,
    Undo,
    Name,
    Link,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Folder(usize),
    Row(usize),
    Space,
    Button(Cmd),
}

#[derive(Clone, Debug, PartialEq)]
enum Goal {
    Into(Path),
    At(usize),
}

struct Grab {
    from: (i32, i32),
    row: usize,
    moved: bool,
    fresh: bool,
    to: Option<Goal>,
}

struct Shelf {
    hwnd: HWND,
    owner: HWND,
    list: Vec<Bookmark>,
    rev: u32,
    icons: Pictures,
    colors: Colors,
    font: Font,
    at: Path,
    sel: Vec<Path>,
    last: usize,
    query: String,
    scroll: i32,
    side_scroll: i32,
    hot: Option<Spot>,
    grab: Option<Grab>,
    click: Option<(Path, u32)>,
    old: Vec<Vec<Bookmark>>,
    text: (String, String),
    notice: String,
    dirty: bool,
}

#[derive(Clone, Copy, Default)]
struct Edits {
    find: HWND,
    name: HWND,
    link: HWND,
    proc: isize,
    brush: HBRUSH,
    well: COLORREF,
    ink: COLORREF,
    dim: COLORREF,
}

thread_local! {
    static S: RefCell<Option<Shelf>> = const { RefCell::new(None) };
    static E: Cell<Option<Edits>> = const { Cell::new(None) };
}

fn edits() -> Edits {
    E.get().unwrap_or_default()
}

fn label(c: Cmd) -> &'static str {
    match c {
        Cmd::New => tr!("New folder", "新しいフォルダー", "新建文件夹"),
        Cmd::Sort => tr!("Sort by name", "名前順に並べる", "按名称排序"),
        Cmd::Import => tr!("Import…", "インポート…", "导入…"),
        Cmd::Open => tr!("Open in new tab", "新しいタブで開く", "在新标签页中打开"),
        Cmd::Delete => tr!("Delete", "削除", "删除"),
        Cmd::Gather => tr!("Move into a new folder", "新しいフォルダーにまとめる", "放入新文件夹"),
        Cmd::Undo => tr!("Undo (Ctrl+Z)", "元に戻す（Ctrl+Z）", "撤销（Ctrl+Z）"),
        Cmd::Name => tr!("Rename", "名前を変える", "重命名"),
        Cmd::Link => tr!("Edit link", "リンクを編集", "编辑链接"),
    }
}

fn root() -> &'static str {
    tr!("Bookmarks", "ブックマーク", "书签")
}

fn find(list: &[Bookmark], query: &str) -> Vec<Path> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    let mut out = vec![];
    books::paths(list, &[], &|b| { let t = format!("{} {}", b.title, b.url).to_lowercase(); words.iter().all(|w| t.contains(w)) }, &mut out);
    out
}

fn sort(v: &mut [Bookmark]) {
    v.sort_by_cached_key(|b| (b.children.is_none(), b.name().to_lowercase()));
}

fn text_of(e: HWND) -> String {
    unsafe {
        let mut b = vec![0u16; GetWindowTextLengthW(e) as usize + 1];
        let n = GetWindowTextW(e, &mut b) as usize;
        String::from_utf16_lossy(&b[..n]).trim().into()
    }
}

fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

impl Shelf {
    fn side(&self) -> i32 {
        38 * self.font.cw
    }

    fn head(&self) -> i32 {
        self.font.lh * 9 / 4
    }

    fn row_h(&self) -> i32 {
        self.font.lh * 3 / 2
    }

    fn panel(&self, all: Rc4) -> Rc4 {
        let (f, x) = (&self.font, self.side());
        let h = f.lh * 4;
        Rc4 { x: x + 2 * f.cw, y: all.h - f.lh * 7 / 4 - h, w: (all.w - x - 4 * f.cw).max(1), h }
    }

    fn view(&self, all: Rc4) -> Rc4 {
        let p = self.panel(all);
        Rc4 { y: self.head(), h: (p.y - self.head() - self.font.lh / 2).max(1), ..p }
    }

    fn tree(&self, all: Rc4) -> Rc4 {
        let y = self.head() + 2 * self.font.lh;
        Rc4 { x: self.font.cw, y, w: self.side() - 2 * self.font.cw, h: (all.h - y - self.font.lh / 2).max(1) }
    }

    fn find_rect(&self) -> Rc4 {
        Rc4 { x: self.font.cw, y: self.head(), w: self.side() - 2 * self.font.cw, h: self.row_h() }
    }

    fn field(&self, all: Rc4, i: i32) -> Rc4 {
        let (f, p) = (&self.font, self.panel(all));
        let names = [tr!("Name", "名前", "名称"), tr!("Link", "リンク", "链接")];
        let x = names.iter().map(|s| text_width(f, s)).max().unwrap_or(0) + 2 * f.cw;
        let right = [Cmd::Open, Cmd::Delete].iter().map(|c| self.wide(*c)).max().unwrap_or(0) + 2 * f.cw;
        Rc4 { x: p.x + x, y: p.y + f.lh / 3 + i * (self.row_h() + f.lh / 4), w: (p.w - x - right).max(1), h: self.row_h() }
    }

    fn wide(&self, c: Cmd) -> i32 {
        text_width(&self.font, label(c)) + 3 * self.font.cw
    }

    fn buttons(&self, all: Rc4) -> Vec<(Cmd, Rc4)> {
        let (f, p, h) = (&self.font, self.panel(all), self.font.lh * 5 / 4);
        let mut v = vec![];
        let mut x = p.x + p.w;
        for c in [Cmd::New, Cmd::Sort, Cmd::Import] {
            let w = self.wide(c);
            x -= w;
            v.push((c, Rc4 { x, y: (self.head() - h) / 2, w, h }));
            x -= f.cw;
        }
        let one = match self.sel.as_slice() {
            [] => None,
            [s] => books::peek(&self.list, s).map(|b| b.children.is_none()),
            _ => Some(false),
        };
        let list: &[Cmd] = match (self.sel.len(), one) {
            (0, _) => &[],
            (1, Some(true)) => &[Cmd::Open, Cmd::Delete],
            (1, _) => &[Cmd::Delete],
            _ => &[Cmd::Gather, Cmd::Delete],
        };
        for (i, c) in list.iter().enumerate() {
            let (w, q) = (self.wide(*c), self.field(all, i as i32));
            v.push((*c, Rc4 { x: p.x + p.w - w, w, ..q }));
        }
        if !self.old.is_empty() {
            let w = self.wide(Cmd::Undo);
            v.push((Cmd::Undo, Rc4 { x: p.x + p.w - w, y: p.y + p.h + (f.lh * 7 / 4 - h) / 2, w, h }));
        }
        v
    }

    fn folders(&self) -> Vec<Path> {
        let mut v = vec![vec![]];
        books::paths(&self.list, &[], &|b| b.children.is_some(), &mut v);
        v
    }

    fn rows(&self) -> Vec<Path> {
        if !self.query.is_empty() {
            return find(&self.list, &self.query);
        }
        (0..books::kids(&self.list, &self.at).len()).map(|i| [&self.at[..], &[i]].concat()).collect()
    }

    fn hit(&self, all: Rc4, x: i32, y: i32) -> Option<Spot> {
        if let Some(b) = self.buttons(all).into_iter().find(|b| b.1.contains(x, y)) {
            return Some(Spot::Button(b.0));
        }
        let (t, v) = (self.tree(all), self.view(all));
        if t.contains(x, y) {
            let i = ((y - t.y + self.side_scroll) / self.row_h()) as usize;
            return (i < self.folders().len()).then_some(Spot::Folder(i));
        }
        v.contains(x, y).then(|| {
            let i = ((y - v.y + self.scroll) / self.row_h()) as usize;
            if i < self.rows().len() { Spot::Row(i) } else { Spot::Space }
        })
    }

    fn goal(&self, all: Rc4, x: i32, y: i32) -> Option<Goal> {
        let g = match self.hit(all, x, y)? {
            Spot::Folder(i) => Goal::Into(self.folders().get(i)?.clone()),
            Spot::Row(i) => {
                let v = self.view(all);
                let part = (y - v.y + self.scroll) % self.row_h() * 4 / self.row_h();
                let path = self.rows().get(i)?.clone();
                let folder = books::peek(&self.list, &path)?.children.is_some();
                match (folder, self.query.is_empty()) {
                    (true, true) if (1..3).contains(&part) => Goal::Into(path),
                    (true, false) => Goal::Into(path),
                    (_, true) => Goal::At(i + (part >= 2) as usize),
                    _ => return None,
                }
            }
            Spot::Space if self.query.is_empty() => Goal::At(self.rows().len()),
            _ => return None,
        };
        let to = if let Goal::Into(p) = &g { p } else { &self.at };
        (!self.sel.iter().any(|s| to.starts_with(s))).then_some(g)
    }

    fn scroll_to(&mut self, all: Rc4, y: i32) {
        self.scroll = y.min(self.rows().len() as i32 * self.row_h() - self.view(all).h).max(0);
    }

    fn scroll_side(&mut self, all: Rc4, y: i32) {
        self.side_scroll = y.min(self.folders().len() as i32 * self.row_h() - self.tree(all).h).max(0);
    }

    fn show(&mut self, all: Rc4, i: usize) {
        let (y, h) = (i as i32 * self.row_h(), self.view(all).h);
        self.scroll_to(all, self.scroll.min(y).max(y + self.row_h() - h));
    }

    fn change(&mut self, f: impl FnOnce(&mut Vec<Bookmark>) -> Option<Vec<Path>>) -> bool {
        let before = self.list.clone();
        let mut at = std::mem::take(&mut self.at);
        let new = books::follow(&mut self.list, &mut at, f);
        self.at = at;
        let Some(new) = new else {
            self.list = before;
            return false;
        };
        if self.list == before {
            return false;
        }
        self.sel = new;
        self.old.push(before);
        if self.old.len() > KEEP {
            self.old.remove(0);
        }
        self.dirty = true;
        true
    }

    fn commit(&mut self) {
        let [path] = self.sel.as_slice() else { return };
        let (path, e) = (path.clone(), edits());
        let Some(b) = books::peek(&self.list, &path) else { return };
        let folder = b.children.is_some();
        let (name, link) = (text_of(e.name), if folder { String::new() } else { text_of(e.link) });
        let same = (name == self.text.0, link == self.text.1);
        if same == (true, true) {
            return;
        }
        let url = if same.1 { None } else { search::as_url(&link) };
        if !same.1 && url.is_none() {
            self.notice = tr!("The link was not changed, because it is not a web address", "URLとして読めないので、リンクは変えていません", "无法识别为网址，链接未更改").into();
        }
        let title = Some(name).filter(|n| !same.0 && !(folder && n.is_empty()));
        self.change(|list| {
            let b = books::get(list, &path)?;
            if let Some(t) = title {
                b.title = t;
            }
            if let Some(u) = url {
                b.url = u;
            }
            Some(vec![path])
        });
        self.fill();
    }

    fn fill(&mut self) {
        let e = edits();
        let one = match self.sel.as_slice() {
            [p] => books::peek(&self.list, p),
            _ => None,
        };
        let (name, link) = (one.is_some(), one.is_some_and(|b| b.children.is_none()));
        self.text = one.map_or_else(Default::default, |b| (b.title.trim().into(), b.url.trim().into()));
        let all = client(self.hwnd);
        unsafe {
            let had = GetFocus();
            if had == e.name && !name || had == e.link && !link {
                let _ = SetFocus(Some(self.hwnd));
            }
            for (i, (h, on, t)) in [(e.name, name, &self.text.0), (e.link, link, &self.text.1)].into_iter().enumerate() {
                let r = self.field(all, i as i32);
                let f = &self.font;
                if text_of(h) != *t {
                    let _ = SetWindowTextW(h, &HSTRING::from(t.as_str()));
                }
                let _ = SetWindowPos(h, None, r.x + f.cw, r.y + (r.h - f.th) / 2, r.w - 2 * f.cw, f.th, SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = ShowWindow(h, if on { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }

    fn pick(&mut self, sel: Vec<Path>) {
        self.sel = sel;
        self.fill();
    }

    fn go(&mut self, all: Rc4, at: Path) {
        (self.at, self.scroll, self.last) = (at, 0, 0);
        self.query.clear();
        self.pick(vec![]);
        if let Some(i) = self.folders().iter().position(|p| *p == self.at) {
            let (y, h) = (i as i32 * self.row_h(), self.tree(all).h);
            self.scroll_side(all, self.side_scroll.min(y).max(y + self.row_h() - h));
        }
    }

    fn edit(&self, link: bool) {
        let e = edits();
        let h = if link { e.link } else { e.name };
        unsafe {
            let _ = SetFocus(Some(h));
            SendMessageW(h, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
        }
    }

    fn move_sel(&mut self, all: Rc4, d: i32, more: bool) {
        let rows = self.rows();
        if rows.is_empty() {
            return;
        }
        let n = rows.len() as i32;
        let i = if self.sel.is_empty() { if d < 0 { n - 1 } else { 0 } } else { (self.last as i32 + d).clamp(0, n - 1) } as usize;
        self.last = i;
        if !more {
            self.sel.clear();
        }
        if !self.sel.contains(&rows[i]) {
            self.sel.push(rows[i].clone());
        }
        self.fill();
        self.show(all, i);
    }

    fn drop_on(&mut self, g: Goal) {
        let sel = self.sel.clone();
        match g {
            Goal::At(i) => {
                let at = self.at.clone();
                self.change(|l| books::relocate(l, &sel, &at, i));
            }
            Goal::Into(p) => {
                let name = books::peek(&self.list, &p).map_or(root(), |b| b.name()).to_string();
                if self.change(|l| books::relocate(l, &sel, &p, usize::MAX)) {
                    self.sel.clear();
                    self.notice = trf!("Moved to “{name}”", "「{name}」に移しました", "已移到“{name}”");
                }
            }
        }
        self.fill();
    }

    fn shift(&mut self, all: Rc4, d: i32) {
        let k = self.at.len();
        if !self.query.is_empty() || self.sel.iter().any(|s| s.len() != k + 1 || !s.starts_with(&self.at)) {
            return;
        }
        let ids = self.sel.iter().map(|s| s[k]);
        let (Some(a), Some(b)) = (ids.clone().min(), ids.max()) else { return };
        if d < 0 && a == 0 || d > 0 && b + 1 >= self.rows().len() {
            return;
        }
        self.drop_on(Goal::At(if d < 0 { a - 1 } else { b + 2 }));
        if let Some(i) = self.sel.iter().map(|s| s[k]).min() {
            self.last = i;
            self.show(all, i);
        }
    }

    fn run(&mut self, all: Rc4, c: Cmd) -> Option<Ev> {
        self.notice.clear();
        let at = self.at.clone();
        match c {
            Cmd::New => {
                let b = Bookmark::folder(label(Cmd::New), vec![]);
                self.query.clear();
                self.change(|l| Some(vec![books::insert(l, &at, usize::MAX, b)?]));
                self.fill();
                self.last = self.rows().len().saturating_sub(1);
                self.show(all, self.last);
                self.edit(false);
            }
            Cmd::Sort => {
                if self.change(|l| {
                    if at.is_empty() { sort(l) } else { sort(books::get(l, &at)?.children.as_mut()?) }
                    Some(vec![])
                }) {
                    self.notice = tr!("Sorted by name, folders first", "名前順に並べました（フォルダーが先）", "已按名称排序（文件夹在前）").into();
                }
                self.fill();
            }
            Cmd::Import => return Some(Ev::BookPick),
            Cmd::Open => {
                let [p] = self.sel.as_slice() else { return None };
                let b = books::peek(&self.list, p)?;
                if b.children.is_none() {
                    return Some(Ev::ShelfOpen(b.url.clone()));
                }
                let p = p.clone();
                self.go(all, p);
            }
            Cmd::Delete => {
                let all = books::tops(&self.sel);
                let n = all.len();
                if n > 0 && self.change(|l| { all.iter().rev().for_each(|p| { books::remove(l, p); }); Some(vec![]) }) {
                    self.notice = trf!("Deleted: {n}", "{n} 件を削除しました", "已删除 {n} 项");
                }
                self.fill();
            }
            Cmd::Gather => {
                let sel = self.sel.clone();
                let ok = self.change(|l| Some(vec![books::gather(l, &sel, label(Cmd::New))?]));
                self.fill();
                if ok {
                    self.edit(false);
                }
            }
            Cmd::Undo => {
                if let Some(l) = self.old.pop() {
                    self.list = l;
                    self.dirty = true;
                    if !self.at.is_empty() && books::peek(&self.list, &self.at).is_none_or(|b| b.children.is_none()) {
                        self.at.clear();
                    }
                    self.pick(vec![]);
                    self.notice = tr!("Undone", "元に戻しました", "已撤销").into();
                }
            }
            Cmd::Name => self.edit(false),
            Cmd::Link => self.edit(true),
        }
        self.scroll_to(all, self.scroll);
        self.scroll_side(all, self.side_scroll);
        None
    }

    fn press(&mut self, i: usize, x: i32, y: i32) {
        let rows = self.rows();
        let path = rows[i].clone();
        let had = self.sel.contains(&path);
        let mut fresh = true;
        let sel = if down(VK_SHIFT) && !self.sel.is_empty() {
            let (a, b) = (self.last.min(i), self.last.min(rows.len() - 1).max(i));
            rows[a..=b].to_vec()
        } else if down(VK_CONTROL) {
            self.last = i;
            let mut v = self.sel.clone();
            if had { v.retain(|p| *p != path) } else { v.push(path) }
            v
        } else {
            self.last = i;
            fresh = !had;
            if had { self.sel.clone() } else { vec![path] }
        };
        self.pick(sel);
        self.grab = Some(Grab { from: (x, y), row: i, moved: false, fresh, to: None });
    }

    fn release(&mut self, all: Rc4) -> Option<Ev> {
        let g = self.grab.take()?;
        if g.moved {
            if let Some(to) = g.to {
                self.notice.clear();
                self.drop_on(to);
            }
            return None;
        }
        let path = self.rows().get(g.row)?.clone();
        if !g.fresh {
            self.pick(vec![path.clone()]);
        }
        let now = unsafe { GetMessageTime() } as u32;
        let twice = self.click.take().is_some_and(|(p, t)| p == path && now.wrapping_sub(t) <= unsafe { GetDoubleClickTime() });
        if twice && self.sel == [path.clone()] {
            return self.run(all, Cmd::Open);
        }
        self.click = Some((path, now));
        None
    }

    fn drag(&mut self, all: Rc4, x: i32, y: i32) {
        let near = self.font.lh / 3;
        let Some(g) = &mut self.grab else { return };
        g.moved |= (x - g.from.0).abs().max((y - g.from.1).abs()) >= near;
        if !g.moved || self.sel.is_empty() {
            return;
        }
        let v = self.view(all);
        if x >= v.x && y < v.y {
            self.scroll_to(all, self.scroll - self.row_h());
        } else if x >= v.x && y >= v.y + v.h {
            self.scroll_to(all, self.scroll + self.row_h());
        }
        let to = self.goal(all, x, y);
        if let Some(g) = &mut self.grab {
            g.to = to;
        }
    }

    fn draw(&self, p: &Painter, all: Rc4) {
        let (c, f) = (self.colors, &self.font);
        let (cw, lh, rh) = (f.cw, f.lh, self.row_h());
        p.fill(all, c.panel);
        let to = self.grab.as_ref().filter(|g| g.moved).and_then(|g| g.to.as_ref());
        let into = |q: &Path| matches!(to, Some(Goal::Into(t)) if t == q);
        let (v, rows) = (self.view(all), self.rows());
        for (i, path) in rows.iter().enumerate() {
            let r = Rc4 { x: v.x, y: v.y + i as i32 * rh - self.scroll, w: v.w, h: rh };
            let Some(b) = books::peek(&self.list, path).filter(|_| r.y + rh > v.y && r.y < v.y + v.h) else { continue };
            let on = self.sel.contains(path);
            if on || into(path) || self.hot == Some(Spot::Row(i)) {
                p.pill(Rc4 { y: r.y + 1, h: r.h - 2, ..r }, if into(path) { c.line } else if on { c.tab } else { c.bar });
            }
            let s = lh * 4 / 5;
            let ic = Rc4 { x: r.x + cw, y: r.y + (rh - s) / 2, w: s, h: s };
            match self.icons.get(&b.url).filter(|_| b.children.is_none()) {
                Some(i) => p.icon(ic, i),
                None => p.glyph(ic, if b.children.is_some() { "\u{E8B7}" } else { "\u{E774}" }, if b.children.is_some() { c.accent } else { c.dim }, false),
            }
            let x = ic.x + s + cw * 3 / 2;
            let mid = x + (r.x + r.w - x) / 2;
            p.text(Rc4 { x, w: mid - x - cw, ..r }, b.name(), c.text);
            let mut note = b.children.as_ref().map_or_else(|| b.url.clone(), |k| trf!("{} items", "{} 件", "{} 项", k.len()));
            if !self.query.is_empty() && path.len() > 1 {
                let home = books::peek(&self.list, &path[..path.len() - 1]).map_or("", |b| b.name());
                note = format!("{home} / {note}");
            }
            p.text(Rc4 { x: mid, w: r.x + r.w - mid - cw, ..r }, &note, c.dim);
        }
        if let Some(Goal::At(i)) = to {
            let y = v.y + *i as i32 * rh - self.scroll;
            p.fill(Rc4 { x: v.x, y: (y - 1).max(v.y), w: v.w, h: (lh / 8).max(2) }, c.accent);
        }
        if rows.is_empty() {
            let s = if !self.query.is_empty() {
                tr!("Nothing found", "見つかりませんでした", "未找到")
            } else if self.list.is_empty() {
                tr!("Nothing here yet. Add pages with the star", "まだありません。星の印で追加できます", "还没有书签。可以用星标添加")
            } else {
                tr!("This folder is empty", "このフォルダーは空です", "此文件夹为空")
            };
            p.text(Rc4 { x: v.x + cw, h: 2 * lh, ..v }, s, c.dim);
        }
        let side = self.side();
        let q = self.panel(all);
        p.fill(Rc4 { x: side, y: 0, w: all.w - side, h: v.y }, c.panel);
        p.fill(Rc4 { x: side, y: v.y + v.h, w: all.w - side, h: all.h }, c.panel);
        p.fill(Rc4 { x: side, y: q.y - lh / 8, w: all.w - side, h: 1 }, c.sel);
        self.bar(p, v, rows.len() as i32 * rh, self.scroll, all.w);
        p.fill(Rc4 { x: 0, y: 0, w: side, h: all.h }, c.bg);
        let t = self.tree(all);
        let folders = self.folders();
        for (i, path) in folders.iter().enumerate() {
            let r = Rc4 { y: t.y + i as i32 * rh - self.side_scroll, h: rh, ..t };
            if r.y + rh <= t.y || r.y >= t.y + t.h {
                continue;
            }
            let on = *path == self.at && self.query.is_empty();
            if on || into(path) || self.hot == Some(Spot::Folder(i)) {
                p.pill(Rc4 { y: r.y + 1, h: r.h - 2, ..r }, if into(path) { c.line } else if on { c.tab } else { c.bar });
            }
            let x = r.x + cw + (path.len() as i32 * lh * 3 / 4).min(r.w / 2);
            p.glyph(Rc4 { x, w: lh, ..r }, if path.is_empty() { "\u{E734}" } else { "\u{E8B7}" }, if on { c.text } else { c.dim }, false);
            let x = x + lh + cw;
            p.text(Rc4 { x, w: r.x + r.w - x - cw, ..r }, books::peek(&self.list, path).map_or(root(), |b| b.name()), c.text);
        }
        p.fill(Rc4 { x: 0, y: 0, w: side, h: t.y }, c.bg);
        p.fill(Rc4 { x: 0, y: t.y + t.h, w: side, h: all.h }, c.bg);
        self.bar(p, t, folders.len() as i32 * rh, self.side_scroll, side);
        p.text(Rc4 { x: 3 * cw, y: 0, w: side - 3 * cw, h: self.head() }, title(), c.text);
        let s = self.find_rect();
        p.pill(s, c.well);
        p.glyph(Rc4 { x: s.x + cw, w: lh, ..s }, "\u{E721}", c.dim, true);
        let buttons = self.buttons(all);
        let name = if self.query.is_empty() { books::peek(&self.list, &self.at).map_or(root(), |b| b.name()) } else { tr!("Search results", "検索結果", "搜索结果") };
        let left = buttons[2].1.x;
        p.text(Rc4 { x: v.x + cw, y: 0, w: left - v.x - 2 * cw, h: self.head() }, &trf!("{name}  ({})", "{name}（{}件）", "{name}（{}项）", rows.len()), c.dim);
        let info = Rc4 { x: q.x + cw, y: q.y + lh / 3, w: q.w * 2 / 3, h: rh };
        match self.sel.as_slice() {
            [] => {
                p.text(info, tr!("Select a bookmark to edit its name and link here", "ブックマークを選ぶと、ここで名前とリンクを変えられます", "选中书签后，可在此修改名称和链接"), c.dim);
                p.text(Rc4 { y: info.y + rh, ..info }, tr!("Drag to reorder, or drop on a folder to move", "ドラッグで並べ替え、フォルダーの上で放すと移動します", "拖动可调整顺序，拖到文件夹上可移动"), c.dim);
            }
            [one] => {
                let page = books::peek(&self.list, one).is_some_and(|b| b.children.is_none());
                for (i, n) in [tr!("Name", "名前", "名称"), tr!("Link", "リンク", "链接")].into_iter().enumerate().take(1 + page as usize) {
                    let r = self.field(all, i as i32);
                    p.text(Rc4 { x: q.x + cw, w: r.x - q.x - cw, ..r }, n, c.dim);
                    p.pill(Rc4 { x: r.x - 1, y: r.y - 1, w: r.w + 2, h: r.h + 2 }, c.line);
                    p.pill(r, c.well);
                }
            }
            v => {
                p.text(info, &trf!("{} selected", "{} 件を選択中", "已选择 {} 项", v.len()), c.text);
            }
        }
        for (b, r) in &buttons {
            p.pill(*r, if self.hot == Some(Spot::Button(*b)) { c.line } else { c.sel });
            p.text_center(*r, label(*b), c.text);
        }
        let end = buttons.iter().find(|b| b.0 == Cmd::Undo).map_or(q.x + q.w, |b| b.1.x);
        let foot = Rc4 { x: q.x + cw, y: q.y + q.h, w: end - q.x - 2 * cw, h: lh * 7 / 4 };
        if self.notice.is_empty() {
            p.text(foot, tr!("↑↓ select   Enter open   F2 rename   Del delete   Ctrl+F search   Esc close", "↑↓ 選ぶ   Enter 開く   F2 名前   Del 削除   Ctrl+F 検索   Esc 閉じる", "↑↓ 选择   Enter 打开   F2 重命名   Del 删除   Ctrl+F 搜索   Esc 关闭"), c.dim);
        } else {
            p.text(foot, &self.notice, c.accent);
        }
    }

    fn bar(&self, p: &Painter, v: Rc4, total: i32, at: i32, right: i32) {
        if total > v.h {
            let h = (v.h * v.h / total).max(self.font.lh);
            let w = (self.font.cw / 2).max(3);
            p.round(Rc4 { x: right - w - self.font.cw / 4, y: v.y + (v.h - h) * at / (total - v.h), w, h }, w, self.colors.dim);
        }
    }

    fn key(&mut self, all: Rc4, k: VIRTUAL_KEY) -> Result<Option<Ev>, ()> {
        let (ctrl, shift) = (down(VK_CONTROL), down(VK_SHIFT));
        match k {
            VK_ESCAPE if !self.query.is_empty() => {
                let at = self.at.clone();
                self.go(all, at);
            }
            VK_ESCAPE => return Ok(Some(Ev::ShelfClose)),
            VK_W if ctrl => return Ok(Some(Ev::ShelfClose)),
            VK_O if ctrl && shift => return Ok(Some(Ev::ShelfClose)),
            VK_F if ctrl => unsafe {
                let _ = SetFocus(Some(edits().find));
            },
            VK_Z if ctrl => return Ok(self.run(all, Cmd::Undo)),
            VK_A if ctrl => {
                let v = self.rows();
                self.pick(v);
            }
            VK_UP => self.move_sel(all, -1, shift),
            VK_DOWN => self.move_sel(all, 1, shift),
            VK_HOME => self.move_sel(all, i32::MIN / 2, shift),
            VK_END => self.move_sel(all, i32::MAX / 2, shift),
            VK_PRIOR | VK_NEXT => {
                let n = (self.view(all).h / self.row_h()).max(1);
                self.move_sel(all, if k == VK_PRIOR { -n } else { n }, shift);
            }
            VK_RETURN => return Ok(self.run(all, Cmd::Open)),
            VK_LEFT | VK_BACK if self.query.is_empty() && !self.at.is_empty() => {
                let from = self.at.clone();
                self.go(all, from[..from.len() - 1].to_vec());
                self.last = from[from.len() - 1];
                self.pick(vec![from]);
                self.show(all, self.last);
            }
            VK_RIGHT => {
                if let [p] = self.sel.as_slice()
                    && books::peek(&self.list, p).is_some_and(|b| b.children.is_some())
                {
                    let p = p.clone();
                    self.go(all, p);
                }
            }
            VK_DELETE => return Ok(self.run(all, Cmd::Delete)),
            VK_F2 | VK_TAB if self.sel.len() == 1 => self.edit(false),
            _ => return Err(()),
        }
        Ok(None)
    }

    fn menu(&self) -> Vec<Option<Cmd>> {
        let one = match self.sel.as_slice() {
            [p] => books::peek(&self.list, p),
            _ => None,
        };
        let mut v = match one {
            Some(b) if b.children.is_none() => vec![Some(Cmd::Open), None, Some(Cmd::Name), Some(Cmd::Link), Some(Cmd::Delete), None],
            Some(_) => vec![Some(Cmd::Name), Some(Cmd::Delete), None],
            None if self.sel.len() > 1 => vec![Some(Cmd::Gather), Some(Cmd::Delete), None],
            None => vec![],
        };
        v.extend([Some(Cmd::New), Some(Cmd::Sort)]);
        v
    }
}

fn title() -> &'static str {
    tr!("Manage bookmarks", "ブックマークの管理", "管理书签")
}

fn choose(hwnd: HWND, list: &[Option<Cmd>], at: POINT) -> Option<Cmd> {
    unsafe {
        let m = CreatePopupMenu().ok()?;
        for (i, c) in list.iter().enumerate() {
            let w = wide(c.map_or("", label));
            let _ = AppendMenuW(m, if c.is_some() { MF_STRING } else { MF_SEPARATOR }, i + 1, PCWSTR(w.as_ptr()));
        }
        let mut p = at;
        let _ = ClientToScreen(hwnd, &mut p);
        let n = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None).0 as usize;
        let _ = DestroyMenu(m);
        list.get(n.checked_sub(1)?).copied().flatten()
    }
}

unsafe extern "system" fn edit_proc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let e = edits();
        let r = CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(e.proc), hwnd, m, wp, lp);
        if m == WM_PAINT && hwnd == e.find && GetWindowTextLengthW(hwnd) == 0 {
            let _ = HideCaret(Some(hwnd));
            let dc = GetDC(Some(hwnd));
            let was = SelectObject(dc, HGDIOBJ(SendMessageW(hwnd, WM_GETFONT, None, None).0 as *mut _));
            SetTextColor(dc, e.dim);
            SetBkMode(dc, TRANSPARENT);
            let t: Vec<u16> = tr!("Search bookmarks", "ブックマークを検索", "搜索书签").encode_utf16().collect();
            let _ = TextOutW(dc, 1, 0, &t);
            SelectObject(dc, was);
            ReleaseDC(Some(hwnd), dc);
            let _ = ShowCaret(Some(hwnd));
        }
        r
    }
}

pub fn key(m: &MSG) -> bool {
    let Some(e) = E.get() else { return false };
    if m.message != WM_KEYDOWN || ![e.find, e.name, e.link].contains(&m.hwnd) {
        return false;
    }
    let ctrl = down(VK_CONTROL);
    let find = m.hwnd == e.find;
    unsafe {
        let Ok(h) = GetParent(m.hwnd) else { return false };
        match VIRTUAL_KEY(m.wParam.0 as u16) {
            VK_ESCAPE if !find => {
                with(h, |s| s.fill());
                let _ = SetFocus(Some(h));
            }
            VK_RETURN if !find => {
                let _ = SetFocus(Some(h));
            }
            VK_TAB if !find => {
                let to = if m.hwnd == e.name && IsWindowVisible(e.link).as_bool() { e.link } else { e.name };
                let _ = SetFocus(Some(to));
                SendMessageW(to, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
            VK_UP | VK_DOWN | VK_RETURN | VK_TAB => {
                let _ = SetFocus(Some(h));
                let _ = PostMessageW(Some(h), WM_KEYDOWN, WPARAM(VK_DOWN.0 as usize), m.lParam);
            }
            VK_ESCAPE => {
                let _ = PostMessageW(Some(h), WM_KEYDOWN, m.wParam, m.lParam);
            }
            VK_W | VK_F if ctrl => {
                let _ = PostMessageW(Some(h), WM_KEYDOWN, m.wParam, m.lParam);
            }
            VK_O if ctrl && down(VK_SHIFT) => {
                let _ = PostMessageW(Some(h), WM_KEYDOWN, m.wParam, m.lParam);
            }
            _ => return false,
        }
    }
    true
}

fn with<R>(hwnd: HWND, f: impl FnOnce(&mut Shelf) -> R) -> Option<R> {
    S.with(|s| s.try_borrow_mut().ok()?.as_mut().filter(|s| s.hwnd == hwnd).map(f))
}

pub fn window(owner: HWND) -> Option<HWND> {
    S.with(|s| s.try_borrow().ok()?.as_ref().filter(|s| s.owner == owner).map(|s| s.hwnd))
}

pub fn stale(rev: u32) -> bool {
    S.with(|s| s.try_borrow().is_ok_and(|s| s.as_ref().is_some_and(|s| s.rev != rev)))
}

pub fn is_open() -> bool {
    S.with(|s| s.try_borrow().is_ok_and(|s| s.is_some()))
}

pub fn saved(rev: u32) {
    S.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut()
            && let Some(s) = s.as_mut()
        {
            s.rev = rev;
        }
    });
}

pub fn sync(rev: u32, list: &[Bookmark], icons: Pictures) {
    S.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else { return };
        let Some(s) = s.as_mut() else { return };
        s.icons = icons;
        if std::mem::replace(&mut s.rev, rev) != rev && s.list != list {
            s.list = list.to_vec();
            s.old.clear();
            s.grab = None;
            if !s.at.is_empty() && books::peek(&s.list, &s.at).is_none_or(|b| b.children.is_none()) {
                s.at.clear();
            }
            s.pick(vec![]);
            let all = client(s.hwnd);
            s.scroll_to(all, s.scroll);
            s.scroll_side(all, s.side_scroll);
        }
        unsafe {
            let _ = InvalidateRect(Some(s.hwnd), None, false);
        }
    });
}

pub fn open(owner: HWND, list: Vec<Bookmark>, rev: u32, icons: Pictures, colors: Colors, font: Font) {
    close();
    unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        let Some(hwnd) = popup::make(owner, CLASS, wndproc, title()) else { return };
        let style = WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        let make = || CreateWindowExW(WINDOW_EX_STYLE(0), w!("EDIT"), None, style, 0, 0, 10, 10, Some(hwnd), None, Some(inst.into()), None);
        let (Ok(find), Ok(name), Ok(link)) = (make(), make(), make()) else {
            let _ = DestroyWindow(hwnd);
            return;
        };
        let proc = GetWindowLongPtrW(find, GWLP_WNDPROC);
        let brush = CreateSolidBrush(cref(colors.well));
        E.set(Some(Edits { find, name, link, proc, brush, well: cref(colors.well), ink: cref(colors.text), dim: cref(colors.dim) }));
        for h in [find, name, link] {
            SendMessageW(h, WM_SETFONT, Some(WPARAM(font.h.0 as usize)), None);
            SetWindowLongPtrW(h, GWLP_WNDPROC, edit_proc as *const () as isize);
        }
        SendMessageW(find, 0x00C5, Some(WPARAM(200)), None);
        let mut s = Shelf {
            hwnd, owner, list, rev, icons, colors, font, at: vec![], sel: vec![], last: 0, query: String::new(), scroll: 0, side_scroll: 0, hot: None, grab: None,
            click: None, old: vec![], text: Default::default(), notice: String::new(), dirty: false,
        };
        let m = popup::screen(owner);
        let (w, h) = (s.side() + 112 * s.font.cw, s.font.lh * 34);
        popup::place(hwnd, owner, w.min(m.right - m.left), h.min((m.bottom - m.top) * 9 / 10));
        popup::border(hwnd, colors);
        let (q, f) = (s.find_rect(), &s.font);
        let _ = SetWindowPos(find, None, q.x + f.cw + f.lh + f.cw / 2, q.y + (q.h - f.th) / 2, q.w - f.lh - 5 * f.cw / 2, f.th, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        s.fill();
        S.set(Some(s));
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(Some(hwnd));
    }
}

pub fn close() {
    let s = S.with(|c| {
        let mut c = c.try_borrow_mut().ok()?;
        c.as_mut()?.commit();
        c.take()
    });
    if let Some(s) = s {
        if s.dirty {
            post_from(s.hwnd, Ev::ShelfSave(s.list.clone()));
        }
        unsafe {
            let _ = DestroyWindow(s.hwnd);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let e = edits();
        if m == WM_CTLCOLOREDIT {
            let dc = HDC(wp.0 as *mut _);
            SetTextColor(dc, e.ink);
            SetBkColor(dc, e.well);
            return LRESULT(e.brush.0 as isize);
        }
        if m == WM_CHAR && wp.0 > 0x20 && wp.0 != 0x7F {
            let _ = SetFocus(Some(e.find));
            let _ = PostMessageW(Some(e.find), WM_CHAR, wp, lp);
            return LRESULT(0);
        }
        let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
        let (mut send, mut menu, mut capture) = (None, None, None);
        let act = |s: &mut Shelf| {
            let all = client(hwnd);
            match m {
                WM_PAINT => {
                    paint(hwnd, &s.font, s.colors, |p, all| s.draw(p, all));
                    return true;
                }
                WM_ERASEBKGND => return true,
                WM_COMMAND if (wp.0 >> 16) as u32 == EN_CHANGE && lp.0 == e.find.0 as isize => {
                    let q = text_of(e.find);
                    if q != s.query {
                        s.commit();
                        s.query = q;
                        (s.scroll, s.last) = (0, 0);
                        s.pick(vec![]);
                    }
                    let _ = InvalidateRect(Some(e.find), None, true);
                }
                WM_COMMAND if (wp.0 >> 16) as u32 == EN_KILLFOCUS && lp.0 != e.find.0 as isize => s.commit(),
                WM_MOUSEMOVE if s.grab.is_some() => s.drag(all, x, y),
                WM_MOUSEMOVE | WM_MOUSELEAVE => {
                    let hot = if m == WM_MOUSEMOVE { s.hit(all, x, y) } else { None };
                    if m == WM_MOUSEMOVE {
                        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                        let _ = TrackMouseEvent(&mut t);
                    }
                    if std::mem::replace(&mut s.hot, hot) == hot {
                        return true;
                    }
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                    s.notice.clear();
                    s.commit();
                    let _ = SetFocus(Some(hwnd));
                    match s.hit(all, x, y) {
                        Some(Spot::Row(i)) if m == WM_LBUTTONDOWN => {
                            s.press(i, x, y);
                            capture = Some(true);
                        }
                        Some(Spot::Row(i)) => {
                            let p = s.rows()[i].clone();
                            if !s.sel.contains(&p) {
                                s.last = i;
                                s.pick(vec![p]);
                            }
                        }
                        Some(Spot::Folder(i)) if m == WM_LBUTTONDOWN => {
                            let p = s.folders()[i].clone();
                            s.go(all, p);
                        }
                        Some(Spot::Space) => s.pick(vec![]),
                        _ => {}
                    }
                }
                WM_LBUTTONUP => {
                    capture = Some(false);
                    if s.grab.is_some() {
                        send = s.release(all);
                    } else if let Some(Spot::Button(c)) = s.hit(all, x, y) {
                        send = s.run(all, c);
                    }
                }
                WM_RBUTTONUP if matches!(s.hit(all, x, y), Some(Spot::Row(_) | Spot::Space)) => menu = Some(s.menu()),
                WM_CAPTURECHANGED => s.grab = None,
                WM_MOUSEWHEEL => {
                    let d = (wp.0 >> 16) as i16 as i32 * s.font.lh * 3 / 120;
                    let mut p = POINT { x, y };
                    let _ = ScreenToClient(hwnd, &mut p);
                    if p.x < s.side() { s.scroll_side(all, s.side_scroll - d) } else { s.scroll_to(all, s.scroll - d) }
                    s.hot = None;
                }
                WM_KEYDOWN => {
                    s.commit();
                    match s.key(all, VIRTUAL_KEY(wp.0 as u16)) {
                        Ok(v) => send = v,
                        Err(()) => return false,
                    }
                }
                WM_SYSKEYDOWN if [VK_UP.0, VK_DOWN.0].contains(&(wp.0 as u16)) => {
                    s.commit();
                    s.shift(all, if wp.0 as u16 == VK_UP.0 { -1 } else { 1 });
                }
                WM_CLOSE => send = Some(Ev::ShelfClose),
                _ => return false,
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            true
        };
        let known = with(hwnd, act).unwrap_or(false);
        match capture {
            Some(true) => {
                SetCapture(hwnd);
            }
            Some(false) => {
                let _ = ReleaseCapture();
            }
            None => {}
        }
        if let Some(c) = menu.and_then(|v| choose(hwnd, &v, POINT { x, y })) {
            send = with(hwnd, |s| s.run(client(hwnd), c)).flatten();
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        let (save, clear) = with(hwnd, |s| (std::mem::take(&mut s.dirty).then(|| s.list.clone()), s.query.is_empty())).unwrap_or((None, false));
        if clear && known && m != WM_PAINT && m != WM_COMMAND && GetWindowTextLengthW(e.find) > 0 {
            let _ = SetWindowTextW(e.find, w!(""));
        }
        if let Some(l) = save {
            post_from(hwnd, Ev::ShelfSave(l));
        }
        if let Some(e) = send {
            post_from(hwnd, e);
        }
        if m == WM_DESTROY {
            let _old = S.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.take_if(|s| s.hwnd == hwnd)));
            if let Some(e) = E.take() {
                let _ = DeleteObject(e.brush.into());
            }
        }
        if known { LRESULT((m == WM_ERASEBKGND) as isize) } else { DefWindowProcW(hwnd, m, wp, lp) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(n: &str) -> Bookmark {
        Bookmark::page(n, &format!("https://{n}.test/"))
    }

    fn start() -> Vec<Bookmark> {
        vec![p("b"), Bookmark::folder("F", vec![p("c"), Bookmark::folder("G", vec![p("d")])]), p("A")]
    }

    #[test]
    fn finds_inside_folders() {
        assert_eq!(find(&start(), "TEST d"), [vec![1, 1, 0]]);
        assert_eq!(find(&start(), "g"), [vec![1, 1]]);
    }

    #[test]
    fn sorts_folders_first() {
        let mut v = start();
        sort(&mut v);
        assert_eq!(v.iter().map(|b| b.name()).collect::<Vec<_>>(), ["F", "A", "b"]);
    }

    #[test]
    fn open_folder_is_followed() {
        let mut v = start();
        let mut at = vec![1, 1];
        books::follow(&mut v, &mut at, |l| { books::remove(l, &[0]); Some(vec![]) });
        assert_eq!(at, [0, 1]);
        books::follow(&mut v, &mut at, |l| books::relocate(l, &[vec![0, 1]], &[], 0));
        assert_eq!(at, [0]);
        assert_eq!(v[0], Bookmark::folder("G", vec![p("d")]));
        books::follow(&mut v, &mut at, |l| { books::remove(l, &[0]); Some(vec![]) });
        assert!(at.is_empty());
    }
}
