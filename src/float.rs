use crate::app::{Ev, post_from};
use crate::layout::{Rc4, TabId};
use crate::popup::{self, client};
use crate::ui::{Colors, Font, Painter, paint, text_width};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("KansoTabName");

struct Float {
    hwnd: HWND,
    owner: HWND,
    id: TabId,
    name: String,
    at: POINT,
    colors: Colors,
    font: Font,
    hot: bool,
}

thread_local! {
    static S: RefCell<Option<Float>> = const { RefCell::new(None) };
}

pub fn shows(owner: HWND, id: TabId, name: &str, at: POINT) -> bool {
    S.with_borrow(|s| s.as_ref().is_some_and(|s| s.owner == owner && s.id == id && s.name == name && s.at == at))
}

pub fn over(p: POINT) -> bool {
    S.with_borrow(|s| {
        s.as_ref().is_some_and(|s| {
            let mut r = RECT::default();
            unsafe { GetWindowRect(s.hwnd, &mut r).is_ok() && p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom }
        })
    })
}

fn cross(f: &Font, all: Rc4) -> Rc4 {
    let g = f.lh / 5;
    Rc4 { x: all.w - all.h + g, y: g, w: all.h - 2 * g, h: all.h - 2 * g }
}

pub fn show(owner: HWND, id: TabId, name: &str, at: POINT, colors: Colors, font: Font) {
    hide(owner);
    let Some(hwnd) = popup::make(owner, CLASS, wndproc, name) else { return };
    let m = popup::screen(owner);
    let h = font.lh * 7 / 4;
    let w = (text_width(&font, name).min(60 * font.cw) + 4 * font.cw + h).min(m.right - m.left);
    let x = at.x.min(m.right - w).max(m.left);
    popup::border(hwnd, colors);
    S.set(Some(Float { hwnd, owner, id, name: name.into(), at, colors, font, hot: false }));
    unsafe {
        let _ = SetWindowPos(hwnd, None, x, at.y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

pub fn hide(owner: HWND) {
    if let Some(s) = S.with_borrow_mut(|s| s.take_if(|s| s.owner == owner)) {
        unsafe {
            let _ = DestroyWindow(s.hwnd);
        }
    }
}

impl Float {
    fn draw(&self, p: &Painter, all: Rc4) {
        let (c, f, x) = (self.colors, &self.font, cross(&self.font, all));
        p.fill(all, c.panel);
        p.text(Rc4 { x: 3 * f.cw / 2, w: x.x - 2 * f.cw, ..all }, &self.name, c.text);
        if self.hot {
            p.pill(x, c.line);
        }
        p.glyph(x, "\u{E8BB}", if self.hot { c.text } else { c.dim }, true);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let mut send = None;
        let known = S.with(|c| {
            let Ok(mut c) = c.try_borrow_mut() else { return None };
            let s = c.as_mut().filter(|s| s.hwnd == hwnd)?;
            let on = cross(&s.font, client(hwnd)).contains(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
            match m {
                WM_PAINT => paint(hwnd, &s.font, s.colors, |p, all| s.draw(p, all)),
                WM_ERASEBKGND => return Some(LRESULT(1)),
                WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)),
                WM_MOUSEMOVE => {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                    if std::mem::replace(&mut s.hot, on) != on {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                WM_MOUSELEAVE => send = Some(Ev::MouseLeave),
                WM_LBUTTONUP => send = Some(Ev::FloatClick(s.id, on)),
                WM_MBUTTONUP => send = Some(Ev::FloatClick(s.id, true)),
                _ => return None,
            }
            Some(LRESULT(0))
        });
        if let Some(e) = send {
            post_from(hwnd, e);
        }
        if m == WM_DESTROY {
            let _old = S.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.take_if(|s| s.hwnd == hwnd)));
        }
        known.unwrap_or_else(|| DefWindowProcW(hwnd, m, wp, lp))
    }
}
