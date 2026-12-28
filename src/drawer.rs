use crate::app::{Ev, How, post_to};
use crate::books::{self, Bookmark};
use crate::layout::Rc4;
use crate::popup::{self, client};
use crate::shelf::Pictures;
use crate::ui::{Colors, Font, Painter, paint, text_width};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("KansoDrawer");
const HOVER: usize = 1;
const EDGE: usize = 2;

type Path = Vec<usize>;

struct Panel {
    hwnd: HWND,
    path: Path,
    from: usize,
    sel: Option<usize>,
    scroll: i32,
}

#[derive(Clone, Debug, PartialEq)]
enum Goal {
    Into(usize, usize),
    At(usize, usize),
}

struct Grab {
    path: Path,
    panel: usize,
    row: usize,
    from: POINT,
    moved: bool,
    to: Option<Goal>,
    out: bool,
}

struct Drawer {
    owner: HWND,
    corner: POINT,
    list: Vec<Bookmark>,
    icons: Pictures,
    panels: Vec<Panel>,
    colors: Colors,
    font: Font,
    grab: Option<Grab>,
}

thread_local! {
    static S: RefCell<Option<Drawer>> = const { RefCell::new(None) };
    static CLOSED: RefCell<Option<(Path, Instant)>> = const { RefCell::new(None) };
    static LAST: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
}

fn part(y: i32, h: i32) -> i32 {
    y.rem_euclid(h) * 4 / h
}

fn window(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r
}

fn inside(r: RECT, p: POINT) -> bool {
    (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y)
}

impl Drawer {
    fn rows(&self, k: usize) -> &[Bookmark] {
        let p = &self.panels[k];
        books::kids(&self.list, &p.path).get(p.from..).unwrap_or_default()
    }

    fn row_h(&self) -> i32 {
        self.font.lh * 5 / 4
    }

    fn pad(&self) -> i32 {
        self.font.lh / 3
    }

    fn full(&self, k: usize) -> i32 {
        self.rows(k).len().max(1) as i32 * self.row_h()
    }

    fn path(&self, k: usize, i: usize) -> Path {
        let p = &self.panels[k];
        [&p.path[..], &[p.from + i]].concat()
    }

    fn folder(&self, k: usize, i: usize) -> bool {
        self.rows(k).get(i).is_some_and(|b| b.children.is_some())
    }

    fn scroll_to(&mut self, k: usize, y: i32) {
        let room = client(self.panels[k].hwnd).h - 2 * self.pad();
        self.panels[k].scroll = y.min(self.full(k) - room).max(0);
    }

    fn arrange(&mut self, k: usize) {
        let f = &self.font;
        let label = self.rows(k).iter().map(|b| text_width(f, b.name())).max().unwrap_or(0).clamp(12 * f.cw, 44 * f.cw);
        let (w, full) = (label + 2 * f.lh + 7 * f.cw, self.full(k) + 2 * self.pad());
        let m = popup::screen(self.owner);
        let (x, y, h) = if k == 0 {
            let h = full.min((m.bottom - self.corner.y).max(self.row_h() * 4));
            (self.corner.x, self.corner.y.min(m.bottom - h), h)
        } else {
            let (o, up) = (window(self.panels[k - 1].hwnd), &self.panels[k - 1]);
            let i = self.panels[k].path.last().map_or(0, |i| i.saturating_sub(up.from)) as i32;
            let h = full.min(m.bottom - m.top);
            let side = o.right - f.cw / 2;
            let x = if side + w <= m.right { side } else { o.left - w + f.cw / 2 };
            (x, (o.top + i * self.row_h() - up.scroll).min(m.bottom - h), h)
        };
        unsafe {
            let _ = SetWindowPos(self.panels[k].hwnd, None, x.min(m.right - w).max(m.left), y.max(m.top), w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.scroll_to(k, self.panels[k].scroll);
    }

    fn panel_at(&self, p: POINT) -> Option<usize> {
        self.panels.iter().rposition(|q| inside(window(q.hwnd), p))
    }

    fn row_at(&self, k: usize, p: POINT) -> Option<usize> {
        let y = p.y - window(self.panels[k].hwnd).top - self.pad() + self.panels[k].scroll;
        (y >= 0).then(|| (y / self.row_h()) as usize).filter(|i| *i < self.rows(k).len())
    }

    fn goal(&self, p: POINT) -> Option<Goal> {
        let g = self.grab.as_ref()?;
        let k = self.panel_at(p)?;
        let n = self.rows(k).len();
        let to = match self.row_at(k, p) {
            Some(i) => {
                let part = part(p.y - window(self.panels[k].hwnd).top - self.pad() + self.panels[k].scroll, self.row_h());
                if self.folder(k, i) && (1..3).contains(&part) { Goal::Into(k, i) } else { Goal::At(k, i + (part >= 2) as usize) }
            }
            None if p.y < window(self.panels[k].hwnd).top + self.pad() => Goal::At(k, 0),
            None => Goal::At(k, n),
        };
        let parent = match to {
            Goal::Into(k, i) => self.path(k, i),
            Goal::At(k, _) => self.panels[k].path.clone(),
        };
        (!parent.starts_with(&g.path)).then_some(to)
    }

    fn drop_on(&mut self, to: Goal) -> bool {
        let Some(g) = &self.grab else { return false };
        let from = g.path.clone();
        let (parent, at) = match to {
            Goal::Into(k, i) => (self.path(k, i), usize::MAX),
            Goal::At(k, i) => (self.panels[k].path.clone(), self.panels[k].from + i),
        };
        let mut deep = self.panels.last().map(|p| p.path.clone()).unwrap_or_default();
        let before = self.list.clone();
        let new = books::follow(&mut self.list, &mut deep, |l| books::relocate(l, &[from], &parent, at));
        let Some(new) = new.and_then(|mut v| v.pop()) else {
            self.list = before;
            return false;
        };
        let base = self.panels[0].path.len();
        for (k, p) in self.panels.iter_mut().enumerate() {
            p.path = deep[..(base + k).min(deep.len())].to_vec();
            p.sel = new.split_last().filter(|(_, h)| **h == p.path[..]).and_then(|(i, _)| i.checked_sub(p.from));
        }
        for k in 0..self.panels.len() {
            self.arrange(k);
        }
        self.list != before
    }

    fn draw(&self, k: usize, p: &Painter, all: Rc4) {
        let (c, f, m) = (self.colors, &self.font, &self.panels[k]);
        let (cw, lh, rh, pad) = (f.cw, f.lh, self.row_h(), self.pad());
        p.fill(all, c.panel);
        let grab = self.grab.as_ref().filter(|g| g.moved);
        let to = grab.and_then(|g| g.to.as_ref());
        let rows = self.rows(k);
        if rows.is_empty() {
            p.text(Rc4 { x: 2 * cw, y: pad, w: all.w - 3 * cw, h: rh }, tr!("(empty)", "（空）", "（空）"), c.dim);
        }
        for (i, b) in rows.iter().enumerate() {
            let r = Rc4 { x: 0, y: pad + i as i32 * rh - m.scroll, w: all.w, h: rh };
            if r.y + rh <= 0 || r.y >= all.h {
                continue;
            }
            let into = to == Some(&Goal::Into(k, i));
            if into || grab.is_none() && m.sel == Some(i) {
                p.pill(Rc4 { x: r.x + cw / 2, y: r.y + 1, w: r.w - cw, h: r.h - 2 }, c.line);
            }
            let s = lh * 4 / 5;
            let ic = Rc4 { x: r.x + 3 * cw / 2, y: r.y + (rh - s) / 2, w: s, h: s };
            let folder = b.children.is_some();
            match self.icons.get(&b.url).filter(|_| !folder) {
                Some(i) => p.icon(ic, i),
                None => p.glyph(ic, if folder { "\u{E8B7}" } else { "\u{E774}" }, if folder { c.accent } else { c.dim }, false),
            }
            let x = ic.x + s + cw * 5 / 4;
            let faint = grab.is_some_and(|g| g.path == self.path(k, i));
            p.text(Rc4 { x, w: r.w - x - lh - cw, ..r }, b.name(), if faint { c.dim } else { c.text });
            if folder {
                p.glyph(Rc4 { x: r.w - lh - cw, w: lh, ..r }, "\u{E76C}", c.dim, true);
            }
        }
        if let Some(Goal::At(_, i)) = to.filter(|t| matches!(t, Goal::At(j, _) if *j == k)) {
            let h = (lh / 8).max(2);
            p.fill(Rc4 { x: cw, y: (pad + *i as i32 * rh - m.scroll - h / 2).clamp(0, all.h - h), w: all.w - 2 * cw, h }, c.accent);
        }
        let (full, room) = (self.full(k), all.h - 2 * pad);
        if full > room {
            let (w, h) = ((cw / 2).max(3), (room * room / full).max(lh));
            p.round(Rc4 { x: all.w - w - 1, y: pad + (room - h) * m.scroll / (full - room), w, h }, w, c.dim);
        }
    }

    fn step(&mut self, d: i32) {
        let k = self.panels.len() - 1;
        let n = self.rows(k).len() as i32;
        if n > 0 {
            let i = self.panels[k].sel.map_or(if d > 0 { 0 } else { n - 1 }, |i| (i as i32 + d).rem_euclid(n));
            self.panels[k].sel = Some(i as usize);
            let (y, room) = (i * self.row_h(), client(self.panels[k].hwnd).h - 2 * self.pad());
            self.scroll_to(k, self.panels[k].scroll.min(y).max(y + self.row_h() - room));
        }
    }

    fn repaint(&self) {
        for p in &self.panels {
            unsafe {
                let _ = InvalidateRect(Some(p.hwnd), None, false);
            }
        }
    }
}

fn with<R>(f: impl FnOnce(&mut Drawer) -> R) -> Option<R> {
    S.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

fn repaint() {
    with(|s| s.repaint());
}

pub fn just_closed(path: &[usize]) -> bool {
    CLOSED.with_borrow(|c| c.as_ref().is_some_and(|(p, t)| p == path && t.elapsed() < Duration::from_millis(250)))
}

pub fn open(owner: HWND, corner: POINT, path: Path, from: usize, list: Vec<Bookmark>, icons: Pictures, colors: Colors, font: Font) {
    close();
    let Some(hwnd) = popup::make(owner, CLASS, wndproc, "Kanso") else { return };
    popup::border(hwnd, colors);
    let mut d = Drawer { owner, corner, list, icons, panels: vec![Panel { hwnd, path, from, sel: None, scroll: 0 }], colors, font, grab: None };
    d.arrange(0);
    S.set(Some(d));
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(Some(hwnd));
    }
}

fn keep(n: usize) {
    let old = with(|s| if s.panels.len() > n { s.panels.split_off(n) } else { vec![] }).unwrap_or_default();
    for p in old.iter().rev() {
        unsafe {
            let _ = DestroyWindow(p.hwnd);
        }
    }
}

fn open_sub(k: usize, i: usize, keys: bool) {
    let Some((owner, path)) = with(|s| (s.folder(k, i) && s.panels.get(k + 1).is_none_or(|p| p.path != s.path(k, i))).then(|| (s.owner, s.path(k, i)))).flatten() else { return };
    keep(k + 1);
    let Some(hwnd) = popup::make(owner, CLASS, wndproc, "Kanso") else { return };
    with(|s| {
        popup::border(hwnd, s.colors);
        s.panels.push(Panel { hwnd, path, from: 0, sel: keys.then_some(0), scroll: 0 });
        s.arrange(k + 1);
    });
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

pub fn close() {
    let Some(mut d) = S.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.take())) else { return };
    CLOSED.set(Some((d.panels[0].path.clone(), Instant::now())));
    if d.grab.take().is_some_and(|g| g.out) {
        post_to(d.owner, Ev::MarkOver(None));
    }
    for p in d.panels.iter().rev() {
        unsafe {
            let _ = DestroyWindow(p.hwnd);
        }
    }
}

fn pick(k: usize, i: usize, how: How) {
    let Some((owner, url)) = with(|s| Some((s.owner, s.rows(k).get(i)?.url.clone()))).flatten() else { return };
    close();
    post_to(owner, Ev::OpenMark(url, how));
}

fn local(owner: HWND, p: POINT) -> (i32, i32) {
    let mut p = p;
    unsafe {
        let _ = ScreenToClient(owner, &mut p);
    }
    (p.x, p.y)
}

fn wait(on: bool, ms: u32) {
    if let Some(h) = with(|s| s.panels[0].hwnd) {
        unsafe {
            let _ = KillTimer(Some(h), HOVER);
            if on {
                SetTimer(Some(h), HOVER, ms, None);
            }
        }
    }
}

fn hover() {
    let p = POINT { x: LAST.get().0, y: LAST.get().1 };
    let next = with(|s| {
        let k = s.panel_at(p)?;
        let i = s.row_at(k, p)?;
        let own = s.grab.as_ref().is_some_and(|g| g.path == s.path(k, i));
        Some((k, i, s.folder(k, i) && !own))
    });
    match next.flatten() {
        Some((k, i, true)) => open_sub(k, i, false),
        Some((k, _, false)) => keep(k + 1),
        None => {}
    }
    repaint();
}

fn edge() {
    let p = POINT { x: LAST.get().0, y: LAST.get().1 };
    with(|s| {
        let k = s.panel_at(p)?;
        let r = window(s.panels[k].hwnd);
        let d = if p.y < r.top + s.row_h() { -1 } else if p.y >= r.bottom - s.row_h() { 1 } else { return None };
        s.scroll_to(k, s.panels[k].scroll + d * s.row_h());
        let to = s.goal(p);
        s.grab.as_mut()?.to = to;
        s.repaint();
        Some(())
    });
}

fn moved(p: POINT) {
    if LAST.replace((p.x, p.y)) == (p.x, p.y) {
        return;
    }
    let cut = with(|s| {
        let near = s.font.lh / 3;
        let g = s.grab.as_mut()?;
        let start = !g.moved && (p.x - g.from.x).abs().max((p.y - g.from.y).abs()) >= near;
        g.moved |= start;
        start.then(|| (g.panel + 1, s.panels[0].hwnd))
    });
    if let Some((n, h)) = cut.flatten() {
        keep(n);
        unsafe {
            SetTimer(Some(h), EDGE, 120, None);
        }
    }
    let turn = with(|s| {
        if s.grab.as_ref().is_some_and(|g| !g.moved) {
            return None;
        }
        if s.grab.is_some() {
            let to = s.goal(p);
            let out = s.panel_at(p).is_none() && inside(window(s.owner), p);
            let g = s.grab.as_mut()?;
            let (same, into) = (g.to == to, matches!(to, Some(Goal::Into(..))));
            g.to = to;
            let was = std::mem::replace(&mut g.out, out);
            if out {
                let (x, y) = local(s.owner, p);
                post_to(s.owner, Ev::MarkOver(Some((g.path.clone(), x, y))));
            } else if was {
                post_to(s.owner, Ev::MarkOver(None));
            }
            s.repaint();
            return (!same).then_some((into, 450));
        }
        let k = s.panel_at(p)?;
        let i = s.row_at(k, p);
        if s.panels[k].sel == i {
            return None;
        }
        for j in 0..k {
            s.panels[j].sel = s.panels[j + 1].path.last().map(|i| i - s.panels[j].from);
        }
        s.panels[k].sel = i;
        s.repaint();
        Some((i.is_some(), 180))
    });
    if let Some((on, ms)) = turn.flatten() {
        wait(on, ms);
    }
}

fn drop_now(p: POINT) {
    let done = with(|s| {
        let h = s.panels[0].hwnd;
        unsafe {
            let _ = KillTimer(Some(h), EDGE);
        }
        let to = s.goal(p);
        if let Some(t) = to {
            if s.drop_on(t) {
                post_to(s.owner, Ev::DrawerSave(s.list.clone()));
            }
        } else if s.panel_at(p).is_none() && inside(window(s.owner), p) {
            let (x, y) = local(s.owner, p);
            post_to(s.owner, Ev::MarkDrop(s.grab.as_ref()?.path.clone(), x, y));
        }
        if s.grab.take().is_some_and(|g| g.out) {
            post_to(s.owner, Ev::MarkOver(None));
        }
        s.repaint();
        Some(())
    });
    if done.is_none() {
        close();
    }
}

fn key(vk: VIRTUAL_KEY) {
    let Some((k, sel, sub, drag)) = with(|s| {
        let k = s.panels.len() - 1;
        let sel = s.panels[k].sel;
        (k, sel, sel.is_some_and(|i| s.folder(k, i)), s.grab.is_some())
    }) else {
        return;
    };
    match vk {
        VK_ESCAPE if drag => {
            with(|s| {
                if s.grab.take().is_some_and(|g| g.out) {
                    post_to(s.owner, Ev::MarkOver(None));
                }
            });
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        _ if drag => {}
        VK_ESCAPE | VK_LEFT if k > 0 => keep(k),
        VK_ESCAPE | VK_MENU | VK_F10 => close(),
        VK_UP | VK_DOWN | VK_TAB => {
            let back = vk == VK_UP || vk == VK_TAB && unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            with(|s| s.step(if back { -1 } else { 1 }));
        }
        VK_RIGHT | VK_RETURN | VK_SPACE if sub => open_sub(k, sel.unwrap_or(0), true),
        VK_RETURN | VK_SPACE => {
            if let Some(i) = sel {
                pick(k, i, how());
            }
        }
        _ => {}
    }
    repaint();
}

fn how() -> How {
    if unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 { How::Tab } else { How::Here }
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let Some(k) = with(|s| s.panels.iter().position(|p| p.hwnd == hwnd)).flatten() else { return DefWindowProcW(hwnd, m, wp, lp) };
        let mut p = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
        if (WM_MOUSEFIRST..WM_MOUSEWHEEL).contains(&m) {
            let _ = ClientToScreen(hwnd, &mut p);
        }
        let hit = || with(|s| { let k = s.panel_at(p)?; Some((k, s.row_at(k, p)?)) }).flatten();
        match m {
            WM_PAINT => {
                with(|s| paint(hwnd, &s.font, s.colors, |p, all| s.draw(k, p, all)));
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_MOUSEACTIVATE if k > 0 => return LRESULT(MA_NOACTIVATE as isize),
            WM_ACTIVATE if k == 0 && wp.0 & 0xFFFF == 0 => close(),
            WM_MOUSEMOVE => moved(p),
            WM_LBUTTONDOWN => {
                if let Some((k, i)) = hit() {
                    let first = with(|s| {
                        s.grab = Some(Grab { path: s.path(k, i), panel: k, row: i, from: p, moved: false, to: None, out: false });
                        s.panels[0].hwnd
                    });
                    if let Some(h) = first {
                        SetCapture(h);
                    }
                }
            }
            WM_LBUTTONUP => {
                let g = with(|s| s.grab.as_ref().map(|g| (g.moved, g.panel, g.row))).flatten();
                match g {
                    Some((true, ..)) => {
                        drop_now(p);
                        let _ = ReleaseCapture();
                    }
                    Some((false, k, i)) => {
                        with(|s| s.grab = None);
                        let _ = ReleaseCapture();
                        if with(|s| s.folder(k, i)) == Some(true) {
                            open_sub(k, i, false);
                        } else if hit() == Some((k, i)) {
                            pick(k, i, how());
                        }
                    }
                    None => {}
                }
            }
            WM_CAPTURECHANGED => {
                with(|s| {
                    if s.grab.take().is_some_and(|g| g.out) {
                        post_to(s.owner, Ev::MarkOver(None));
                    }
                    s.repaint();
                });
            }
            WM_MBUTTONUP => {
                if let Some((k, i)) = hit().filter(|(k, i)| with(|s| s.folder(*k, *i)) == Some(false)) {
                    pick(k, i, How::Tab);
                }
            }
            WM_RBUTTONUP => {
                let to = hit().and_then(|(k, i)| with(|s| (s.owner, s.path(k, i))));
                if let Some((owner, path)) = to {
                    let (x, y) = local(owner, p);
                    close();
                    post_to(owner, Ev::BookMenu(x, y, path));
                }
            }
            WM_MOUSEWHEEL => {
                let d = (wp.0 >> 16) as i16 as i32;
                with(|s| {
                    let k = s.panel_at(p)?;
                    s.scroll_to(k, s.panels[k].scroll - d * s.row_h() * 3 / 120);
                    s.repaint();
                    Some(())
                });
            }
            WM_TIMER if wp.0 == HOVER => {
                let _ = KillTimer(Some(hwnd), HOVER);
                hover();
            }
            WM_TIMER => {
                if with(|s| s.grab.is_some()) == Some(true) {
                    edge();
                } else {
                    let _ = KillTimer(Some(hwnd), EDGE);
                }
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => key(VIRTUAL_KEY(wp.0 as u16)),
            WM_CLOSE => close(),
            _ => return DefWindowProcW(hwnd, m, wp, lp),
        }
        LRESULT(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_has_four_parts() {
        assert_eq!([0, 7, 8, 16, 24, 31, 32].map(|y| part(y, 32)), [0, 0, 1, 2, 3, 3, 0]);
    }
}
