use crate::app::{Ev, post_from};
use crate::keys::CTRL;
use crate::layout::Rc4;
use crate::ui::{Colors, Font, cref, wide};
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

thread_local! {
    static COLORS: Cell<(COLORREF, COLORREF, HBRUSH)> = const { Cell::new((COLORREF(0), COLORREF(0), HBRUSH(std::ptr::null_mut()))) };
    static DIM: Cell<COLORREF> = const { Cell::new(COLORREF(0)) };
    static COMPOSING: Cell<bool> = const { Cell::new(false) };
}

pub struct Address {
    edit: HWND,
    pub open: bool,
}

impl Address {
    pub fn new(owner: HWND, inst: HINSTANCE, c: Colors) -> windows::core::Result<Self> {
        let edit = unsafe {
            let e = CreateWindowExW(
                WINDOW_EX_STYLE(0), w!("EDIT"), PCWSTR::null(), WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0, 0, 10, 10, Some(owner), None, Some(inst), None,
            )?;
            let _ = SetWindowSubclass(e, Some(editproc), 1, 0);
            e
        };
        let a = Address { edit, open: false };
        a.set_colors(c);
        Ok(a)
    }

    pub fn set_colors(&self, c: Colors) {
        unsafe {
            let bg = cref(c.well);
            DIM.set(cref(c.dim));
            let old = COLORS.replace((cref(c.text), bg, CreateSolidBrush(bg)));
            if !old.2.is_invalid() {
                let _ = DeleteObject(old.2.into());
            }
            let _ = InvalidateRect(Some(self.edit), None, true);
        }
    }

    pub fn place(&self, r: Rc4, f: &Font) {
        unsafe {
            SendMessageW(self.edit, WM_SETFONT, Some(WPARAM(f.h.0 as usize)), Some(LPARAM(1)));
            let _ = SetWindowPos(self.edit, None, r.x, r.y + (r.h - f.th) / 2, r.w, f.th, SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    pub fn show(&mut self, text: &str) {
        self.open = true;
        unsafe {
            let t = wide(text);
            let _ = SetWindowTextW(self.edit, PCWSTR(t.as_ptr()));
            let _ = ShowWindow(self.edit, SW_SHOW);
        }
        self.focus();
        self.select_all();
    }

    pub fn select_all(&self) {
        unsafe {
            SendMessageW(self.edit, 0x00B1 , Some(WPARAM(0)), Some(LPARAM(-1)));
        }
    }

    pub fn focus(&self) {
        unsafe {
            if GetFocus() != self.edit {
                let _ = SetFocus(Some(self.edit));
            }
        }
    }

    pub fn focused(&self) -> bool {
        unsafe { GetFocus() == self.edit }
    }

    pub fn hide(&mut self) {
        self.open = false;
        unsafe {
            let _ = ShowWindow(self.edit, SW_HIDE);
        }
    }

    pub fn text(&self) -> String {
        let mut b = vec![0u16; unsafe { GetWindowTextLengthW(self.edit) } as usize + 1];
        let n = unsafe { GetWindowTextW(self.edit, &mut b) } as usize;
        String::from_utf16_lossy(&b[..n]).trim().into()
    }

    pub fn type_char(&self, c: u16) {
        unsafe {
            SendMessageW(self.edit, WM_CHAR, Some(WPARAM(c as usize)), None);
        }
    }
}

pub fn paint_edit(dc: HDC) -> LRESULT {
    let (fg, bg, br) = COLORS.get();
    unsafe {
        SetTextColor(dc, fg);
        SetBkColor(dc, bg);
    }
    LRESULT(br.0 as isize)
}

unsafe fn thick_caret(hwnd: HWND) {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
        let mut at = POINT::default();
        let _ = GetCaretPos(&mut at);
        if CreateCaret(hwnd, None, (r.bottom / 8).max(2), r.bottom).is_ok() {
            let _ = SetCaretPos(at.x, at.y);
            let _ = ShowCaret(Some(hwnd));
        }
    }
}

unsafe fn paint_hint(hwnd: HWND) {
    unsafe {
        let _ = HideCaret(Some(hwnd));
        let dc = GetDC(Some(hwnd));
        let font = HGDIOBJ(SendMessageW(hwnd, WM_GETFONT, None, None).0 as *mut _);
        let old = SelectObject(dc, font);
        SetTextColor(dc, DIM.get());
        SetBkMode(dc, TRANSPARENT);
        let mut r = RECT::default();
        let _ = GetClientRect(hwnd, &mut r);
        r.left += r.bottom / 3;
        let mut s: Vec<u16> = tr!("Search or enter URL", "検索・URL", "搜索或输入网址").encode_utf16().collect();
        DrawTextW(dc, &mut s, &mut r, DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER);
        SelectObject(dc, old);
        ReleaseDC(Some(hwnd), dc);
        let _ = ShowCaret(Some(hwnd));
    }
}

extern "system" fn editproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let mods = crate::web::mods();
    let post = |e| post_from(hwnd, e);
    match msg {
        WM_KILLFOCUS => post(Ev::AddrBlur),
        WM_KEYDOWN | WM_SYSKEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
            VK_RETURN => {
                post(Ev::AddrEnter(mods));
                return LRESULT(0);
            }
            VK_ESCAPE => {
                post(Ev::AddrClose);
                return LRESULT(0);
            }
            vk => {
                if let Some(a) = crate::app::edit_key(mods, vk.0) {
                    post(Ev::Act(a));
                    return LRESULT(0);
                }
            }
        },
        WM_CHAR => match wp.0 {
            1 => {
                unsafe { SendMessageW(hwnd, 0x00B1 , Some(WPARAM(0)), Some(LPARAM(-1))) };
                return LRESULT(0);
            }
            0x7F => {
                unsafe { crate::palette::delete_word(hwnd) };
                return LRESULT(0);
            }
            8 if mods & CTRL != 0 => return LRESULT(0),
            3 | 8 | 22 | 24 | 26 => {}
            0..=31 => return LRESULT(0),
            _ => {}
        },
        WM_SYSCHAR => return LRESULT(0),
        _ => {}
    }
    unsafe {
        let empty = || !COMPOSING.get() && DefSubclassProc(hwnd, WM_GETTEXTLENGTH, WPARAM(0), LPARAM(0)).0 == 0;
        let was = empty();
        match msg {
            WM_IME_STARTCOMPOSITION => COMPOSING.set(true),
            WM_IME_ENDCOMPOSITION | WM_KILLFOCUS => COMPOSING.set(false),
            _ => {}
        }
        if msg == WM_IME_STARTCOMPOSITION && was {
            let _ = InvalidateRect(Some(hwnd), None, true);
            let _ = UpdateWindow(hwnd);
        }
        let r = DefSubclassProc(hwnd, msg, wp, lp);
        match msg {
            WM_SETFOCUS => thick_caret(hwnd),
            WM_SETFONT if GetFocus() == hwnd => thick_caret(hwnd),
            WM_PAINT if empty() => paint_hint(hwnd),
            WM_PAINT => {}
            _ if was != empty() => {
                let _ = InvalidateRect(Some(hwnd), None, true);
            }
            _ => {}
        }
        r
    }
}
