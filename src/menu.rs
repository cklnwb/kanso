use crate::app::{Ev, post_to};
use crate::keys::Action;
use crate::layout::{Rc4, TabId};
use crate::ui::{Colors, Font, Painter, cref, paint, text_width};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("KansoMenu");

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    Act(Action),
    Tab(TabId),
    Print,
    Quit,
    Zoom(i32),
    TabPin(TabId),
    TabStay(TabId),
    GroupStay(u32),
    TabReload(TabId),
    TabClose(TabId),
    TabOthers(TabId),
    TabNewGroup(TabId),
    TabGroup(TabId, u32),
    GroupName(u32),
    GroupColor(u32, usize),
    GroupFree(u32),
    GroupClose(u32),
}

pub enum Kind {
    Line,
    Do(Pick),
    Sub(Vec<Item>),
    Zoom(String),
}

pub struct Item {
    pub icon: &'static str,
    pub tint: Option<[u8; 3]>,
    pub label: String,
    pub key: String,
    pub on: Option<bool>,
    pub kind: Kind,
}

impl Item {
    pub fn new(icon: &'static str, label: &str, key: &str, kind: Kind) -> Self {
        Item { icon, tint: None, label: label.into(), key: key.into(), on: None, kind }
    }

    pub fn switch(self, on: bool) -> Self {
        Item { on: Some(on), ..self }
    }

    pub fn tint(self, c: [u8; 3]) -> Self {
        Item { tint: Some(c), ..self }
    }

    pub fn line() -> Self {
        Item::new("", "", "", Kind::Line)
    }

    fn stop(&self) -> bool {
        !matches!(self.kind, Kind::Line)
    }
}

struct Panel {
    hwnd: HWND,
    items: Vec<Item>,
    row: i32,
    sel: Option<usize>,
    from: usize,
}

struct Menu {
    owner: HWND,
    left: bool,
    panels: Vec<Panel>,
    colors: Colors,
    font: Font,
    hot: Option<i32>,
}

thread_local! {
    static S: RefCell<Option<Menu>> = const { RefCell::new(None) };
    static CLOSED: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn gap(f: &Font) -> i32 {
    f.lh / 3
}

fn line(f: &Font) -> i32 {
    f.lh * 2 / 3
}

fn height(f: &Font, items: &[Item], row: i32) -> i32 {
    2 * gap(f) + items.iter().map(|i| if i.stop() { row } else { line(f) }).sum::<i32>()
}

fn rects(f: &Font, items: &[Item], row: i32, w: i32) -> Vec<Rc4> {
    let mut y = gap(f);
    items
        .iter()
        .map(|i| {
            let h = if i.stop() { row } else { line(f) };
            y += h;
            Rc4 { x: 0, y: y - h, w, h }
        })
        .collect()
}

fn icons(items: &[Item]) -> bool {
    items.iter().any(|i| !i.icon.is_empty())
}

fn width(f: &Font, items: &[Item]) -> i32 {
    let left = if icons(items) { f.lh + 4 * f.cw } else { 3 * f.cw };
    let key = items.iter().map(|i| text_width(f, &i.key)).max().unwrap_or(0).max(if icons(items) { 14 * f.cw } else { 0 });
    let label = items.iter().map(|i| text_width(f, &i.label)).max().unwrap_or(0);
    left + label + 5 * f.cw + key + 3 * f.cw
}

fn zoom_rects(f: &Font, r: Rc4) -> [(i32, Rc4); 3] {
    let (h, end) = (r.h - 4, r.x + r.w - 2 * f.cw);
    let b = |x: i32| Rc4 { x, y: r.y + 2, w: h, h };
    [(2, b(end - h)), (1, b(end - 2 * h - f.cw)), (-1, b(end - 3 * h - 8 * f.cw))]
}

fn client(hwnd: HWND) -> Rc4 {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
    }
    Rc4 { x: 0, y: 0, w: r.right, h: r.bottom }
}

impl Menu {
    fn draw(&self, k: usize, p: &Painter, all: Rc4) {
        let (c, f, m) = (self.colors, &self.font, &self.panels[k]);
        let (cw, lh) = (f.cw, f.lh);
        p.fill(all, c.panel);
        let left = if icons(&m.items) { lh + 4 * cw } else { 3 * cw };
        for (i, (it, r)) in m.items.iter().zip(rects(f, &m.items, m.row, all.w)).enumerate() {
            if !it.stop() {
                p.fill(Rc4 { y: r.y + r.h / 2, h: 1, ..r }, c.line);
                continue;
            }
            if m.sel == Some(i) {
                p.pill(Rc4 { x: r.x + cw / 2, y: r.y + 1, w: r.w - cw, h: r.h - 2 }, c.line);
            }
            if !it.icon.is_empty() {
                p.glyph(Rc4 { x: r.x + 2 * cw, w: lh, ..r }, it.icon, it.tint.unwrap_or(c.text), false);
            }
            let text = Rc4 { x: r.x + left, w: r.w - left - 3 * cw, ..r };
            p.text(text, &it.label, c.text);
            match &it.kind {
                Kind::Sub(_) => p.glyph(Rc4 { x: r.x + r.w - 2 * cw - lh, w: lh, ..r }, "\u{E76C}", c.dim, true),
                Kind::Zoom(now) => {
                    let z = zoom_rects(f, r);
                    for (d, b) in z {
                        if self.hot == Some(d) {
                            p.pill(b, c.dim);
                        }
                        p.glyph(b, match d { 2 => "\u{E740}", 1 => "\u{E710}", _ => "\u{E738}" }, c.text, true);
                    }
                    let (more, less) = (z[1].1, z[2].1);
                    p.text_center(Rc4 { x: less.x + less.w, w: more.x - less.x - less.w, ..r }, now, c.text);
                }
                _ if it.on.is_some() => {
                    let s = lh * 3 / 4;
                    let b = Rc4 { x: r.x + r.w - 2 * cw - (lh + s) / 2, y: r.y + (r.h - s) / 2, w: s, h: s };
                    p.tick(b, it.on == Some(true), false, if m.sel == Some(i) { c.line } else { c.panel });
                }
                _ => {
                    p.text_right(text, &it.key, c.dim);
                }
            }
        }
    }

    fn at(&self, k: usize, x: i32, y: i32) -> Option<usize> {
        let m = &self.panels[k];
        let all = client(m.hwnd);
        rects(&self.font, &m.items, m.row, all.w).iter().position(|r| r.contains(x, y)).filter(|i| m.items[*i].stop())
    }

    fn zoom_at(&self, k: usize, i: usize, x: i32, y: i32) -> Option<i32> {
        let m = &self.panels[k];
        let r = rects(&self.font, &m.items, m.row, client(m.hwnd).w)[i];
        zoom_rects(&self.font, r).into_iter().find(|z| z.1.contains(x, y)).map(|z| z.0)
    }

    fn step(&mut self, d: i32) {
        let m = self.panels.last_mut().unwrap();
        let n = m.items.len() as i32;
        let mut i = m.sel.map_or(if d > 0 { -1 } else { n }, |i| i as i32);
        for _ in 0..n {
            i = (i + d).rem_euclid(n);
            if m.items[i as usize].stop() {
                m.sel = Some(i as usize);
                break;
            }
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

fn make(owner: HWND, active: bool, line: COLORREF) -> Option<HWND> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        let wc = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let ex = if active { WS_EX_TOOLWINDOW } else { WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE };
        let h = CreateWindowExW(ex, CLASS, w!("Kanso"), WS_POPUP, 0, 0, 10, 10, Some(owner), None, Some(inst), None).ok()?;
        let v = DWMWCP_ROUND.0;
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &v as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &line.0 as *const _ as *const _, 4);
        Some(h)
    }
}

fn work_area(p: POINT) -> RECT {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut mi);
    }
    mi.rcWork
}

fn row_height(f: &Font, items: &[Item], room: i32) -> i32 {
    let full = f.lh * 5 / 4;
    let n = items.iter().filter(|i| i.stop()).count().max(1) as i32;
    let over = height(f, items, full) - room;
    if over > 0 { (full - (over + n - 1) / n).max(f.th) } else { full }
}

pub fn just_closed() -> bool {
    CLOSED.get().is_some_and(|t| t.elapsed() < Duration::from_millis(250))
}

pub fn open(owner: HWND, corner: POINT, left: bool, items: Vec<Item>, colors: Colors, font: Font) {
    close();
    let Some(hwnd) = make(owner, true, cref(colors.line)) else { return };
    let m = work_area(corner);
    let row = row_height(&font, &items, m.bottom - m.top);
    let (w, h) = (width(&font, &items), height(&font, &items, row));
    let x = if left { corner.x } else { corner.x - w };
    let x = x.min(m.right - w).max(m.left);
    let y = corner.y.min(m.bottom - h).max(m.top);
    S.set(Some(Menu { owner, left, panels: vec![Panel { hwnd, items, row, sel: None, from: 0 }], colors, font, hot: None }));
    unsafe {
        let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(Some(hwnd));
    }
}

fn open_sub(i: usize, keys: bool) {
    shut_sub();
    let Some((owner, items, line)) = S.with_borrow_mut(|s| {
        let s = s.as_mut()?;
        let Kind::Sub(v) = &mut s.panels[0].items[i].kind else { return None };
        Some((s.owner, std::mem::take(v), cref(s.colors.line)))
    }) else {
        return;
    };
    let hwnd = make(owner, false, line);
    S.with_borrow_mut(|s| {
        let Some(s) = s.as_mut() else { return };
        let Some(hwnd) = hwnd else {
            s.panels[0].items[i].kind = Kind::Sub(items);
            return;
        };
        let f = &s.font;
        let main = &s.panels[0];
        let mut o = RECT::default();
        unsafe {
            let _ = GetWindowRect(main.hwnd, &mut o);
        }
        let m = work_area(POINT { x: o.left, y: o.top });
        let row = row_height(f, &items, m.bottom - m.top);
        let (w, h) = (width(f, &items), height(f, &items, row));
        let at = rects(f, &main.items, main.row, 1)[i].y;
        let side = o.right - f.cw / 2;
        let x = if s.left && side + w <= m.right { side } else if o.left - w >= m.left { o.left - w + f.cw / 2 } else { (o.right - f.cw / 2).min(m.right - w) };
        let y = (o.top + at - gap(f)).min(m.bottom - h).max(m.top);
        let sel = keys.then_some(0);
        s.panels.push(Panel { hwnd, items, row, sel, from: i });
        unsafe {
            let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    });
}

fn shut_sub() {
    let old = S.with_borrow_mut(|s| {
        let s = s.as_mut()?;
        if s.panels.len() < 2 {
            return None;
        }
        let p = s.panels.pop()?;
        s.panels[0].items[p.from].kind = Kind::Sub(p.items);
        Some(p.hwnd)
    });
    if let Some(h) = old {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

pub fn close() {
    let Some(m) = S.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.take())) else { return };
    CLOSED.set(Some(Instant::now()));
    for p in m.panels.iter().rev() {
        unsafe {
            let _ = DestroyWindow(p.hwnd);
        }
    }
}

pub fn set_zoom(text: String) {
    S.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else { return };
        let Some(s) = s.as_mut() else { return };
        for i in &mut s.panels[0].items {
            if let Kind::Zoom(t) = &mut i.kind {
                *t = text.clone();
            }
        }
        s.repaint();
    });
}

fn choose(k: usize, i: usize, zoom: Option<i32>, keys: bool) {
    enum Next {
        Send(HWND, Pick, bool),
        Sub,
        Nothing,
    }
    let next = S.with_borrow(|s| {
        let Some(s) = s.as_ref() else { return Next::Nothing };
        match (&s.panels[k].items[i].kind, zoom) {
            (Kind::Do(p), _) => Next::Send(s.owner, *p, true),
            (Kind::Zoom(_), Some(d)) => Next::Send(s.owner, if d == 2 { Pick::Act(Action::Fullscreen) } else { Pick::Zoom(d) }, d == 2),
            (Kind::Sub(_), _) => Next::Sub,
            _ => Next::Nothing,
        }
    });
    match next {
        Next::Send(owner, p, shut) => {
            if shut {
                close();
            }
            post_to(owner, Ev::Menu(p));
        }
        Next::Sub => open_sub(i, keys),
        Next::Nothing => {}
    }
}

fn key(vk: VIRTUAL_KEY) {
    let now = S.with_borrow(|s| s.as_ref().map(|s| {
        let k = s.panels.len() - 1;
        let sel = s.panels[k].sel;
        let kind = sel.map(|i| &s.panels[k].items[i].kind);
        (k, sel, matches!(kind, Some(Kind::Sub(_))), matches!(kind, Some(Kind::Zoom(_))))
    }));
    let Some((k, sel, sub, zoom)) = now else { return };
    match vk {
        VK_ESCAPE | VK_LEFT if k > 0 => shut_sub(),
        VK_ESCAPE | VK_MENU | VK_F10 => close(),
        VK_UP | VK_DOWN | VK_TAB => {
            let back = vk == VK_UP || vk == VK_TAB && unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            S.with_borrow_mut(|s| s.as_mut().unwrap().step(if back { -1 } else { 1 }));
        }
        VK_LEFT | VK_RIGHT if zoom => choose(k, sel.unwrap(), Some(if vk == VK_LEFT { -1 } else { 1 }), true),
        VK_RIGHT if sub => open_sub(sel.unwrap(), true),
        VK_RETURN | VK_SPACE => {
            if let Some(i) = sel {
                choose(k, i, None, true);
            }
        }
        _ => {}
    }
    S.with_borrow(|s| {
        if let Some(s) = s {
            s.repaint();
        }
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
        let which = S.with(|s| s.try_borrow().ok().and_then(|s| s.as_ref()?.panels.iter().position(|p| p.hwnd == hwnd)));
        let Some(k) = which else { return DefWindowProcW(hwnd, m, wp, lp) };
        match m {
            WM_PAINT => S.with_borrow(|s| {
                let s = s.as_ref().unwrap();
                paint(hwnd, &s.font, s.colors, |p, all| s.draw(k, p, all));
            }),
            WM_ERASEBKGND => return LRESULT(1),
            WM_MOUSEACTIVATE if k > 0 => return LRESULT(MA_NOACTIVATE as isize),
            WM_ACTIVATE if k == 0 && wp.0 & 0xFFFF == 0 => {
                close();
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let turn = S.with_borrow_mut(|s| {
                    let s = s.as_mut().unwrap();
                    let i = s.at(k, x, y);
                    let hot = i.filter(|i| matches!(s.panels[k].items[*i].kind, Kind::Zoom(_))).and_then(|i| s.zoom_at(k, i, x, y));
                    if (s.panels[k].sel, s.hot) == (i, hot) || i.is_none() {
                        return None;
                    }
                    let moved = s.panels[k].sel != i;
                    (s.panels[k].sel, s.hot) = (i, hot);
                    s.repaint();
                    let i = i.filter(|_| k == 0 && moved)?;
                    let open = s.panels.get(1).map(|p| p.from);
                    (open != Some(i)).then(|| (i, matches!(s.panels[0].items[i].kind, Kind::Sub(_))))
                });
                match turn {
                    Some((i, true)) => open_sub(i, false),
                    Some((_, false)) => shut_sub(),
                    None => {}
                }
            }
            WM_LBUTTONUP => {
                let hit = S.with_borrow(|s| {
                    let s = s.as_ref().unwrap();
                    s.at(k, x, y).map(|i| (i, matches!(s.panels[k].items[i].kind, Kind::Zoom(_)).then(|| s.zoom_at(k, i, x, y)).flatten()))
                });
                if let Some((i, z)) = hit
                    && !S.with_borrow(|s| s.as_ref().unwrap().panels.get(1).is_some_and(|p| k == 0 && p.from == i))
                {
                    choose(k, i, z, false);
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
    fn fits_small_screens() {
        let f = Font::new(&crate::store::Theme::default(), 96);
        let items: Vec<_> = (0..16).map(|i| if i % 5 == 4 { Item::line() } else { Item::new("", "a", "Ctrl+T", Kind::Do(Pick::Print)) }).collect();
        let full = height(&f, &items, f.lh * 5 / 4);
        for room in [full * 2, full, full * 4 / 5] {
            let row = row_height(&f, &items, room);
            assert!(height(&f, &items, row) <= room && row >= f.th);
            let r = rects(&f, &items, row, 100);
            assert!(r.windows(2).all(|w| w[0].y + w[0].h == w[1].y));
        }
    }
}
