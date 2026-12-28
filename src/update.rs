use crate::webstore::sha256;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const SOURCE: &str = "https://github.com/cklnwb/kanso/releases/";
const KEY: &str = "fbbf189998dacfd33760b09cdfe460356692a574a69e758fc9c8b43c189c8f3fb6148c64a06d0a7c875fb64feb033284169aabc7a2935315bf907e3a14f02f44";
const FIRST: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const MAX: usize = 100 << 20;

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Idle,
    Checking,
    Latest,
    Ready(String),
    Failed(&'static str),
}

struct Inner {
    state: State,
    next: Option<Instant>,
    news: bool,
}

static NOW: Mutex<Inner> = Mutex::new(Inner { state: State::Idle, next: None, news: false });

pub fn state() -> State {
    NOW.lock().map_or(State::Idle, |n| n.state.clone())
}

pub fn news() -> Option<String> {
    let mut n = NOW.lock().ok()?;
    match &n.state {
        State::Ready(v) if n.news => {
            let v = v.clone();
            n.news = false;
            Some(v)
        }
        _ => None,
    }
}

pub fn tick(on: bool, hwnd: HWND, msg: u32) {
    let due = NOW.lock().is_ok_and(|mut n| {
        let next = *n.next.get_or_insert_with(|| Instant::now() + FIRST);
        on && Instant::now() >= next && !matches!(n.state, State::Checking)
    });
    if due {
        check(hwnd, msg);
    }
}

pub fn check(hwnd: HWND, msg: u32) {
    let Ok(mut n) = NOW.lock() else { return };
    if n.state == State::Checking {
        return;
    }
    let before = std::mem::replace(&mut n.state, State::Checking);
    n.next = Some(Instant::now() + EVERY);
    drop(n);
    let h = hwnd.0 as usize;
    std::thread::spawn(move || {
        let s = match std::env::current_exe().map_err(|_| tr!("Could not find where Kanso is located", "Kanso の場所が分かりません", "无法确定 Kanso 的位置")).and_then(|p| run(&p)) {
            Ok(Some(v)) => State::Ready(v),
            Ok(None) => State::Latest,
            Err(e) => State::Failed(e),
        };
        if let Ok(mut n) = NOW.lock() {
            n.state = if matches!((&before, &s), (State::Ready(_), State::Failed(_))) { before.clone() } else { s };
            n.news = matches!(n.state, State::Ready(_)) && n.state != before;
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0));
        }
    });
}

#[derive(Deserialize)]
struct Notice {
    version: String,
    sha256: String,
    sig: String,
}

pub fn number(v: &str) -> Option<[u32; 3]> {
    let mut p = v.split('.').map(|s| s.parse().ok());
    let n = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(n)
}

fn bytes(hex: &str) -> Option<Vec<u8>> {
    if !hex.is_ascii() || hex.len() % 2 != 0 {
        return None;
    }
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).ok()).collect()
}

fn read(json: &[u8], key: &str, now: &str) -> Result<Option<(String, Vec<u8>)>, &'static str> {
    let bad = tr!("The update information is not valid", "届いた知らせが正しくありません", "收到的更新信息不正确");
    let n: Notice = serde_json::from_slice(json).map_err(|_| bad)?;
    let text = format!("kanso-update\n{}\n{}\n", n.version, n.sha256);
    let hash = bytes(&n.sha256).filter(|h| h.len() == 32).ok_or(bad)?;
    if !verify(key, text.as_bytes(), &bytes(&n.sig).ok_or(bad)?) {
        return Err(tr!("Update stopped, because the signature does not match", "署名が合わないため、更新をやめました", "签名不符，已停止更新"));
    }
    let new = number(&n.version).ok_or(bad)?;
    Ok((Some(new) > number(now)).then_some((n.version, hash)))
}

fn verify(key: &str, text: &[u8], sig: &[u8]) -> bool {
    let Some(xy) = bytes(key).filter(|k| k.len() == 64) else { return false };
    let mut blob = BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes().to_vec();
    blob.extend(32u32.to_le_bytes());
    blob.extend(xy);
    unsafe {
        let mut k = BCRYPT_KEY_HANDLE::default();
        if BCryptImportKeyPair(BCRYPT_ECDSA_P256_ALG_HANDLE, None, BCRYPT_ECCPUBLIC_BLOB, &mut k, &blob, 0).is_err() {
            return false;
        }
        let ok = BCryptVerifySignature(k, None, &sha256(text), sig, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(k);
        ok
    }
}

fn run(exe: &Path) -> Result<Option<String>, &'static str> {
    let json = unsafe { get(&format!("{SOURCE}latest/download/update.json"), 64 << 10) }?;
    let Some((version, hash)) = read(&json, KEY, VERSION)? else { return Ok(None) };
    let _only = Only::new().ok_or(tr!("Another Kanso window is updating", "ほかの Kanso が更新しています", "另一个 Kanso 正在更新"))?;
    if std::fs::read(exe).is_ok_and(|b| sha256(&b)[..] == hash[..]) {
        return Ok(Some(version));
    }
    let data = unsafe { get(&format!("{SOURCE}download/v{version}/kanso.exe"), MAX) }?;
    if sha256(&data)[..] != hash[..] {
        return Err(tr!("Update stopped, because the downloaded file is damaged", "届いたファイルが壊れていたため、更新をやめました", "下载的文件已损坏，已停止更新"));
    }
    swap(exe, &data).map(|_| Some(version))
}

fn kept(exe: &Path) -> PathBuf {
    let name = exe.file_stem().map_or("kanso".into(), |s| s.to_string_lossy());
    exe.with_file_name(format!("{name}-before-update.exe"))
}

fn swap(exe: &Path, data: &[u8]) -> Result<(), &'static str> {
    use std::io::Write;
    let (new, old) = (exe.with_extension("new"), kept(exe));
    let put = || {
        let mut f = std::fs::File::create(&new)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(exe, &old)?;
        std::fs::rename(&new, exe).inspect_err(|_| {
            let _ = std::fs::rename(&old, exe);
        })
    };
    put().map_err(|_: std::io::Error| {
        let _ = std::fs::remove_file(&new);
        tr!("Could not replace kanso.exe. The folder is not writable, or the previous version is still open", "kanso.exe を入れ替えられませんでした。置いてあるフォルダーに書き込めないか、前の版がまだ開いています", "无法替换 kanso.exe。所在文件夹不可写入，或旧版本仍在运行")
    })
}

struct Only(windows::Win32::Foundation::HANDLE);
impl Only {
    fn new() -> Option<Only> {
        unsafe {
            let h = CreateMutexW(None, false, w!("Local\\KansoUpdate")).ok()?;
            let r = WaitForSingleObject(h, 120_000);
            if r == WAIT_OBJECT_0 || r == WAIT_ABANDONED {
                return Some(Only(h));
            }
            let _ = CloseHandle(h);
            None
        }
    }
}
impl Drop for Only {
    fn drop(&mut self) {
        unsafe {
            let _ = ReleaseMutex(self.0);
            let _ = CloseHandle(self.0);
        }
    }
}

struct Net(*mut core::ffi::c_void);
impl Net {
    fn new(h: *mut core::ffi::c_void) -> Result<Net, &'static str> {
        if h.is_null() { Err(offline()) } else { Ok(Net(h)) }
    }
}
impl Drop for Net {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

fn offline() -> &'static str {
    tr!("Could not connect", "通信できませんでした", "无法连接")
}

unsafe fn get(url: &str, max: usize) -> Result<Vec<u8>, &'static str> {
    match unsafe { send(url, None, max) }? {
        (200, b) => Ok(b),
        (404, _) => Err(tr!("No published version was found", "配っている版が見つかりませんでした", "找不到已发布的版本")),
        _ => Err(tr!("The download server refused the request. Try again later", "配っている場所から断られました。時間をおいて試してください", "下载服务器拒绝了请求。请稍后再试")),
    }
}

pub unsafe fn send(url: &str, body: Option<&[u8]>, max: usize) -> Result<(u32, Vec<u8>), &'static str> {
    let off = |_| offline();
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        let mut u = URL_COMPONENTS {
            dwStructSize: size_of::<URL_COMPONENTS>() as u32,
            dwHostNameLength: u32::MAX,
            dwUrlPathLength: u32::MAX,
            ..Default::default()
        };
        WinHttpCrackUrl(&wide, 0, &mut u).map_err(off)?;
        let part = |p: PWSTR, n: u32| HSTRING::from_wide(std::slice::from_raw_parts(p.0, n as usize));
        let (host, path) = (part(u.lpszHostName, u.dwHostNameLength), part(u.lpszUrlPath, u.dwUrlPathLength));
        let secure = if u.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };

        let s = Net::new(WinHttpOpen(w!("Kanso"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        let _ = WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 30_000);
        let c = Net::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
        let q = Net::new(WinHttpOpenRequest(c.0, if body.is_some() { w!("POST") } else { w!("GET") }, &path, PCWSTR::null(), PCWSTR::null(), std::ptr::null(), secure))?;
        let kind: Vec<u16> = "Content-Type: application/x-www-form-urlencoded;charset=utf-8".encode_utf16().collect();
        let size = body.map_or(0, |b| b.len() as u32);
        WinHttpSendRequest(q.0, body.map(|_| &kind[..]), body.map(|b| b.as_ptr() as *const _), size, size, 0).map_err(off)?;
        WinHttpReceiveResponse(q.0, std::ptr::null_mut()).map_err(off)?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(
            q.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(),
            Some(&mut code as *mut u32 as *mut _), &mut n, std::ptr::null_mut(),
        )
        .map_err(off)?;
        if code != 200 {
            return Ok((code, vec![]));
        }
        let mut out = vec![];
        let mut buf = vec![0u8; 64 << 10];
        loop {
            let mut n = 0;
            WinHttpReadData(q.0, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut n).map_err(off)?;
            if n == 0 {
                return Ok((code, out));
            }
            out.extend_from_slice(&buf[..n as usize]);
            if out.len() > max {
                return Err(tr!("The downloaded file is too large", "届いたファイルが大きすぎます", "下载的文件过大"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_KEY: &str = "b4adf47cf225c003a4462071e6b8be8a95db6762bfcd01dca97a23952efba5a16a36b80b1897215f9ae7d189f33b1c9a4ab4d21ae12fb01c02401bbf80f4296a";
    const TEST_SIG: &str = "2941a844696f6fcaa518f1263cd4c4b9530f360106a6b7daf8e07671f32cbe068f761c73c45325eff67a107f01b13190aca54627ca1960a452bdacbcfba6774a";

    fn note(version: &str) -> Vec<u8> {
        format!(r#"{{"version":"{version}","sha256":"{}","sig":"{TEST_SIG}"}}"#, "ab".repeat(32)).into_bytes()
    }

    #[test]
    fn only_newer_signed_versions_are_taken() {
        assert_eq!(read(&note("0.9.0"), TEST_KEY, "0.2.0"), Ok(Some(("0.9.0".into(), vec![0xAB; 32]))));
        for now in ["0.9.0", "0.10.0", "1.0.0"] {
            assert_eq!(read(&note("0.9.0"), TEST_KEY, now), Ok(None));
        }
        assert!(read(&note("0.9.1"), TEST_KEY, "0.2.0").is_err());
        assert!(read(&note("0.9.0"), KEY, "0.2.0").is_err());
        assert!(read(b"<html>", TEST_KEY, "0.2.0").is_err());
        assert!(number(VERSION).is_some() && bytes(KEY).is_some_and(|k| k.len() == 64));
    }

    #[test]
    fn swap_keeps_the_previous_version() {
        let d = std::env::temp_dir().join(format!("kanso-swap-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let exe = d.join("kanso.exe");
        for (now, next) in [("1", "2"), ("2", "3")] {
            std::fs::write(&exe, now).unwrap();
            swap(&exe, next.as_bytes()).unwrap();
            assert_eq!(std::fs::read_to_string(&exe).unwrap(), next);
            assert_eq!(std::fs::read_to_string(kept(&exe)).unwrap(), now);
        }
        assert!(!exe.with_extension("new").exists());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
