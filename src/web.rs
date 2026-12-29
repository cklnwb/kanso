use crate::app::{Ev, Wid, post, post_tab};
use crate::downloads::path_of;
use crate::keys::{ALT, CTRL, KeyMap, SHIFT};
use crate::search;
use crate::ui::wide;
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::core::{BOOL, HRESULT, HSTRING, Interface, PCWSTR, PWSTR, Result, s};

static NEXT_MARK: AtomicU32 = AtomicU32::new(0);
static LOADER: &[u8] = include_bytes!("../assets/WebView2Loader.dll");

const PAGE_SCRIPT: &str = "(()=>{const w=window.chrome&&chrome.webview;if(!w||window!==top)return;let d=0;\
addEventListener('input',e=>{if(e.isTrusted&&!d){d=1;w.postMessage('kanso:dirty')}},true);\
let s=0;addEventListener('scroll',()=>{clearTimeout(s);s=setTimeout(()=>w.postMessage('kanso:at:'+Math.round(scrollY)),250)},{passive:true});\
addEventListener('auxclick',e=>{if(e.isTrusted&&e.button===1)w.postMessage('kanso:middle')},true);\
if(location.origin==='https://chromewebstore.google.com'){\
const b=document.createElement('button');b.textContent='@ADD@';\
b.style.cssText='position:fixed;right:32px;bottom:32px;z-index:2147483647;padding:14px 28px;border:0;border-radius:28px;background:#0b57d0;color:#fff;font:600 16px \"Yu Gothic UI\",sans-serif;cursor:pointer;box-shadow:0 4px 16px #0008';\
b.onclick=e=>{if(e.isTrusted)w.postMessage('kanso:store')};\
addEventListener('click',e=>{const c=e.target.closest&&e.target.closest('button');\
const m=e.isTrusted&&c&&{'Chrome に追加':'store','添加至 Chrome':'store','添加到 Chrome':'store','从 Chrome 中删除':'unstore','Add to Chrome':'store','Chrome から削除':'unstore','Remove from Chrome':'unstore'}[c.innerText.trim()];\
if(m){e.preventDefault();e.stopImmediatePropagation();w.postMessage('kanso:'+m)}},true);\
setInterval(()=>{const on=/^\\/detail\\/(.*\\/)?[a-p]{32}\\/?$/.test(location.pathname);\
if(on&&!b.isConnected&&document.body)document.body.append(b);else if(!on&&b.isConnected)b.remove()},400)}})()";

fn return_script(url: &str, y: i32) -> String {
    let url = serde_json::to_string(url).unwrap_or_default();
    let until = (crate::store::now() + 30) * 1000;
    format!(
        "(()=>{{if(window!==top||location.href!=={url}||Date.now()>{until})return;\
const n=performance.getEntriesByType('navigation')[0];if(n&&n.type!=='navigate')return;\
let on=1,at=0;const stop=()=>on=0;for(const e of ['wheel','touchstart','mousedown','keydown'])addEventListener(e,stop,{{capture:true,passive:true,once:true}});\
addEventListener('load',()=>at=Date.now());const go=()=>{{const d=document.scrollingElement;\
if(!on||location.href!=={url}||Date.now()>{until}||at&&Date.now()-at>4000)return;\
if(d){{const m=d.scrollHeight-innerHeight,y=Math.min({y},m);if((m>={y}||at)&&Math.abs(scrollY-y)>1)scrollTo({{top:y,behavior:'instant'}})}}\
setTimeout(go,100)}};go()}})()"
    )
}

const THEATER_SCRIPT: &str = ";(()=>{if(window!==top||location.host!=='www.youtube.com')return;\
const keep=()=>{const m=/(?:^|; )wide=(\\d)/.exec(document.cookie);if(m)document.cookie=`wide=${m[1]};domain=.youtube.com;path=/;max-age=31536000;secure`};\
const soon=e=>{if(e.isTrusted)setTimeout(keep,500)};addEventListener('click',soon,true);addEventListener('keyup',soon,true);addEventListener('pagehide',keep);keep()})()";

fn still_script(url: &str) -> String {
    let now = crate::store::now();
    let url = serde_json::to_string(url).unwrap_or_default();
    let until = (now + 60) * 1000;
    let mark = format!("{now}-{}", NEXT_MARK.fetch_add(1, Ordering::Relaxed));
    format!(
        ";(()=>{{const id=u=>{{u=new URL(u);return (u.pathname.startsWith('/embed/')?'light ':'')+(u.searchParams.get('v')||u.pathname.split('/')[u.host==='youtu.be'?1:2])}};\
if(window!==top||!/(^|\\.)youtube\\.com$/.test(location.host)||Date.now()>{until}||sessionStorage.kansoPlayed==='{mark}')return;\
const first=id({url}),here=()=>id(location.href)===first;if(!here())return;\
const n=performance.getEntriesByType('navigation')[0];if(n&&n.type==='reload')return;\
const P=HTMLMediaElement.prototype,old=P.play,kinds=['mousedown','touchstart','keydown'];\
const free=()=>{{sessionStorage.kansoPlayed='{mark}';if(P.play===mine)P.play=old;removeEventListener('play',hold,true);for(const k of kinds)removeEventListener(k,press,true)}};\
const mine=function(){{if(!here()){{free();return old.call(this)}}return Promise.reject(new DOMException('play() was blocked','NotAllowedError'))}};P.play=mine;\
const hold=e=>{{if(!here())free();else if(e.target instanceof HTMLMediaElement)e.target.pause()}};addEventListener('play',hold,true);\
const press=e=>{{const t=e.composedPath()[0];if(!e.isTrusted||!(t instanceof Element))return;\
if(e.type==='keydown'?!e.ctrlKey&&!e.altKey&&!e.metaKey&&(e.code==='KeyK'||[' ','Enter','MediaPlayPause'].includes(e.key))&&!t.closest('input,textarea,[contenteditable=true]')\
:t.closest('a,.html5-video-player,ytmusic-player,ytmusic-player-bar,ytmusic-play-button-renderer'))free()}};\
for(const k of kinds)addEventListener(k,press,true)}})()"
    )
}

pub const LINKS_SCRIPT: &str = "(()=>{const o=[],k=[];for(const e of document.querySelectorAll('a[href],button,input:not([type=hidden]),textarea,select,summary,[role=button],[role=link],[role=tab],[contenteditable=true]')){\
const r=e.getBoundingClientRect();if(r.width<2||r.height<2||e.disabled)continue;\
if(e.checkVisibility&&!e.checkVisibility({visibilityProperty:true}))continue;\
const f=/^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName)||e.isContentEditable;\
let t=(f?(e.ariaLabel||e.placeholder||e.name||e.value):(e.innerText||e.ariaLabel||e.title||(e.querySelector('img')||{}).alt))||'';\
t=String(t).replace(/\\s+/g,' ').trim().slice(0,120);const u=e.tagName==='A'?e.href:'';if(!t&&!u)continue;\
const v=r.bottom>0&&r.top<innerHeight;o.push([k.length,t||u,u,f?1:0,v?1:0]);k.push(e);if(k.length>=1500)break}\
window.__kansoLinks=k;return o})()";

pub fn click_script(i: usize) -> String {
    format!(
        "(()=>{{const e=(window.__kansoLinks||[])[{i}];if(!e||!e.isConnected)return;e.scrollIntoView({{block:'nearest'}});e.focus();\
if(!/^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName)||/^(button|submit|checkbox|radio|reset|image|file)$/.test(e.type))if(!e.isContentEditable)e.click()}})()"
    )
}

pub fn take(f: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut p = PWSTR::null();
    if f(&mut p).is_err() {
        return String::new();
    }
    take_pwstr(p)
}

pub fn flag(f: impl FnOnce(*mut BOOL) -> Result<()>) -> bool {
    let mut b = BOOL(0);
    f(&mut b).is_ok() && b.as_bool()
}

type CreateFn = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut core::ffi::c_void, *mut core::ffi::c_void) -> HRESULT;

fn loader(dir: &Path) -> std::result::Result<CreateFn, String> {
    let p = dir.join("WebView2Loader.dll");
    if std::fs::read(&p).ok().as_deref() != Some(LOADER) {
        std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&p, LOADER)).map_err(|e| e.to_string())?;
    }
    unsafe {
        let m = LoadLibraryW(&HSTRING::from(p.as_path())).map_err(|e| e.message())?;
        let f = GetProcAddress(m, s!("CreateCoreWebView2EnvironmentWithOptions")).ok_or(tr!("Could not load the loader", "ローダーを読み込めません", "无法载入加载程序"))?;
        Ok(std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateFn>(f))
    }
}

pub fn create_environment(dir: &Path, args: &str) -> std::result::Result<(), String> {
    let create = loader(dir)?;
    let opts = CoreWebView2EnvironmentOptions::default();
    unsafe {
        opts.set_additional_browser_arguments(args.to_string());
        opts.set_are_browser_extensions_enabled(true);
    }
    let opts: ICoreWebView2EnvironmentOptions = opts.into();
    let done = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(|r, env| {
        post(Ev::EnvReady(match (r, env) {
            (Ok(()), Some(e)) => Ok(e),
            (Err(e), _) => Err(start_error(&e)),
            _ => Err(tr!("Could not start WebView2", "WebView2 を開始できません", "无法启动 WebView2").into()),
        }));
        Ok(())
    }));
    let data = HSTRING::from(dir.join("WebView").as_path());
    unsafe { create(PCWSTR::null(), PCWSTR(data.as_ptr()), opts.as_raw(), done.as_raw()) }
        .ok()
        .map_err(|e| start_error(&e))
}

pub fn mods() -> u8 {
    let down = |k| unsafe { GetKeyState(k) } < 0;
    (if down(VK_CONTROL.0 as i32) { CTRL } else { 0 })
        | (if down(VK_SHIFT.0 as i32) { SHIFT } else { 0 })
        | (if down(VK_MENU.0 as i32) { ALT } else { 0 })
}

pub struct PageOptions {
    pub dark: Option<bool>,
    pub save_passwords: bool,
    pub secret: bool,
    pub back: Option<(String, i32)>,
    pub still: Option<String>,
}

pub fn attach(id: Wid, ctl: &ICoreWebView2Controller, wv: &ICoreWebView2, keys: Rc<KeyMap>, o: &PageOptions) -> Result<()> {
    let mut t = 0i64;
    unsafe {
        let st = wv.Settings()?;
        st.SetIsStatusBarEnabled(true)?;
        if let Ok(s) = st.cast::<ICoreWebView2Settings4>() {
            let _ = s.SetIsPasswordAutosaveEnabled(o.save_passwords);
        }
        set_scheme(&wv, o.dark);
        let mut script = PAGE_SCRIPT.replace("@ADD@", tr!("Add to Kanso", "Kanso に追加", "添加至 Kanso"));
        script += THEATER_SCRIPT;
        if let Some((url, y)) = &o.back {
            script += ";";
            script += &return_script(url, *y);
        }
        if let Some(url) = &o.still {
            script += &still_script(url);
        }
        let script = wide(&script);
        let added = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |_, _| {
            post(Ev::Prepared(id));
            Ok(())
        }));
        wv.AddScriptToExecuteOnDocumentCreated(PCWSTR(script.as_ptr()), &added)?;

        wv.AddWebResourceRequestedFilter(windows::core::w!("https://www.youtube.com/embed/*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT)?;
        wv.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(|_, a| {
                use windows::core::w;
                let Some(a) = a else { return Ok(()) };
                let h = a.Request()?.Headers()?;
                if !flag(|b| h.Contains(w!("Referer"), b)) {
                    h.SetHeader(w!("Referer"), w!("https://kanso.browser/"))?;
                }
                Ok(())
            })),
            &mut t,
        )?;
        ctl.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, a| {
                let Some(a) = a else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                a.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                    return Ok(());
                }
                let mut vk = 0u32;
                a.VirtualKey(&mut vk)?;
                if let Some(act) = keys.get((mods(), vk as u16)) {
                    a.SetHandled(true)?;
                    post_tab(id.0, Ev::Act(act));
                }
                Ok(())
            })),
            &mut t,
        )?;
        ctl.add_GotFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                post(Ev::PageFocused(id));
                Ok(())
            })),
            &mut t,
        )?;
        ctl.add_ZoomFactorChanged(
            &ZoomFactorChangedEventHandler::create(Box::new(move |c, _| {
                let mut z = 1.0;
                if let Some(c) = c {
                    c.ZoomFactor(&mut z)?;
                }
                post(Ev::Zoom(id, z));
                Ok(())
            })),
            &mut t,
        )?;
        wv.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    let u = take(|p| a.Uri(p));
                    note_form(&a, &u);
                    if crate::secure::must_ask(&u) {
                        a.SetCancel(true)?;
                        post(Ev::Plain(id, u, flag(|b| a.IsRedirected(b))));
                        return Ok(());
                    }
                }
                post(Ev::NavStart(id));
                Ok(())
            })),
            &mut t,
        )?;
        wv.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    note_form(&a, &take(|p| a.Uri(p)));
                }
                Ok(())
            })),
            &mut t,
        )?;
        wv.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, a| {
                let ok = a.is_some_and(|a| flag(|b| a.IsSuccess(b)));
                post(Ev::NavDone(id, ok));
                Ok(())
            })),
            &mut t,
        )?;
        wv.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    post(Ev::Source(id, take(|p| w.Source(p))));
                }
                Ok(())
            })),
            &mut t,
        )?;
        wv.add_DocumentTitleChanged(
            &DocumentTitleChangedEventHandler::create(Box::new(move |w, _| {
                if let Some(w) = w {
                    post(Ev::Title(id, take(|p| w.DocumentTitle(p))));
                }
                Ok(())
            })),
            &mut t,
        )?;
        wv.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    let d = a.GetDeferral()?;
                    let user = flag(|b| a.IsUserInitiated(b));
                    post(Ev::NewWindow(id, NewWindow { args: a, deferral: d }, user, mods() & CTRL != 0));
                }
                Ok(())
            })),
            &mut t,
        )?;
        wv.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                post(Ev::CloseRequested(id));
                Ok(())
            })),
            &mut t,
        )?;
        wv.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |w, _| {
                let on = w.is_some_and(|w| flag(|b| w.ContainsFullScreenElement(b)));
                post(Ev::PageFullscreen(id, on));
                Ok(())
            })),
            &mut t,
        )?;
        wv.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, a| {
                let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if let Some(a) = a {
                    a.ProcessFailedKind(&mut k)?;
                    if k == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                        post(Ev::Crashed(id, true));
                    } else if k == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                        post(Ev::Crashed(id, false));
                    }
                }
                Ok(())
            })),
            &mut t,
        )?;
        wv.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, a| {
                if let Some(a) = a {
                    let msg = take(|p| a.TryGetWebMessageAsString(p));
                    if let Some(y) = msg.strip_prefix("kanso:at:").and_then(|y| y.parse().ok()) {
                        post(Ev::ReadAt(id, take(|p| a.Source(p)), y));
                        return Ok(());
                    }
                    match msg.as_str() {
                        "kanso:dirty" => post(Ev::Dirty(id)),
                        "kanso:middle" => post_tab(id.0, Ev::MiddleClick),
                        "kanso:store" if take(|p| a.Source(p)).starts_with(crate::webstore::HOME) => post(Ev::StoreAdd(id)),
                        "kanso:unstore" if take(|p| a.Source(p)).starts_with(crate::webstore::HOME) => post(Ev::StoreRemove(id)),
                        _ => {}
                    }
                }
                Ok(())
            })),
            &mut t,
        )?;
        if let Ok(w) = wv.cast::<ICoreWebView2_11>() {
            w.add_ContextMenuRequested(
                &ContextMenuRequestedEventHandler::create(Box::new(move |w, a| {
                    if let (Some(w), Some(a)) = (w, a) {
                        let _ = add_search(id, &w, &a);
                    }
                    Ok(())
                })),
                &mut t,
            )?;
        }
        if let Ok(w) = wv.cast::<ICoreWebView2_8>() {
            w.add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |w, _| {
                    let on = w
                        .and_then(|w| w.cast::<ICoreWebView2_8>().ok())
                        .is_some_and(|w| flag(|b| w.IsDocumentPlayingAudio(b)));
                    post(Ev::Audio(id, on));
                    Ok(())
                })),
                &mut t,
            )?;
        }
        if let Ok(w) = wv.cast::<ICoreWebView2_15>() {
            w.add_FaviconChanged(
                &FaviconChangedEventHandler::create(Box::new(move |w, _| {
                    let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
                    let src = take(|p| w.Source(p));
                    let got = GetFaviconCompletedHandler::create(Box::new(move |_, s| {
                        post(Ev::Favicon(id, src.clone(), s.map(|s| read_all(&s)).unwrap_or_default()));
                        Ok(())
                    }));
                    w.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &got)
                })),
                &mut t,
            )?;
        }
        if let Ok(w) = wv.cast::<ICoreWebView2_9>() {
            let _ = w.SetDefaultDownloadDialogCornerAlignment(COREWEBVIEW2_DEFAULT_DOWNLOAD_DIALOG_CORNER_ALIGNMENT_TOP_RIGHT);
            let _ = w.SetDefaultDownloadDialogMargin(windows::Win32::Foundation::POINT { x: 20, y: 8 });
        }
        let secret = o.secret;
        if let Ok(w) = wv.cast::<ICoreWebView2_4>() {
            let active: RefCell<Vec<(Vec<ICoreWebView2DownloadOperation>, Rc<Cell<bool>>)>> = RefCell::default();
            w.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |w, a| {
                    let Some(a) = a else { return Ok(()) };
                    let op = a.DownloadOperation()?;
                    post(Ev::Download(id, 1));
                    let running = Rc::new(Cell::new(true));
                    let old = {
                        let mut list = active.borrow_mut();
                        list.retain(|a| a.1.get());
                        let path = path_of(&op);
                        let a = list.iter_mut().find(|a| path.is_some() && a.0.last().and_then(path_of) == path);
                        if let Some((ops, on)) = a {
                            let old = ops.last().cloned();
                            ops.push(op.clone());
                            std::mem::replace(on, running.clone()).set(false);
                            post(Ev::Download(id, -1));
                            old
                        } else {
                            list.push((vec![op.clone()], running.clone()));
                            None
                        }
                    };
                    post_tab(id.0, Ev::DownloadNew(op.clone(), old, secret));
                    let state = running.clone();
                    let mut t = 0i64;
                    op.add_StateChanged(
                        &StateChangedEventHandler::create(Box::new(move |op, _| {
                            let mut s = COREWEBVIEW2_DOWNLOAD_STATE::default();
                            if let Some(op) = op {
                                op.State(&mut s)?;
                                let now = s == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                                if now != state.replace(now) {
                                    post(Ev::Download(id, if now { 1 } else { -1 }));
                                }
                            }
                            Ok(())
                        })),
                        &mut t,
                    )?;
                    if let Some(w) = w.filter(|_| !secret) {
                        let gone = op.clone();
                        let end = Box::new(move |taken| {
                            if taken {
                                post_tab(id.0, Ev::DownloadHanded(gone));
                                if running.replace(false) {
                                    post(Ev::Download(id, -1));
                                }
                            }
                        });
                        let _ = crate::hyper::offer(&w, &a, &op, crate::app::main_window(), crate::app::WM_HYPER, end);
                    }
                    Ok(())
                })),
                &mut t,
            )?;
        }
    }
    Ok(())
}

fn note_form(a: &ICoreWebView2NavigationStartingEventArgs, url: &str) {
    let sent = unsafe { a.RequestHeaders() }.is_ok_and(|h| flag(|b| unsafe { h.Contains(windows::core::w!("Content-Type"), b) }));
    if sent {
        crate::hyper::note_form(url);
    }
}

pub struct NewWindow {
    pub args: ICoreWebView2NewWindowRequestedEventArgs,
    pub deferral: ICoreWebView2Deferral,
}

impl NewWindow {
    pub fn url(&self) -> String {
        take(|p| unsafe { self.args.Uri(p) })
    }

    pub fn finish(self, target: Option<&ICoreWebView2>) {
        unsafe {
            if let Some(w) = target {
                let _ = self.args.SetNewWindow(w);
            }
            let _ = self.args.SetHandled(true);
            let _ = self.deferral.Complete();
        }
    }
}

fn read_all(s: &windows::Win32::System::Com::IStream) -> Vec<u8> {
    let (mut v, mut buf) = (vec![], [0u8; 4096]);
    loop {
        let mut n = 0;
        let r = unsafe { s.Read(buf.as_mut_ptr() as *mut _, buf.len() as u32, Some(&mut n)) };
        if r.is_err() || n == 0 || v.len() > 4 << 20 {
            return v;
        }
        v.extend_from_slice(&buf[..n as usize]);
    }
}

fn add_search(id: Wid, wv: &ICoreWebView2, a: &ICoreWebView2ContextMenuRequestedEventArgs) -> Result<()> {
    unsafe {
        let target = a.ContextMenuTarget()?;
        let env: ICoreWebView2Environment9 = wv.cast::<ICoreWebView2_2>()?.Environment()?.cast()?;
        let list = a.MenuItems()?;
        let make = |label: String, ev: Box<dyn Fn() -> Ev>| -> Result<ICoreWebView2ContextMenuItem> {
            let item = env.CreateContextMenuItem(&HSTRING::from(label), None, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND)?;
            let mut t = 0;
            item.add_CustomItemSelected(
                &CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                    post(ev());
                    Ok(())
                })),
                &mut t,
            )?;
            Ok(item)
        };
        let find = |name: &str| {
            let mut n = 0;
            let _ = list.Count(&mut n);
            (0..n).find(|i| list.GetValueAtIndex(*i).is_ok_and(|m| take(|p| m.Name(p)) == name))
        };
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND::default();
        target.Kind(&mut kind)?;
        if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_PAGE && !flag(|b| target.IsEditable(b)) {
            let label = if crate::translate::is_on(id.0) {
                tr!("Show the original page", "元の言葉に戻す", "显示原文")
            } else {
                tr!("Translate this page", "このページを翻訳する", "翻译此网页")
            };
            let item = make(label.into(), Box::new(move || Ev::TranslatePage(id)))?;
            list.InsertValueAtIndex(find("reload").map_or(0, |i| i + 1), &item)?;
        }
        if !flag(|b| target.HasSelection(b)) {
            return Ok(());
        }
        let full = take(|p| target.SelectionText(p));
        let text = search::selected(&full);
        if text.is_empty() {
            return Ok(());
        }
        let short = search::shorten(&text, 20).replace('&', "&&");
        let label = trf!("Search for “{short}”", "「{short}」を検索する", "搜索“{short}”");
        let item = make(label, Box::new(move || Ev::SearchText(id, text.clone())))?;
        let at = find("copy").map_or(0, |i| i + 1);
        list.InsertValueAtIndex(at, &item)?;
        let label = trf!("Translate “{short}”", "「{short}」を翻訳する", "翻译“{short}”");
        let item = make(label, Box::new(move || Ev::TranslateText(id, full.clone())))?;
        list.InsertValueAtIndex(at + 1, &item)
    }
}

pub fn run_script(wv: &ICoreWebView2, js: &str, done: impl FnOnce(String) + 'static) {
    let js = wide(js);
    let h = ExecuteScriptCompletedHandler::create(Box::new(move |_, json| {
        done(json);
        Ok(())
    }));
    unsafe {
        let _ = wv.ExecuteScript(PCWSTR(js.as_ptr()), &h);
    }
}

pub fn set_scheme(wv: &ICoreWebView2, dark: Option<bool>) {
    let v = match dark {
        Some(true) => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
        Some(false) => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
        None => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
    };
    if let Ok(p) = unsafe { wv.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) } {
        unsafe {
            let _ = p.SetPreferredColorScheme(v);
        }
    }
}

pub fn set_save_passwords(wv: &ICoreWebView2, on: bool) {
    unsafe {
        if let Ok(s) = wv.Settings().and_then(|s| s.cast::<ICoreWebView2Settings4>()) {
            let _ = s.SetIsPasswordAutosaveEnabled(on);
        }
    }
}

pub fn collect(wv: &ICoreWebView2) {
    let h = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe {
        let _ = wv.CallDevToolsProtocolMethod(windows::core::w!("HeapProfiler.collectGarbage"), windows::core::w!("{}"), &h);
    }
}

pub fn trim(wv: &ICoreWebView2) {
    use windows::core::w;
    for (name, args) in [
        (w!("Memory.simulatePressureNotification"), w!("{\"level\":\"critical\"}")),
        (w!("HeapProfiler.collectGarbage"), w!("{}")),
    ] {
        let h = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        unsafe {
            let _ = wv.CallDevToolsProtocolMethod(name, args, &h);
        }
    }
}

pub fn suspend(id: Wid, wv: &ICoreWebView2) {
    if let Ok(w) = wv.cast::<ICoreWebView2_3>() {
        let h = TrySuspendCompletedHandler::create(Box::new(move |_, ok| {
            post(Ev::Suspended(id, ok));
            Ok(())
        }));
        unsafe {
            let _ = w.TrySuspend(&h);
        }
    }
}

pub fn missing() -> &'static str {
    tr!("Microsoft WebView2, which Kanso needs to show pages, is not installed", "ページの表示に必要な、Microsoft の「WebView2」が入っていません", "未安装显示页面所需的 Microsoft WebView2")
}
pub const GET_WEBVIEW: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";

pub fn start_error(e: &windows::core::Error) -> String {
    if e.code().0 as u32 == 0x8007_139F {
        return tr!("An older Kanso is still running. Close all Kanso windows and open it again", "前の版の Kanso が動いています。Kanso のウィンドウをすべて閉じて、開き直してください", "旧版 Kanso 仍在运行。请关闭所有 Kanso 窗口后重新打开").into();
    }
    if e.code().0 as u32 == 0x8007_0002 {
        return missing().into();
    }
    e.message()
}

fn extension_profile(wv: &ICoreWebView2) -> Result<ICoreWebView2Profile7> {
    unsafe { wv.cast::<ICoreWebView2_13>()?.Profile()?.cast() }
}

pub fn add_extension(wv: &ICoreWebView2, dir: &Path, done: impl FnOnce(std::result::Result<String, String>) + 'static) -> Result<()> {
    let h = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |r, e| {
        done(match (r, e) {
            (Ok(()), Some(e)) => Ok(take(|p| unsafe { e.Id(p) })),
            (Err(e), _) => Err(e.message()),
            _ => Err(tr!("Could not add", "追加できません", "无法添加").into()),
        });
        Ok(())
    }));
    unsafe { extension_profile(wv)?.AddBrowserExtension(&HSTRING::from(dir), &h) }
}

pub fn remove_extension(wv: &ICoreWebView2, id: String, done: impl FnOnce(bool) + 'static) -> Result<()> {
    let h = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |r, list| {
        let (Ok(()), Some(list)) = (r, list) else {
            done(false);
            return Ok(());
        };
        let mut n = 0u32;
        unsafe {
            let _ = list.Count(&mut n);
            let hit = (0..n).filter_map(|i| list.GetValueAtIndex(i).ok()).find(|e| take(|p| e.Id(p)) == id);
            let Some(e) = hit else {
                done(true);
                return Ok(());
            };
            e.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(move |r| {
                done(r.is_ok());
                Ok(())
            })))
        }
    }));
    unsafe { extension_profile(wv)?.GetBrowserExtensions(&h) }
}

pub fn process_ids(env: &ICoreWebView2Environment) -> Vec<u32> {
    let mut v = vec![];
    unsafe {
        let Ok(list) = env.cast::<ICoreWebView2Environment8>().and_then(|e| e.GetProcessInfos()) else { return v };
        let mut n = 0u32;
        let _ = list.Count(&mut n);
        for i in 0..n {
            let mut pid = 0i32;
            if let Ok(p) = list.GetValueAtIndex(i)
                && p.ProcessId(&mut pid).is_ok()
            {
                v.push(pid as u32);
            }
        }
    }
    v
}
