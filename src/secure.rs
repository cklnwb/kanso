use crate::app::Wid;
use crate::search::{host, is_local};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HRESULT, HSTRING, PCWSTR, w};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Probe {
    Yes,
    No,
    NoSite,
}

pub static DONE: Mutex<Vec<(Wid, String, Probe)>> = Mutex::new(vec![]);

thread_local! {
    static ON: Cell<bool> = const { Cell::new(true) };
    static ALLOWED: RefCell<HashSet<String>> = RefCell::default();
    static ONCE: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn set_on(on: bool) {
    ON.set(on);
}

pub fn allow(url: &str) {
    ALLOWED.with_borrow_mut(|a| a.insert(host(url).to_ascii_lowercase()));
}

pub fn allow_once(url: &str) {
    ONCE.set(Some(url.into()));
}

pub fn is_plain(url: &str) -> bool {
    url.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://")) && !is_local(host(url))
}

pub fn must_ask(url: &str) -> bool {
    ON.get() && is_plain(url) && ONCE.take().as_deref() != Some(url) && !ALLOWED.with_borrow(|a| a.contains(&host(url).to_ascii_lowercase()))
}

pub fn https(url: &str) -> String {
    format!("https://{}", &url[7..])
}

pub fn probe(w: Wid, url: String, hwnd: HWND, msg: u32) {
    let h = hwnd.0 as usize;
    std::thread::spawn(move || {
        let r = unsafe { ask(host(&url)) };
        if let Ok(mut d) = DONE.lock() {
            d.push((w, url, r));
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0));
        }
    });
}

unsafe fn ask(host: &str) -> Probe {
    let (name, port) = match host.rsplit_once(':') {
        Some((n, p)) if p.bytes().all(|b| b.is_ascii_digit()) => (n, p.parse().unwrap_or(443)),
        _ => (host, 443),
    };
    unsafe {
        let s = WinHttpOpen(w!("Mozilla/5.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        if s.is_null() {
            return Probe::No;
        }
        let _ = WinHttpSetTimeouts(s, 3000, 3000, 3000, 4000);
        let c = WinHttpConnect(s, &HSTRING::from(name), port, 0);
        let q = if c.is_null() { c } else { WinHttpOpenRequest(c, w!("HEAD"), w!("/"), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), WINHTTP_FLAG_SECURE) };
        let mut r = Probe::No;
        if !q.is_null() {
            let _ = WinHttpSetOption(Some(q), WINHTTP_OPTION_REDIRECT_POLICY, Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes()));
            let sent = WinHttpSendRequest(q, None, None, 0, 0, 0).and_then(|_| WinHttpReceiveResponse(q, std::ptr::null_mut()));
            r = match sent {
                Ok(()) => Probe::Yes,
                Err(e) if e.code() == HRESULT::from_win32(ERROR_WINHTTP_NAME_NOT_RESOLVED) => Probe::NoSite,
                Err(_) => Probe::No,
            };
        }
        for h in [q, c, s] {
            if !h.is_null() {
                let _ = WinHttpCloseHandle(h);
            }
        }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_only_for_plain_outside_sites() {
        for (u, want) in [
            ("http://a.com/", true), ("HTTP://a.com/", true), ("https://a.com/", false), ("http://localhost:3000/", false),
            ("http://127.0.0.1/", false), ("http://192.168.0.1/", false), ("http://router/", false), ("http://8.8.8.8/", true),
            ("http://[::1]:80/", false), ("about:blank", false), ("http://172.32.0.1/", true), ("http://a.localhost/", false),
        ] {
            assert_eq!(must_ask(u), want, "{u}");
        }
        allow_once("http://a.com/");
        assert!(!must_ask("http://a.com/"));
        assert!(must_ask("http://a.com/"));
        allow("http://A.com/x");
        assert!(!must_ask("http://a.com/y"));
        assert!(must_ask("http://b.com/"));
        assert_eq!(https("http://a.com/x"), "https://a.com/x");
    }
}
