use crate::ui::wide;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{LoadIconW, WM_LBUTTONUP, WM_USER};
use windows::core::PCWSTR;

const ID: u32 = 1;
const BALLOON_CLICK: u32 = WM_USER + 5;

fn put(to: &mut [u16], s: &str) {
    let w = wide(s);
    let mut n = w.len().saturating_sub(1).min(to.len() - 1);
    if n > 0 && (0xD800..0xDC00).contains(&w[n - 1]) {
        n -= 1;
    }
    to[..n].copy_from_slice(&w[..n]);
    to[n] = 0;
}

pub fn show(hwnd: HWND, title: &str, text: &str, msg: u32) -> bool {
    let mut d = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_INFO,
        uCallbackMessage: msg,
        dwInfoFlags: NIIF_USER,
        ..Default::default()
    };
    put(&mut d.szTip, title);
    put(&mut d.szInfoTitle, title);
    put(&mut d.szInfo, text);
    unsafe {
        d.hIcon = GetModuleHandleW(None).ok().and_then(|m| LoadIconW(Some(m.into()), PCWSTR(1 as _)).ok()).unwrap_or_default();
        Shell_NotifyIconW(NIM_ADD, &d).as_bool() || Shell_NotifyIconW(NIM_MODIFY, &d).as_bool()
    }
}

pub fn hide(hwnd: HWND) {
    let d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: ID, ..Default::default() };
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &d);
    }
}

pub fn clicked(lp: LPARAM) -> bool {
    matches!(lp.0 as u32 & 0xFFFF, BALLOON_CLICK | WM_LBUTTONUP)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_cut() {
        let mut b = [7u16; 4];
        put(&mut b, "abcdef");
        assert_eq!(b, [97, 98, 99, 0]);
        put(&mut b, "ab😀");
        assert_eq!(b[..3], [97, 98, 0]);
        put(&mut b, "");
        assert_eq!(b[0], 0);
    }
}
