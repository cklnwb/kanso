use crate::layout::Rc4;
use crate::ui::{Colors, Font, Painter, cref, paint, text_width};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const CLASS: PCWSTR = w!("KansoAsk");

pub type Proc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

pub fn make(owner: HWND, class: PCWSTR, proc: Proc, name: &str) -> Option<HWND> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, class, &HSTRING::from(name), WS_POPUP | WS_CLIPCHILDREN, 0, 0, 10, 10, Some(owner), None, Some(inst), None).ok()?;
        let v = DWMWCP_ROUND.0;
        let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &v as *const _ as *const _, 4);
        Some(h)
    }
}

pub fn owned(hwnd: HWND, by: HWND) -> bool {
    unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|o| o == by)
}

pub fn border(hwnd: HWND, c: Colors) {
    let line = cref(c.line).0;
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &line as *const _ as *const _, 4);
    }
}

pub fn screen(owner: HWND) -> RECT {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST), &mut mi);
    }
    mi.rcWork
}

pub fn place(hwnd: HWND, owner: HWND, w: i32, h: i32) {
    let m = screen(owner);
    let mut o = RECT::default();
    unsafe {
        let _ = GetWindowRect(owner, &mut o);
        let x = ((o.left + o.right - w) / 2).min(m.right - w).max(m.left);
        let y = ((o.top + o.bottom - h) / 2).min(m.bottom - h).max(m.top);
        let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub fn client(hwnd: HWND) -> Rc4 {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
    }
    Rc4 { x: 0, y: 0, w: r.right, h: r.bottom }
}

pub fn on(c: [u8; 3]) -> [u8; 3] {
    if c.iter().map(|v| *v as u32).sum::<u32>() > 420 { [0x10; 3] } else { [0xFF; 3] }
}

pub fn wrap(s: &str, fits: impl Fn(&str) -> bool) -> Vec<String> {
    let mut out = vec![];
    let mut rest = s;
    while !fits(rest) {
        let (mut cut, mut good) = (0, 0);
        for (i, c) in rest.char_indices() {
            let end = i + c.len_utf8();
            if !fits(rest[..end].trim_end()) {
                break;
            }
            cut = end;
            let next = rest[end..].chars().next().unwrap_or(' ');
            let wide = |c: char| c as u32 >= 0x2E80;
            let split = (wide(c) || wide(next)) && !"、。，）」”！？ー".contains(next) && !"（「“".contains(c) && next != ' ';
            if c == ' ' || split {
                good = end;
            }
        }
        let first = rest.chars().next().map_or(rest.len(), char::len_utf8);
        let at = [good, cut, first].into_iter().find(|n| *n > 0).unwrap_or(rest.len());
        out.push(rest[..at].trim_end().to_string());
        rest = rest[at..].trim_start();
        if rest.is_empty() {
            return out;
        }
    }
    out.push(rest.to_string());
    out
}

struct Ask {
    hwnd: HWND,
    lines: Vec<String>,
    yes: Option<&'static str>,
    no: &'static str,
    sel: bool,
    hot: Option<bool>,
    answer: bool,
    colors: Colors,
    font: Font,
}

thread_local! {
    static S: RefCell<Option<Ask>> = const { RefCell::new(None) };
}

pub fn no_label(asks: bool) -> &'static str {
    if asks { tr!("Cancel (Esc)", "やめる（Esc）", "取消（Esc）") } else { tr!("Close (Esc)", "閉じる（Esc）", "关闭（Esc）") }
}

fn buttons(f: &Font, all: Rc4, yes: Option<&str>, no: &str) -> Vec<(bool, Rc4)> {
    let (y, h) = (all.h - f.lh * 3, f.lh * 2);
    let mut x = all.w - 3 * f.cw;
    let mut v = vec![];
    for (id, t) in [(false, Some(no)), (true, yes)] {
        let Some(t) = t else { continue };
        let w = (text_width(f, t) + 5 * f.cw).max(16 * f.cw);
        x -= w;
        v.push((id, Rc4 { x, y, w, h }));
        x -= f.cw;
    }
    v
}

impl Ask {
    fn draw(&self, p: &Painter, all: Rc4) {
        let (c, f) = (self.colors, &self.font);
        p.fill(all, c.panel);
        for (i, t) in self.lines.iter().enumerate() {
            p.text(Rc4 { x: 3 * f.cw, y: f.lh * 3 / 2 + i as i32 * f.lh * 5 / 4, w: all.w - 5 * f.cw, h: f.lh }, t, c.text);
        }
        for (id, r) in buttons(f, all, self.yes, self.no) {
            let sel = id == self.sel && self.yes.is_some();
            p.pill(r, if sel { c.accent } else if self.hot == Some(id) { c.line } else { c.sel });
            let t = if id { self.yes.unwrap_or("") } else { self.no };
            p.text_center(r, t, if sel { on(c.accent) } else { c.text });
        }
    }
}

pub fn ask(owner: HWND, text: &str, yes: Option<&'static str>, no: &'static str, colors: Colors, font: Font) -> bool {
    if S.with(|s| s.try_borrow().map_or(true, |s| s.is_some())) {
        return false;
    }
    let Some(hwnd) = make(owner, CLASS, wndproc, "Kanso") else { return false };
    let m = screen(owner);
    let w = (80 * font.cw).min((m.right - m.left) * 9 / 10);
    let mut lines: Vec<String> = text.lines().flat_map(|l| wrap(l, |s| text_width(&font, s) <= w - 6 * font.cw)).collect();
    let room = ((m.bottom - m.top) * 8 / 10 - font.lh * 6) / (font.lh * 5 / 4);
    if lines.len() as i32 > room {
        lines.truncate((room - 1).max(1) as usize);
        lines.push("…".into());
    }
    let h = font.lh * 6 + lines.len() as i32 * font.lh * 5 / 4;
    place(hwnd, owner, w, h);
    border(hwnd, colors);
    S.set(Some(Ask { hwnd, lines, yes, no, sel: false, hot: None, answer: false, colors, font }));
    let mut quit = None;
    unsafe {
        let _ = EnableWindow(owner, false);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while IsWindow(Some(hwnd)).as_bool() {
            if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                quit = Some(msg.wParam.0 as i32);
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = EnableWindow(owner, true);
        let _ = DestroyWindow(hwnd);
        if let Some(q) = quit {
            PostQuitMessage(q);
        }
    }
    S.take().is_some_and(|s| s.answer)
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let mut done = None;
        let r = S.with(|c| {
            let mut c = c.try_borrow_mut().ok()?;
            let s = c.as_mut().filter(|s| s.hwnd == hwnd)?;
            let at = |s: &Ask| {
                let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
                buttons(&s.font, client(hwnd), s.yes, s.no).into_iter().find(|b| b.1.contains(x, y)).map(|b| b.0)
            };
            match m {
                WM_PAINT => {
                    paint(hwnd, &s.font, s.colors, |p, all| s.draw(p, all));
                    return Some(LRESULT(0));
                }
                WM_ERASEBKGND => return Some(LRESULT(1)),
                WM_MOUSEMOVE => s.hot = at(s),
                WM_LBUTTONUP => done = at(s),
                WM_CLOSE => done = Some(false),
                WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                    VK_ESCAPE => done = Some(false),
                    VK_RETURN | VK_SPACE if s.yes.is_some() => done = Some(s.sel),
                    VK_LEFT | VK_RIGHT | VK_TAB if s.yes.is_some() => s.sel = !s.sel,
                    _ => {}
                },
                _ => return None,
            }
            if let Some(a) = done {
                s.answer = a;
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            Some(LRESULT(0))
        });
        if done.is_some() {
            if let Ok(o) = GetWindow(hwnd, GW_OWNER) {
                let _ = EnableWindow(o, true);
            }
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        r.unwrap_or_else(|| DefWindowProcW(hwnd, m, wp, lp))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_lines_are_split() {
        let fits = |n: usize| move |s: &str| s.chars().count() <= n;
        assert_eq!(wrap("one two three", fits(8)), ["one two", "three"]);
        assert_eq!(wrap("あいう、えお", fits(3)), ["あい", "う、え", "お"]);
        assert_eq!(wrap("abcdefgh", fits(3)), ["abc", "def", "gh"]);
        assert_eq!((wrap("", fits(3)), wrap("あ", fits(0))), (vec![String::new()], vec!["あ".to_string()]));
    }

    #[test]
    fn buttons_stay_inside() {
        let f = Font::new(&crate::store::Theme::default(), 96);
        let v = buttons(&f, Rc4 { x: 0, y: 0, w: 80 * f.cw, h: 200 }, Some("Delete"), "Cancel");
        assert!(v.len() == 2 && v[1].1.x > 0 && v[1].1.x + v[1].1.w < v[0].1.x);
    }
}
