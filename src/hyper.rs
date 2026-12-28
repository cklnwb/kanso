use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use webview2_com::GetCookiesCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, Interface, Result};

use crate::web::take;

const START: Duration = Duration::from_secs(15);
const PROVE: Duration = Duration::from_secs(12);
const POST_LIFE: Duration = Duration::from_secs(120);
const MAX: u64 = 4 << 20;
const DETACHED: u32 = 0x0000_0008;
const NO_WINDOW: u32 = 0x0800_0000;
const BREAKAWAY: u32 = 0x0100_0000;

static NEXT: AtomicU64 = AtomicU64::new(1);
static DONE: Mutex<Vec<(u64, bool)>> = Mutex::new(vec![]);
static ENGINE: Mutex<()> = Mutex::new(());

type End = Box<dyn FnOnce(bool)>;

struct Held {
    id: u64,
    args: ICoreWebView2DownloadStartingEventArgs,
    deferral: ICoreWebView2Deferral,
    end: End,
}

thread_local! {
    static HELD: RefCell<Vec<Held>> = const { RefCell::new(vec![]) };
    static FORMS: RefCell<Vec<(String, Instant)>> = const { RefCell::new(vec![]) };
}

struct Job {
    url: String,
    name: String,
    dir: Option<String>,
    cookie: String,
    agent: String,
    referer: Option<String>,
    size: Option<u64>,
}

struct Engine {
    port: u16,
    token: String,
}

#[derive(Debug, PartialEq)]
enum Verdict {
    Wait,
    Good,
    Bad,
}

fn bare(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

pub fn note_form(url: &str) {
    FORMS.with_borrow_mut(|f| {
        f.retain(|(u, t)| t.elapsed() < POST_LIFE && u != bare(url));
        f.push((bare(url).to_string(), Instant::now()));
    });
}

fn from_form(url: &str) -> bool {
    FORMS.with_borrow(|f| f.iter().any(|(u, t)| u == bare(url) && t.elapsed() < POST_LIFE))
}

fn web(url: &str) -> bool {
    let head = url.get(..8).unwrap_or(url).to_ascii_lowercase();
    head.starts_with("http://") || head == "https://"
}

fn origin(url: &str) -> Option<&str> {
    let from = url.find("://")? + 3;
    Some(&url[..url[from..].find(['/', '?', '#']).map_or(url.len(), |n| from + n)])
}

fn referer(page: &str, to: &str) -> Option<String> {
    if !web(page) || page.starts_with("https:") && !to.starts_with("https:") {
        return None;
    }
    let from = origin(page)?;
    if from.contains('@') {
        return None;
    }
    Some(if Some(from) == origin(to) { bare(page).to_string() } else { format!("{from}/") })
}

fn local() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

fn data_dirs() -> Vec<PathBuf> {
    local().map_or(vec![], |l| vec![l.join("rustyfiles").join("hyperdownload"), l.join("HyperDownload")])
}

fn version(name: &str) -> Option<Vec<u32>> {
    name.split('.').map(|n| n.parse().ok()).collect()
}

fn program() -> Option<PathBuf> {
    let root = local()?.join("rustyfiles-addons").join("hyperdownload");
    let mut all: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|e| Some((version(&e.file_name().to_string_lossy())?, e.path().join("hyperdownload.exe"))))
        .filter(|e| e.1.is_file())
        .collect();
    all.sort();
    all.pop().map(|e| e.1)
}

fn known() -> bool {
    program().is_some() || data_dirs().iter().any(|d| d.join("rpc.json").is_file())
}

pub fn offer(wv: &ICoreWebView2, args: &ICoreWebView2DownloadStartingEventArgs, op: &ICoreWebView2DownloadOperation, hwnd: HWND, msg: u32, end: End) -> std::result::Result<(), End> {
    let url = take(|p| unsafe { op.Uri(p) });
    if !web(&url) || from_form(&url) || !known() {
        return Err(end);
    }
    let Ok(manager) = (unsafe { wv.cast::<ICoreWebView2_2>().and_then(|w| w.CookieManager()) }) else { return Err(end) };
    let Ok(deferral) = (unsafe { args.GetDeferral() }) else { return Err(end) };
    let path = PathBuf::from(take(|p| unsafe { args.ResultFilePath(p) }));
    let mut size = 0i64;
    let _ = unsafe { op.TotalBytesToReceive(&mut size) };
    let page = take(|p| unsafe { wv.Source(p) });
    let usual = wv.cast::<ICoreWebView2_13>().and_then(|w| unsafe { w.Profile() }).map(|p| PathBuf::from(take(|s| unsafe { p.DefaultDownloadFolderPath(s) })));
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty() && usual.is_ok_and(|u| u != *d)).map(|d| d.to_string_lossy().into_owned());
    let agent = unsafe { wv.Settings() }.and_then(|s| s.cast::<ICoreWebView2Settings2>()).map(|s| take(|p| unsafe { s.UserAgent(p) })).unwrap_or_default();
    let job = Job {
        name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        dir,
        cookie: String::new(),
        agent,
        referer: referer(&page, &url),
        size: u64::try_from(size).ok().filter(|n| *n > 0),
        url,
    };
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let uri = HSTRING::from(&job.url);
    HELD.with_borrow_mut(|h| h.push(Held { id, args: args.clone(), deferral, end }));
    let back = hwnd.0 as usize;
    let mut job = Some(job);
    let got = GetCookiesCompletedHandler::create(Box::new(move |r, list| {
        let cookie = r.and_then(|_| list.map_or(Ok(String::new()), |l| cookies(&l)));
        match (cookie, job.take()) {
            (Ok(cookie), Some(job)) => {
                let job = Job { cookie, ..job };
                std::thread::spawn(move || report(id, hand_over(&job), back, msg));
            }
            _ => report(id, false, back, msg),
        }
        Ok(())
    }));
    if unsafe { manager.GetCookies(&uri, &got) }.is_err() {
        report(id, false, back, msg);
    }
    Ok(())
}

fn cookies(list: &ICoreWebView2CookieList) -> Result<String> {
    let mut n = 0;
    unsafe { list.Count(&mut n)? };
    let mut out = vec![];
    for i in 0..n {
        let c = unsafe { list.GetValueAtIndex(i)? };
        out.push(format!("{}={}", take(|p| unsafe { c.Name(p) }), take(|p| unsafe { c.Value(p) })));
    }
    Ok(out.join("; "))
}

fn report(id: u64, taken: bool, hwnd: usize, msg: u32) {
    if let Ok(mut d) = DONE.lock() {
        d.push((id, taken));
    }
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as *mut _)), msg, WPARAM(0), LPARAM(0));
    }
}

pub fn finish() {
    let done = DONE.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default();
    for (id, taken) in done {
        let Some(h) = HELD.with_borrow_mut(|h| h.iter().position(|x| x.id == id).map(|i| h.remove(i))) else { continue };
        unsafe {
            if taken {
                let _ = h.args.SetHandled(true);
                let _ = h.args.SetCancel(true);
            }
            let _ = h.deferral.Complete();
        }
        (h.end)(taken);
    }
}

fn endpoint(dir: &Path) -> Option<Engine> {
    let v: Value = serde_json::from_slice(&std::fs::read(dir.join("rpc.json")).ok()?).ok()?;
    let e = Engine { port: u16::try_from(v["port"].as_u64()?).ok().filter(|p| *p > 0)?, token: v["token"].as_str().filter(|t| !t.is_empty())?.to_string() };
    e.call("aria2.getVersion", vec![], 3).ok().map(|_| e)
}

fn engine() -> Option<Engine> {
    let _one = ENGINE.lock().ok()?;
    if let Some(e) = data_dirs().iter().find_map(|d| endpoint(d)) {
        return Some(e);
    }
    let exe = program()?;
    let v: Value = std::fs::read(exe.with_file_name("host.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let data = v["data"].as_str().filter(|s| !s.is_empty()).map(PathBuf::from).or_else(|| data_dirs().pop())?;
    let mut child = start(&exe, &data, v["downloads"].as_str().filter(|s| !s.is_empty()))?;
    let until = Instant::now() + START;
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(150));
        if let Some(e) = endpoint(&data) {
            return Some(e);
        }
        if !matches!(child.try_wait(), Ok(None)) {
            return None;
        }
    }
    None
}

fn start(exe: &Path, data: &Path, downloads: Option<&str>) -> Option<Child> {
    let run = |flags| {
        let mut c = Command::new(exe);
        c.arg("serve").arg("--data").arg(data);
        if let Some(d) = downloads {
            c.arg("--downloads").arg(d);
        }
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(flags).spawn()
    };
    run(DETACHED | NO_WINDOW | BREAKAWAY).or_else(|_| run(DETACHED | NO_WINDOW)).ok()
}

impl Engine {
    fn call(&self, method: &str, args: Vec<Value>, secs: u64) -> std::result::Result<Value, ()> {
        let mut params = vec![json!(format!("token:{}", self.token))];
        params.extend(args);
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
        let limit = Some(Duration::from_secs(secs));
        let at = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let mut s = TcpStream::connect_timeout(&at, Duration::from_secs(1)).map_err(|_| ())?;
        s.set_read_timeout(limit).and_then(|_| s.set_write_timeout(limit)).map_err(|_| ())?;
        let head = format!("POST /jsonrpc HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", self.port, body.len());
        s.write_all(head.as_bytes()).and_then(|_| s.write_all(body.as_bytes())).map_err(|_| ())?;
        let mut raw = vec![];
        s.take(MAX).read_to_end(&mut raw).map_err(|_| ())?;
        answer(&raw).ok_or(())
    }

    fn drop_job(&self, gid: &str) {
        let _ = self.call("aria2.forceRemove", vec![json!(gid)], 5);
        for _ in 0..10 {
            if self.call("aria2.removeDownloadResult", vec![json!(gid)], 5).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

fn answer(raw: &[u8]) -> Option<Value> {
    let cut = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..cut]).ok()?;
    if head.lines().next()?.split(' ').nth(1)? != "200" {
        return None;
    }
    let mut v: Value = serde_json::from_slice(&raw[cut + 4..]).ok()?;
    v.get("error").is_none().then(|| v.get_mut("result").map(Value::take)).flatten()
}

fn options(job: &Job) -> Value {
    let clean = |s: &str| !s.is_empty() && !s.contains(['\r', '\n']);
    let mut head = vec![];
    if clean(&job.cookie) {
        head.push(format!("Cookie: {}", job.cookie));
    }
    if clean(&job.agent) {
        head.push(format!("User-Agent: {}", job.agent));
    }
    let mut o = json!({ "header": head });
    if !job.name.is_empty() {
        o["out"] = json!(job.name);
    }
    if let Some(d) = &job.dir {
        o["dir"] = json!(d);
    }
    if let Some(r) = &job.referer {
        o["referer"] = json!(r);
    }
    o
}

fn judge(s: &Value, size: Option<u64>) -> Verdict {
    let n = |k: &str| s[k].as_str().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let (all, now) = (n("totalLength"), n("completedLength"));
    let fits = |len: u64| if size.is_none_or(|s| s == len) { Verdict::Good } else { Verdict::Bad };
    match s["status"].as_str() {
        Some("complete") => fits(all),
        Some("active") if all > 0 => fits(all),
        Some("active") if now > 0 && size.is_none() => Verdict::Good,
        Some("active") => Verdict::Wait,
        Some("waiting" | "paused" | "removed") => Verdict::Good,
        _ => Verdict::Bad,
    }
}

fn hand_over(job: &Job) -> bool {
    let Some(e) = engine() else { return false };
    let Ok(gid) = e.call("aria2.addUri", vec![json!([job.url]), options(job)], 10) else { return false };
    let Some(gid) = gid.as_str() else { return false };
    let until = Instant::now() + PROVE;
    let mut last = Value::Null;
    while Instant::now() < until {
        let Ok(s) = e.call("aria2.tellStatus", vec![json!(gid)], 5) else { break };
        match judge(&s, job.size) {
            Verdict::Good => return true,
            Verdict::Bad => {
                last = s;
                break;
            }
            Verdict::Wait => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    e.drop_job(gid);
    if last["status"] == "complete"
        && let Some(p) = last["files"][0]["path"].as_str().filter(|p| !p.is_empty())
    {
        let _ = std::fs::remove_file(p);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_proven_download_is_let_go() {
        let s = |st: &str, all: &str, now: &str| json!({ "status": st, "totalLength": all, "completedLength": now });
        assert_eq!(judge(&s("active", "0", "0"), Some(9)), Verdict::Wait);
        assert_eq!(judge(&s("active", "9", "0"), Some(9)), Verdict::Good);
        assert_eq!(judge(&s("active", "5", "5"), Some(9)), Verdict::Bad);
        assert_eq!(judge(&s("active", "0", "5"), Some(9)), Verdict::Wait);
        assert_eq!(judge(&s("active", "0", "5"), None), Verdict::Good);
        assert_eq!(judge(&s("complete", "5", "5"), Some(9)), Verdict::Bad);
        assert_eq!(judge(&s("complete", "9", "9"), Some(9)), Verdict::Good);
        assert_eq!(judge(&s("waiting", "0", "0"), Some(9)), Verdict::Good);
        assert_eq!(judge(&s("error", "0", "0"), None), Verdict::Bad);
        assert_eq!(judge(&Value::Null, None), Verdict::Bad);
    }

    #[test]
    fn pages_tell_no_more_than_a_browser_would() {
        let r = |a, b| referer(a, b);
        assert_eq!(r("https://a.com/x?q=1#t", "https://a.com/f.zip").as_deref(), Some("https://a.com/x?q=1"));
        assert_eq!(r("https://a.com/x?q=1", "https://b.com/f.zip").as_deref(), Some("https://a.com/"));
        assert_eq!(r("https://a.com/x", "http://a.com/f.zip"), None);
        assert_eq!(r("about:blank", "https://a.com/f.zip"), None);
        assert!(web("HTTPS://a.com/") && web("http://a") && !web("blob:https://a.com/1") && !web("data:text/plain,a") && !web(""));
    }

    #[test]
    fn answers_and_options() {
        assert_eq!(answer(b"HTTP/1.1 200 OK\r\na: b\r\n\r\n{\"result\":\"g1\"}"), Some(json!("g1")));
        assert_eq!(answer(b"HTTP/1.1 200 OK\r\n\r\n{\"error\":{\"code\":1}}"), None);
        assert_eq!(answer(b"HTTP/1.1 403 Forbidden\r\n\r\n"), None);
        assert_eq!(answer(b"SSH-2.0"), None);
        let j = Job { url: "https://a.com/f".into(), name: "f.zip".into(), dir: None, cookie: "a=1; b=2".into(), agent: "UA\r\nX: y".into(), referer: None, size: None };
        assert_eq!(options(&j), json!({ "header": ["Cookie: a=1; b=2"], "out": "f.zip" }));
        assert!(version("0.10.0") > version("0.9.2") && version("current").is_none());
    }
}
