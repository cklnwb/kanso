use crate::books::{self, Bookmark};
use crate::ext::{self, Added, Found};
use crate::favicon::Icons;
use crate::secure::{self, Probe};
use crate::keys::{Action, KeyMap};
use crate::lang;
use crate::float;
use crate::drawer;
use crate::layout::{Axis, Node, Rc4, Side, TabId, tab_page, tab_widths};
use crate::picker;
use crate::settings;
use crate::setup;
use crate::shelf;
use crate::popup;
use crate::palette::{Item, Link, Mode, Move, Palette, Source, TabInfo, What};
use crate::search;
use crate::store::{Config, Profile, mix, SavedTab, Session, Startup, Store, now, read_json, site_in, write_safely};
use crate::ui::{Colors, Font, Icon, Painter, cref, paint, rect, start_gdiplus, text_width, wide};
use crate::address::Address;
use crate::downloads::Downloads;
use crate::icons::{self, Shape};
use crate::taskbar;
use crate::browser;
use crate::groups::{self, Group};
use crate::maker;
use crate::menu;
use crate::news;
use crate::theme;
use crate::update;
use crate::vault;
use crate::video;
use crate::webstore;
use crate::web::{self, NewWindow, PageOptions};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, GetFocus, ReleaseCapture, SetCapture, SetFocus, VK_LBUTTON, GetLastInputInfo, LASTINPUTINFO, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, PCWSTR, w};

pub type Wid = (TabId, u32);

pub enum Ev {
    EnvReady(Result<ICoreWebView2Environment, String>),
    Controller(Wid, Result<ICoreWebView2Controller, String>),
    NavStart(Wid),
    Plain(Wid, String, bool),
    Probed(Wid, String, Probe),
    NavDone(Wid, bool),
    Source(Wid, String),
    Title(Wid, String),
    Audio(Wid, bool),
    Zoom(Wid, f64),
    Favicon(Wid, String, Vec<u8>),
    IconsReady,
    NewWindow(Wid, NewWindow, bool, bool),
    CloseRequested(Wid),
    PageFullscreen(Wid, bool),
    PageFocused(Wid),
    Dirty(Wid),
    Video(Wid, String, u64, bool),
    Prepared(Wid),
    ReadAt(Wid, String, i32),
    MiddleClick,
    StoreAdd(Wid),
    StoreRemove(Wid),
    StoreDone(Option<(PathBuf, String)>, String),
    Download(Wid, i32),
    DownloadNew(webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation, bool),
    DownloadHanded(webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadOperation),
    Suspended(Wid, bool),
    Crashed(Wid, bool),
    Links(Wid, String),
    Act(Action),
    PaletteInput,
    PaletteMove(i32),
    PaletteEnter(u8),
    PaletteDelete,
    PaletteClick(i32, i32),
    PaletteHover(i32),
    PaletteWheel(i32, i32),
    PaletteClose,
    AddrEnter(u8),
    AddrClose,
    AddrBlur,
    PaletteBlur,
    Resized,
    Moved,
    Activated(bool),
    Dpi(u32),
    Click(i32, i32),
    Release(i32, i32),
    Mouse(i32, i32, bool),
    MouseLeave,
    MiddleUp(i32, i32),
    AltClick(i32, i32),
    RightUp(i32, i32),
    Typed(u16),
    Enter,
    CtrlEnter,
    BookCmd(u32, Vec<usize>),
    BookMenu(i32, i32, Vec<usize>),
    OpenMark(String, How),
    SearchText(Wid, String),
    TranslateText(Wid, String),
    TranslatePage(Wid),
    TranslateFound(Wid, u32, String),
    TranslateDone(Wid, u32, std::result::Result<String, &'static str>),
    TranslateMore,
    DownloadTick,
    Wheel(i32),
    FloatClick(TabId, bool),
    Tick,
    Cover,
    LoadTick,
    Say(&'static str),
    Import(PathBuf),
    BookPick,
    ShelfOpen(String),
    ShelfSave(Vec<Bookmark>),
    ShelfClose,
    DrawerSave(Vec<Bookmark>),
    MarkOver(Option<(Vec<usize>, i32, i32)>),
    MarkDrop(Vec<usize>, i32, i32),
    ExtFolder(PathBuf),
    ExtAdded(PathBuf, String, Result<String, String>),
    ExtRemoved(String, bool),
    AdBlockReady(Result<webstore::Fetched, String>),
    OpenExternal(String),
    Setting(settings::Id, settings::Change),
    News(Option<String>),
    SettingsClose,
    ThemeMade(Option<String>),
    Menu(menu::Pick),
    Taskbar,
    Dragged,
    Grip,
    Quit,
    Shut(Vec<TabId>),
}

#[derive(Clone, Copy, PartialEq)]
enum At {
    Win(HWND),
    Tab(TabId),
}

impl Ev {
    fn tab(&self) -> Option<TabId> {
        use Ev::*;
        match self {
            Controller(w, _) | NavStart(w) | Plain(w, ..) | Probed(w, ..) | NavDone(w, _) | Source(w, _) | Title(w, _) | Audio(w, _)
            | Zoom(w, _) | Favicon(w, ..) | NewWindow(w, ..) | CloseRequested(w) | PageFullscreen(w, _) | PageFocused(w) | Dirty(w)
            | Video(w, ..) | Prepared(w) | ReadAt(w, ..) | StoreAdd(w) | StoreRemove(w) | Download(w, _) | Suspended(w, _)
            | Crashed(w, _) | Links(w, _) | SearchText(w, _) | TranslateText(w, _)
            | TranslatePage(w) | TranslateFound(w, ..) | TranslateDone(w, ..) => Some(w.0).filter(|_| *w != HELPER),
            _ => None,
        }
    }

    fn anywhere(&self) -> bool {
        use Ev::*;
        matches!(self, Controller(..) | EnvReady(_) | IconsReady | StoreDone(..) | DownloadNew(..) | DownloadHanded(_) | ExtAdded(..) | ExtRemoved(..) | AdBlockReady(_))
    }

    fn quiet(&self) -> bool {
        use Ev::*;
        matches!(self, Mouse(..) | MouseLeave | Moved | Resized | Tick | LoadTick | DownloadTick | Cover | Activated(_) | ReadAt(..) | Dirty(_) | PaletteHover(_) | MarkOver(_) | Zoom(..))
    }
}

thread_local! {
    static APPS: RefCell<Vec<App>> = const { RefCell::new(vec![]) };
    static QUEUE: RefCell<VecDeque<(At, Ev)>> = const { RefCell::new(VecDeque::new()) };
    static MENU: RefCell<Option<Menu>> = const { RefCell::new(None) };
    static REPORT: RefCell<Option<String>> = const { RefCell::new(None) };
    static MAIN: Cell<HWND> = const { Cell::new(NO_WINDOW) };
    static CUR: Cell<HWND> = const { Cell::new(NO_WINDOW) };
    static HOLDER: Cell<HWND> = const { Cell::new(NO_WINDOW) };
    static DRAG: Cell<HWND> = const { Cell::new(NO_WINDOW) };
    static DOCKED: Cell<HWND> = const { Cell::new(NO_WINDOW) };
    static WINDOWS: Cell<usize> = const { Cell::new(0) };
    static NEXT: Cell<TabId> = const { Cell::new(1) };
    static BUTTON_READY: Cell<u32> = Cell::new(unsafe { RegisterWindowMessageW(w!("TaskbarButtonCreated")) });
    static BG: Cell<COLORREF> = const { Cell::new(COLORREF(0)) };
    static KEYS: RefCell<Rc<KeyMap>> = RefCell::new(Rc::default());
    static LEFT: RefCell<Vec<Left>> = const { RefCell::new(vec![]) };
}

struct Left {
    wid: Wid,
    secret: bool,
    downloads: i32,
    ctl: ICoreWebView2Controller,
}

fn let_go(wid: Wid, secret: bool, downloads: i32, ctl: ICoreWebView2Controller) {
    unsafe {
        if downloads <= 0 {
            let _ = ctl.Close();
            return;
        }
        let _ = ctl.SetIsVisible(false);
        if let Ok(w) = ctl.CoreWebView2().and_then(|w| w.cast::<ICoreWebView2_8>()) {
            let _ = w.SetIsMuted(true);
        }
    }
    LEFT.with_borrow_mut(|l| l.push(Left { wid, secret, downloads, ctl }));
}

fn left_counts(wid: Wid, d: i32) {
    let done = LEFT.with_borrow_mut(|l| {
        let i = l.iter().position(|x| x.wid == wid)?;
        l[i].downloads += d;
        (l[i].downloads <= 0).then(|| l.remove(i))
    });
    if let Some(x) = done {
        let _ = unsafe { x.ctl.Close() };
    }
}

fn close_left(open: bool, secret: bool) {
    let gone: Vec<Left> = LEFT.with_borrow_mut(|l| l.extract_if(.., |x| if x.secret { secret } else { open }).collect());
    for x in gone {
        let _ = unsafe { x.ctl.Close() };
    }
}

const NO_WINDOW: HWND = HWND(std::ptr::null_mut());

const WM_QUEUE: u32 = WM_APP + 1;
const WM_PICK: u32 = WM_APP + 3;
const WM_REPORT: u32 = WM_APP + 4;
const WM_MENU: u32 = WM_APP + 5;
const WM_STORE: u32 = WM_APP + 6;
const WM_ICON: u32 = WM_APP + 7;
const WM_AD_BLOCK: u32 = WM_APP + 8;
const WM_PROBE: u32 = WM_APP + 9;
const WM_DRAG: u32 = WM_APP + 10;
const WM_UPDATE: u32 = WM_APP + 11;
const WM_SHUT: u32 = WM_APP + 12;
pub const WM_HYPER: u32 = WM_APP + 13;
const WM_NOTIFY_CLICK: u32 = WM_APP + 14;
const WM_TRANSLATE: u32 = WM_APP + 15;
const TIMER: usize = 1;
const SECRET: [u8; 3] = [0x5F, 0x4B, 0x8B];
const FOCUS_TIMER: usize = 2;

pub fn post(e: Ev) {
    send(At::Win(CUR.get()), e);
}

pub fn post_to(hwnd: HWND, e: Ev) {
    send(At::Win(hwnd), e);
}

pub fn post_tab(id: TabId, e: Ev) {
    send(At::Tab(id), e);
}

pub fn post_from(hwnd: HWND, e: Ev) {
    post_to(owner(hwnd), e);
}

fn owner(hwnd: HWND) -> HWND {
    unsafe {
        let root = GetAncestor(hwnd, GA_ROOT);
        GetWindow(root, GW_OWNER).ok().filter(|h| !h.is_invalid()).unwrap_or(root)
    }
}

fn send(at: At, e: Ev) {
    let at = e.tab().map_or(at, At::Tab);
    QUEUE.with_borrow_mut(|q| q.push_back((at, e)));
    wake();
}

fn wake() {
    unsafe {
        let _ = PostMessageW(Some(MAIN.get()), WM_QUEUE, WPARAM(0), LPARAM(0));
    }
}

pub fn main_window() -> HWND {
    MAIN.get()
}

fn next_id() -> TabId {
    NEXT.replace(NEXT.get() + 1)
}

fn drain() {
    APPS.with(|a| {
        let Ok(mut apps) = a.try_borrow_mut() else { return };
        while !apps.is_empty()
            && let Some((at, e)) = QUEUE.with_borrow_mut(|q| q.pop_front())
        {
            let i = match at {
                At::Tab(id) => apps.iter().position(|a| a.tabs.iter().any(|t| t.id == id)).unwrap_or(0),
                At::Win(h) => match apps.iter().position(|a| a.hwnd == h) {
                    Some(i) => i,
                    None if e.anywhere() => 0,
                    None => continue,
                },
            };
            step(&mut apps, i, e);
        }
    });
}

fn with<R>(hwnd: HWND, f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APPS.with(|a| {
        let mut apps = a.try_borrow_mut().ok()?;
        let i = apps.iter().position(|a| a.hwnd == hwnd)?;
        enter(&mut apps, i);
        Some(f(&mut apps[i]))
    })
}

fn enter(apps: &mut [App], i: usize) {
    let to = apps[i].hwnd;
    CUR.set(to);
    let from = HOLDER.replace(to);
    if from == to {
        return;
    }
    if let Some(j) = apps.iter().position(|a| a.hwnd == from)
        && let Ok([a, b]) = apps.get_disjoint_mut([i, j])
    {
        a.trade(b);
    }
    let a = &mut apps[i];
    let rev = a.store.rev.get();
    if std::mem::replace(&mut a.book_rev, rev) != rev {
        a.renaming.clear();
        a.naming = None;
        a.grab = None;
        a.load_sites();
    }
}

fn step(apps: &mut Vec<App>, i: usize, e: Ev) {
    match e {
        Ev::Dragged => return dock(apps, i),
        Ev::ThemeMade(new) => {
            for j in 0..apps.len() {
                enter(apps, j);
                let b = &mut apps[j];
                let n = new.clone().unwrap_or_else(|| theme::load(&b.store.dir, &b.cfg.theme));
                b.apply_theme(&n);
                b.theme = n;
            }
            if !theme::save(&apps[i].store.dir, &apps[i].theme) {
                apps[i].say(tr!("Could not save the theme", "テーマを保存できませんでした", "无法保存主题"));
            }
            return;
        }
        Ev::EnvReady(Err(m)) => {
            for j in 0..apps.len() {
                enter(apps, j);
                apps[j].handle(Ev::EnvReady(Err(m.clone())));
            }
            return;
        }
        Ev::OpenExternal(u) if apps[i].secret => {
            match apps.iter().position(|a| !a.secret) {
                Some(j) => step(apps, j, Ev::OpenExternal(u)),
                None => {
                    spawn(apps, i, false);
                    let j = apps.len() - 1;
                    if !apps[j].secret {
                        step(apps, j, Ev::OpenExternal(u));
                    }
                }
            }
            return;
        }
        _ => {}
    }
    enter(apps, i);
    let passwords = matches!(e, Ev::Setting(settings::Id::SavePasswords, _));
    let fresh = !e.quiet() || matches!(e, Ev::Tick);
    let words = matches!(e, Ev::Setting(settings::Id::Language, _));
    let (quiet, env) = (e.quiet(), matches!(e, Ev::EnvReady(_)));
    apps[i].alone = apps.len() == 1;
    apps[i].last = !apps.iter().enumerate().any(|(j, a)| j != i && !a.secret);
    apps[i].others = others(apps, i);
    apps[i].handle(e);
    if std::mem::take(&mut apps[i].gone) {
        return remove(apps, i);
    }
    if let Some((id, p)) = apps[i].tear.take() {
        return tear(apps, i, id, p);
    }
    if let Some(secret) = apps[i].spawn.take() {
        return spawn(apps, i, secret);
    }
    if fresh {
        apps[i].refresh_settings();
    }
    apps[i].refresh_shelf(false);
    apps[i].sync_float();
    if apps.len() > 1 && !quiet {
        share(apps, i, env);
    }
    if words {
        for a in apps.iter() {
            a.update_caption();
            a.redraw();
        }
    }
    if passwords {
        apps.iter().for_each(|a| a.apply_save_passwords());
    }
}

fn others(apps: &[App], i: usize) -> (bool, bool) {
    let lives = |a: &App| a.tabs.iter().any(|t| t.held());
    let rest = || apps.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, a)| a);
    (rest().any(lives), rest().any(|a| a.secret && lives(a)))
}

fn share(apps: &mut [App], i: usize, env: bool) {
    let a = &apps[i];
    let page = (a.cfg.general.new_tab.clone(), a.cfg.general.shortcuts, a.cfg.general.tabs.clone());
    let (theme, font, two, marks, trying) = (a.theme.clone(), (a.font_name.clone(), a.font_size), a.two_rows, a.marks, a.trying || a.trying_font);
    for j in (0..apps.len()).filter(|j| *j != i) {
        let g = &mut apps[j].cfg.general;
        let paged = (&g.new_tab, g.shortcuts, &g.tabs) != (&page.0, page.1, &page.2);
        (g.new_tab, g.shortcuts, g.tabs) = page.clone();
        let b = &apps[j];
        let (t, f, rows) = (!trying && b.theme != theme, !trying && (&b.font_name, b.font_size) != (&font.0, font.1), b.two_rows != two || b.marks != marks);
        if !(t || f || rows || env || paged) {
            b.redraw();
            continue;
        }
        enter(apps, j);
        let b = &mut apps[j];
        if t {
            b.theme = theme.clone();
            b.apply_theme(&theme);
        }
        if f {
            (b.font_name, b.font_size) = font.clone();
            b.apply_font(&font.0);
        }
        (b.two_rows, b.marks) = (two, marks);
        if paged {
            b.load_sites();
        }
        b.arrange();
    }
}

fn remove(apps: &mut Vec<App>, i: usize) {
    let hwnd = apps[i].hwnd;
    if apps.len() == 1 {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return;
    }
    let j = if i == 0 { 1 } else { 0 };
    enter(apps, j);
    let b = &mut apps[j];
    if let Page::Live { ctl, .. } = &b.helper {
        unsafe {
            let _ = ctl.SetParentWindow(b.hwnd);
        }
    }
    LEFT.with_borrow(|l| {
        for x in l {
            let _ = unsafe { x.ctl.SetParentWindow(b.hwnd) };
        }
    });
    if MAIN.get() == hwnd {
        MAIN.set(b.hwnd);
        wake();
    }
    b.saved.retain(|s| s.0 != hwnd.0 as isize);
    b.save = true;
    let old = apps.remove(i);
    if old.secret && !apps.iter().any(|a| a.secret) {
        apps.iter_mut().for_each(|a| a.downloads.end_secret());
    }
    if DRAG.get() != hwnd {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

fn tear(apps: &mut Vec<App>, i: usize, id: TabId, p: POINT) {
    let size = apps[i].normal_size();
    let a = &mut apps[i];
    let hwnd = if a.listed().count() == 1 {
        unsafe {
            if IsZoomed(a.hwnd).as_bool() {
                let _ = ShowWindow(a.hwnd, SW_RESTORE);
            }
        }
        a.place_under(p, size);
        a.hwnd
    } else {
        let look = a.session();
        let blank = Tab::new(next_id(), String::new(), String::new());
        let old = blank.id;
        let Ok(mut b) = (unsafe { a.sibling(&look, vec![blank], None) }) else { return a.say(tr!("Could not create the window", "ウィンドウを作れませんでした", "无法创建窗口")) };
        b.two_rows = a.two_rows;
        let Some(t) = a.take_tab(id) else { return };
        a.redraw();
        let hwnd = b.hwnd;
        apps.push(b);
        let j = apps.len() - 1;
        enter(apps, j);
        let b = &mut apps[j];
        b.adopt(t, 0);
        b.drop_tab(old);
        b.place_under(p, size);
        unsafe { reveal(hwnd, false) };
        hwnd
    };
    unsafe {
        let _ = SetForegroundWindow(hwnd);
        let _ = PostMessageW(Some(hwnd), WM_DRAG, WPARAM(0), LPARAM(0));
    }
}

fn spawn(apps: &mut Vec<App>, i: usize, secret: bool) {
    let a = &mut apps[i];
    let mut look = a.session();
    look.groups.clear();
    if let Some([x, y, w, h]) = look.window {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            let _ = GetMonitorInfoW(MonitorFromWindow(a.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
        }
        let (d, m) = (a.bar.lh * 3 / 2, mi.rcWork);
        let next = |v: i32, n: i32, from: i32, to: i32| if v + d + n > to { from } else { v + d };
        look.window = Some([next(x, w, m.left, m.right), next(y, h, m.top, m.bottom), w, h]);
    }
    let blank = Tab::new(next_id(), String::new(), String::new());
    let Ok(mut b) = (unsafe { a.sibling(&look, vec![blank], None) }) else { return a.say(tr!("Could not create the window", "ウィンドウを作れませんでした", "无法创建窗口")) };
    (b.two_rows, b.secret) = (a.two_rows, secret);
    let hwnd = b.hwnd;
    apps.push(b);
    let j = apps.len() - 1;
    enter(apps, j);
    apps[j].load_sites();
    apps[j].update_caption();
    apps[j].save = true;
    unsafe {
        put_back(hwnd, &look);
        reveal(hwnd, look.maximized);
        let _ = SetForegroundWindow(hwnd);
    }
}

fn dock(apps: &mut Vec<App>, i: usize) {
    let hwnd = apps[i].hwnd;
    if DRAG.get() != hwnd || apps[i].listed().count() != 1 {
        return;
    }
    let p = cursor();
    let Some(j) = below(hwnd, p).and_then(|h| apps.iter().position(|a| a.hwnd == h)) else { return };
    let mut c = p;
    unsafe {
        let _ = ScreenToClient(apps[j].hwnd, &mut c);
    }
    if apps[i].secret != apps[j].secret {
        return;
    }
    enter(apps, j);
    let b = &apps[j];
    let strip = b.areas().strip;
    if b.fullscreen.is_some() || !b.rows(strip).0.contains(c.x, c.y) || c.x >= b.caption_buttons(strip)[0].1.x {
        return;
    }
    let to = b.hwnd;
    let at = b.tab_rects(strip).into_iter().filter(|(_, r)| c.x >= r.x + r.w / 2).last();
    let at = at.and_then(|(id, _)| b.tabs.iter().position(|t| t.id == id)).map_or_else(
        || b.tab_row(strip).tabs.first().and_then(|f| b.tabs.iter().position(|t| t.id == f.0)).unwrap_or(b.tabs.len()),
        |k| k + 1,
    );
    let Some(k) = apps[i].tabs.iter().position(|t| !t.blank()) else { return };
    let t = apps[i].tabs.remove(k);
    let id = t.id;
    apps[j].adopt(t, at);
    remove(apps, i);
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
        SendMessageW(hwnd, WM_CANCELMODE, None, None);
        let _ = SetForegroundWindow(to);
    }
    DOCKED.set(to);
    let Some(j) = apps.iter().position(|a| a.hwnd == to) else { return };
    enter(apps, j);
    let b = &mut apps[j];
    (b.press, b.hot, b.grip, b.carried) = (Hit::Tab(id), Hit::Tab(id), Some((c.x, c.y)), true);
    b.redraw();
}

fn below(hwnd: HWND, p: POINT) -> Option<HWND> {
    let mut h = hwnd;
    unsafe {
        while let Ok(next) = GetWindow(h, GW_HWNDNEXT) {
            h = next;
            let glass = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOREDIRECTIONBITMAP.0;
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & glass != 0 {
                continue;
            }
            let (mut r, mut cloaked) = (RECT::default(), 0u32);
            let _ = GetWindowRect(h, &mut r);
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4);
            if cloaked == 0 && PtInRect(&r, p).as_bool() {
                return Some(h);
            }
        }
    }
    None
}

fn follow(hwnd: HWND) {
    let (from, mut r, mut m) = (cursor(), RECT::default(), MSG::default());
    unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
        SetCapture(hwnd);
        while GetCapture() == hwnd && button() {
            if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                PostQuitMessage(m.wParam.0 as i32);
                break;
            }
            if m.hwnd == hwnd && m.message == WM_MOUSEMOVE {
                let p = cursor();
                let _ = SetWindowPos(hwnd, None, r.left + p.x - from.x, r.top + p.y - from.y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                post_to(hwnd, Ev::Dragged);
                continue;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if GetCapture() == hwnd {
            let _ = ReleaseCapture();
        }
    }
}

fn cursor() -> POINT {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

fn button() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_RBUTTON};
    unsafe {
        let k = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(k.0 as i32) < 0
    }
}

const MENU_TAB: u32 = 1;
const MENU_SPLIT: u32 = 2;
const MENU_RENAME: u32 = 3;
const MENU_DELETE: u32 = 4;
const MENU_FOLDER: u32 = 5;
const MENU_OUT: u32 = 6;
const MENU_HIDE: u32 = 8;
const MENU_MANAGE: u32 = 13;
const MENU_UNPIN: u32 = 9;
const MENU_EXT: u32 = 10;
const MENU_URL: u32 = 12;

struct Menu {
    at: POINT,
    items: Vec<(u32, &'static str)>,
    path: Vec<usize>,
    confirm: Option<String>,
}

struct Grab {
    paths: Vec<Vec<usize>>,
    from: (i32, i32),
    moved: bool,
    to: Option<Drop>,
}

struct Drop {
    parent: Vec<usize>,
    at: usize,
    row: usize,
    side: i32,
}

enum Job {
    Add(PathBuf, String),
    Remove(String),
}

const HELPER: Wid = (0, 0);

const TARGETS: [u64; 7] = [0, 50, 100, 150, 200, 300, 500];
const LIMITS: [u64; 9] = [0, 200, 300, 400, 500, 750, 1000, 1500, 2000];
const SUSPENDS: [u64; 7] = [0, 10, 30, 60, 180, 300, 600];
const DISCARDS: [u64; 7] = [0, 5, 10, 15, 30, 60, 120];
const FONT_SIZES: (f32, f32) = (8.0, 20.0);
const TRIM_GAP: u64 = 60;
const GIVE_GAP: u64 = 30;
const GIVE_GAP_MAX: u64 = 900;
const GIVE_IDLE: u32 = 3000;
const SETTLE: u64 = 8;
const AWAY_DISCARD: u64 = 120;
const SITES: usize = 8;
const TAB_MENU: usize = 25;
const COVER_TIMER: usize = 3;
const LOAD_TIMER: usize = 4;
const TRANSLATE_TIMER: usize = 5;
const DOWNLOAD_TIMER: usize = 6;
const LOAD_GIVE: u32 = 1000;

#[derive(Default)]
enum Page {
    #[default]
    None,
    Creating,
    Live { ctl: ICoreWebView2Controller, wv: ICoreWebView2 },
}

struct Tab {
    id: TabId,
    generation: u32,
    url: String,
    title: String,
    page: Page,
    pending: Option<NewWindow>,
    loading: bool,
    suspended: bool,
    suspending: bool,
    audio: bool,
    dirty: bool,
    downloads: i32,
    zoom: f64,
    icon: Option<Icon>,
    icon_png: Vec<u8>,
    error: Option<String>,
    probing: Option<String>,
    warn: Option<String>,
    raised: Option<(String, Instant)>,
    hidden: Option<Instant>,
    settle: Option<Instant>,
    seen: u64,
    recorded: String,
    at: (String, i32),
    pinned: bool,
    stay: bool,
    group: u32,
    translate: Option<Translate>,
}

struct Translate {
    site: String,
    turn: u32,
    busy: bool,
    told: bool,
}

fn site_of(url: &str) -> String {
    let h = search::host(url);
    h.strip_prefix("www.").unwrap_or(h).to_string()
}

impl Tab {
    fn new(id: TabId, url: String, title: String) -> Self {
        Tab {
            id, generation: 0, url, title, page: Page::None, pending: None, loading: false, suspended: false,
            suspending: false, audio: false, dirty: false, downloads: 0, zoom: 1.0, icon: None, icon_png: vec![],
            error: None, probing: None, warn: None, raised: None, hidden: Some(Instant::now()), settle: None, seen: 0, recorded: String::new(), at: (String::new(), 0), pinned: false, stay: false, group: 0, translate: None,
        }
    }
    fn wid(&self) -> Wid {
        (self.id, self.generation)
    }
    fn is_start(&self) -> bool {
        self.url.is_empty() && matches!(self.page, Page::None) && self.pending.is_none()
    }
    fn blank(&self) -> bool {
        self.is_start() && self.error.is_none()
    }
    fn name(&self) -> &str {
        if !self.title.is_empty() {
            &self.title
        } else if self.url.is_empty() {
            tr!("Home", "ホーム", "主页")
        } else {
            search::pretty(&self.url)
        }
    }
    fn held(&self) -> bool {
        !matches!(self.page, Page::None)
    }

    fn live(&self) -> Option<(&ICoreWebView2Controller, &ICoreWebView2)> {
        match &self.page {
            Page::Live { ctl, wv } => Some((ctl, wv)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Hit {
    None,
    Tab(TabId),
    TabX(TabId),
    TabR(TabId),
    Reload,
    Group(u32),
    Home,
    TabLeft,
    TabRight,
    TabMore,
    Back,
    Forward,
    Address,
    Star,
    Video,
    Key,
    Ext,
    Pin(usize),
    Downloads,
    Books,
    Mark(usize),
    MarkMore,
    MarkBar,
    Profile,
    Menu,
    Min,
    Max,
    Close,
    Warn(TabId, bool),
    Site(TabId, usize),
}

#[derive(Clone, Copy, PartialEq)]
enum Env {
    None,
    Starting,
    Ready,
}

#[derive(Clone, Copy, PartialEq)]
pub enum How {
    Here,
    Tab,
    Split,
}

struct App {
    hwnd: HWND,
    profile: Profile,
    store: Store,
    cfg: Config,
    keys: Rc<KeyMap>,
    colors: Colors,
    theme: String,
    dark: bool,
    trying: bool,
    trying_font: bool,
    fonts: Vec<String>,
    fetching: bool,
    two_rows: bool,
    pins: Vec<(String, Option<Icon>)>,
    font: Font,
    bar: Font,
    pal_font: Font,
    env_state: Env,
    env: Option<ICoreWebView2Environment>,
    tabs: Vec<Tab>,
    clock: u64,
    layout: Node,
    focus: TabId,
    marks: bool,
    icons: Icons,
    grab: Option<Grab>,
    renaming: Vec<usize>,
    naming: Option<u32>,
    groups: Vec<Group>,
    keep: Vec<String>,
    closed: Vec<(String, String)>,
    secret: bool,
    secret_closed: Vec<(String, String)>,
    spawn: Option<bool>,
    pal: Palette,
    addr: Address,
    minimized: bool,
    fullscreen: Option<WINDOWPLACEMENT>,
    page_full: Option<TabId>,
    sites: HashSet<String>,
    logins: Vec<String>,
    added: Vec<Added>,
    downloads: Downloads,
    found: Vec<Found>,
    jobs: VecDeque<Job>,
    job_busy: bool,
    helper: Page,
    middle: Option<Instant>,
    hot: Hit,
    press: Hit,
    notice: Option<(String, Instant)>,
    addr_auto: bool,
    addr_left: bool,
    ram: Option<u64>,
    held: u64,
    before: HashMap<u32, u64>,
    gave: Option<Instant>,
    give_gap: u64,
    covered_since: Option<Instant>,
    covered: bool,
    trimmed: Option<Instant>,
    trim_gap: u64,
    save: bool,
    font_name: String,
    font_size: f32,
    marked: bool,
    book_rev: u32,
    tiles: Vec<(String, String)>,
    home: TabId,
    tab_first: Cell<usize>,
    tab_shown: Cell<(TabId, usize)>,
    saved: Vec<(isize, Session)>,
    tear: Option<(TabId, POINT)>,
    grip: Option<(i32, i32)>,
    carried: bool,
    alone: bool,
    last: bool,
    gone: bool,
    others: (bool, bool),
    shut: Vec<TabId>,
}

pub fn run() {
    unsafe {
        lang::choose("");
        let mut args: VecDeque<String> = std::env::args().skip(1).collect();
        let new = !data_dir("APPDATA").join("config.toml").exists();
        let mut picked = None;
        if args.front().is_some_and(|a| a == "--profile") {
            args.pop_front();
            let id = args.pop_front().unwrap_or_default();
            let Some(p) = Store::profiles(&data_dir("APPDATA")).into_iter().find(|p| p.id == id) else {
                MessageBoxW(None, &HSTRING::from(tr!("The specified profile was not found.", "指定されたプロファイルが見つかりません。", "找不到指定的用户配置。")), w!("Kanso"), MB_ICONERROR);
                return;
            };
            picked = Some(p);
        }
        let arg = args.pop_front().and_then(|a| search::as_url(&a));
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        start_gdiplus();
        if picked.is_none() {
            let first = Store::first_time(&data_dir("APPDATA"));
            let store = Store::open(data_dir("APPDATA"), "");
            lang::choose(&store.config().0.general.language);
            let last = store.last_profile();
            if first && FindWindowW(&class_name(&last), None).is_err() {
                if setup::focus_existing() || !setup::ask(&Store::open(data_dir("APPDATA"), &last.id)) {
                    return;
                }
                picked = Some(last);
            } else if !store.ask_profile() || arg.is_some() && FindWindowW(&class_name(&last), None).is_ok() {
                picked = Some(last);
            } else if arg.is_none() && picker::focus_existing() {
                return;
            } else {
                picked = picker::choose(&store, &store.config().0);
            }
        }
        let Some(profile) = picked else { return };
        browser::follow_exe();
        let store = Store::open(data_dir("APPDATA"), &profile.id);
        store.set_last_profile(&profile);
        if new {
            store.set_seen_version(update::VERSION);
        }
        let _mutex = CreateMutexW(None, true, &HSTRING::from(format!("Local\\KansoBrowser{}", profile.id)));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            forward(&profile, arg.as_deref().unwrap_or(""));
            return;
        }
        if let Err(e) = start(profile, arg) {
            let m = wide(&trf!("Kanso could not start.\n{}", "起動できませんでした。\n{}", "无法启动。\n{}", e.message()));
            MessageBoxW(None, PCWSTR(m.as_ptr()), w!("Kanso"), MB_ICONERROR);
            return;
        }
        if setup::wants_default() {
            post_to(MAIN.get(), Ev::Setting(settings::Id::Browser, settings::Change::Press));
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if maker::key(&m) || settings::key(&m) || shelf::key(&m) {
                continue;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let apps = APPS.take();
        drop(apps);
    }
}

unsafe fn forward(profile: &Profile, url: &str) {
    unsafe {
        let Ok(h) = FindWindowW(&class_name(profile), None) else { return };
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let _ = AllowSetForegroundWindow(pid);
        let data: Vec<u16> = url.encode_utf16().collect();
        let cd = COPYDATASTRUCT { dwData: 0x4B41, cbData: (data.len() * 2) as u32, lpData: data.as_ptr() as *mut _ };
        SendMessageW(h, WM_COPYDATA, None, Some(LPARAM(&cd as *const _ as isize)));
    }
}

fn color_menus(dark: bool) {
    use windows::Win32::System::LibraryLoader::*;
    thread_local! {
        static NOW: Cell<Option<bool>> = const { Cell::new(None) };
    }
    if NOW.replace(Some(dark)) == Some(dark) {
        return;
    }
    unsafe {
        let Ok(lib) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
        let find = |n: usize| GetProcAddress(lib, windows::core::PCSTR(n as *const u8));
        if let (Some(mode), Some(flush)) = (find(135), find(136)) {
            let mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(mode);
            let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
            mode(if dark { 2 } else { 3 });
            flush();
        }
    }
}

pub fn color_frame(hwnd: HWND, c: Colors, dark: bool) {
    BG.set(cref(c.bg));
    color_menus(dark);
    for (a, v) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, dark as u32),
        (DWMWA_CAPTION_COLOR, cref(c.bg).0),
        (DWMWA_TEXT_COLOR, cref(c.text).0),
        (DWMWA_BORDER_COLOR, cref(c.line).0),
    ] {
        unsafe {
            let _ = DwmSetWindowAttribute(hwnd, a, &v as *const _ as *const _, 4);
        }
    }
}

pub fn class_name(p: &Profile) -> HSTRING {
    HSTRING::from(format!("KansoMain{}", p.id))
}

fn data_dir(var: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("kanso")
}

unsafe fn make_window(profile: &Profile) -> windows::core::Result<HWND> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = class_name(profile);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            lpszClassName: PCWSTR(class.as_ptr()),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0), &class, w!("Kanso"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT, CW_USEDEFAULT, 1280, 800, None, None, Some(inst), None,
        )?;
        WINDOWS.set(WINDOWS.get() + 1);
        let _ = taskbar::separate(hwnd, profile);
        Ok(hwnd)
    }
}

fn restored(ses: &Session, seen: &mut HashSet<TabId>) -> (Vec<Tab>, Option<Node>) {
    let tabs: Vec<Tab> = ses
        .tabs
        .iter()
        .filter(|t| seen.insert(t.id))
        .map(|t| Tab { at: (t.url.clone(), t.at), pinned: t.pinned, stay: t.stay, group: t.group, ..Tab::new(t.id, t.url.clone(), t.title.clone()) })
        .collect();
    let mut layout = ses.layout.clone();
    for id in ses.layout.iter().flat_map(|l| l.leaves()) {
        if !tabs.iter().any(|t| t.id == id) {
            layout = layout.and_then(|l| l.without(id));
        }
    }
    (tabs, layout)
}

unsafe fn put_back(hwnd: HWND, ses: &Session) {
    if let Some([x, y, w, h]) = ses.window {
        let r = RECT { left: x, top: y, right: x + w, bottom: y + h };
        unsafe {
            if w >= 300 && h >= 200 && !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() {
                let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }
}

unsafe fn reveal(hwnd: HWND, maximized: bool) {
    unsafe {
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        let _ = ShowWindow(hwnd, if maximized { SW_SHOWMAXIMIZED } else { SW_SHOW });
        SetTimer(Some(hwnd), TIMER, 5000, None);
    }
    post_to(hwnd, Ev::Resized);
}

unsafe fn start(profile: Profile, arg: Option<String>) -> windows::core::Result<()> {
    unsafe {
        let store = Store::open(data_dir("APPDATA"), &profile.id);
        let (cfg, cfg_err) = store.config();
        lang::choose(&cfg.general.language);
        let keys = Rc::new(KeyMap::new(&cfg.keys));
        KEYS.set(keys.clone());
        let ses = store.session();
        let seen_version = store.seen_version();
        secure::set_on(cfg.general.warn_http);
        let theme = theme::load(&store.dir, &cfg.theme);
        let hwnd = make_window(&profile)?;
        MAIN.set(hwnd);

        let startup = store.startup(cfg.general.restore);
        let back = startup != Startup::Start;
        let mut seen = HashSet::new();
        let (mut tabs, layout) = if back {
            restored(&ses, &mut seen)
        } else {
            let all: Vec<Tab> = std::iter::once(&ses).chain(&ses.more).flat_map(|s| restored(s, &mut seen).0).collect();
            (all.into_iter().filter(|t| t.pinned).collect(), None)
        };
        let more: Vec<_> = ses.more.iter().filter(|_| back).map(|s| (s, restored(s, &mut seen))).filter(|m| !m.1.0.is_empty()).collect();
        NEXT.set(seen.iter().max().unwrap_or(&0) + 1);
        let both = startup == Startup::Both && arg.is_none() && tabs.iter().any(|t| !t.url.is_empty());
        let layout = if both || !back || tabs.is_empty() {
            tabs.push(Tab::new(next_id(), String::new(), String::new()));
            None
        } else {
            layout
        };
        let mut app = App::make(hwnd, profile, store, cfg, keys, theme, &ses, tabs, layout)?;
        app.downloads = Downloads::load(&app.store.dir);
        app.keep = ses.keep.clone();
        if let Some(e) = cfg_err.or_else(|| app.keys.errors.first().cloned()) {
            app.say(&e);
        }
        put_back(hwnd, &ses);
        if let Some(v) = vault::load(&app.store.dir) {
            app.sites = v.into_iter().map(|l| l.site).collect();
        }
        app.added = read_json(&app.store.dir.join("extensions.json"));
        app.refresh_pins();
        app.want_icons();
        app.check_ad_block();
        app.update_caption();
        let mut apps = vec![];
        for (s, (tabs, layout)) in more {
            let b = app.sibling(s, tabs, layout)?;
            put_back(b.hwnd, s);
            b.update_caption();
            apps.push((b, s.maximized));
        }
        let extra: Vec<_> = apps.iter().map(|a| (a.0.hwnd, a.1)).collect();
        HOLDER.set(hwnd);
        APPS.set(std::iter::once(app).chain(apps.into_iter().map(|a| a.0)).collect());
        for (h, max) in extra {
            reveal(h, max);
        }
        reveal(hwnd, ses.maximized);
        if let Some(u) = arg {
            post_to(hwnd, Ev::OpenExternal(u));
        }
        post_to(hwnd, Ev::Tick);
        if seen_version.as_deref() != Some(update::VERSION) {
            post_to(hwnd, Ev::News(seen_version));
        }
        Ok(())
    }
}

struct TabRow {
    tabs: Vec<(TabId, Rc4)>,
    chips: Vec<(u32, Rc4)>,
    first: usize,
    left: Option<Rc4>,
    right: Option<Rc4>,
    more: Option<Rc4>,
}

struct Areas {
    strip: Rc4,
    marks: Option<Rc4>,
    panes: Rc4,
}

struct Bar {
    home: Rc4,
    reload: Rc4,
    back: Rc4,
    forward: Rc4,
    tabs_x: i32,
    address: Rc4,
    star: Rc4,
    video: Rc4,
    key: Rc4,
    ram: Rc4,
    ext: Rc4,
    pins: Vec<Rc4>,
    downloads: Rc4,
    books: Rc4,
    profile: Rc4,
    menu: Rc4,
}

fn center(r: Rc4, s: i32) -> Rc4 {
    Rc4 { x: r.x + (r.w - s) / 2, y: r.y + (r.h - s) / 2, w: s, h: s }
}

impl App {
    #[allow(clippy::too_many_arguments)]
    unsafe fn make(
        hwnd: HWND, profile: Profile, store: Store, cfg: Config, keys: Rc<KeyMap>, theme: String, ses: &Session, mut tabs: Vec<Tab>, layout: Option<Node>,
    ) -> windows::core::Result<App> {
        unsafe {
            let inst: HINSTANCE = GetModuleHandleW(None)?.into();
            let (colors, dark) = theme::colors(&theme, &cfg.theme);
            color_frame(hwnd, colors, dark);
            let home = tabs.iter().find(|t| t.blank()).map(|t| t.id);
            let layout = layout.or_else(|| tabs.last().map(|t| Node::Leaf(t.id)));
            let home = home.unwrap_or_else(|| {
                tabs.insert(0, Tab::new(next_id(), String::new(), String::new()));
                tabs[0].id
            });
            let layout = layout.unwrap_or(Node::Leaf(home));
            let store_two_rows = store.two_rows();
            let focus = Some(ses.focus).filter(|f| layout.contains(*f)).unwrap_or_else(|| layout.leaves()[0]);
            let icons = Icons::new(store.dir.join("icons"));
            let mut app = App {
                hwnd,
                profile,
                font: Font::new(&cfg.theme, GetDpiForWindow(hwnd).max(96)),
                bar: Font::new(&cfg.theme, GetDpiForWindow(hwnd).max(96)),
                pal_font: list_font(&cfg.theme, GetDpiForWindow(hwnd).max(96)),
                pal: Palette::new(hwnd, inst, colors)?,
                addr: Address::new(hwnd, inst, colors)?,
                store, colors, theme, dark, trying: false, trying_font: false, fonts: vec![], env_state: Env::None, env: None, tabs, clock: 0, layout, focus,
                marks: ses.marks,
                icons,
                grab: None,
                renaming: vec![],
                naming: None,
                groups: ses.groups.clone(),
                fetching: false,
                keep: vec![],
                closed: vec![],
                secret: false,
                secret_closed: vec![],
                spawn: None,
                minimized: false,
                fullscreen: None,
                page_full: None,
                sites: HashSet::new(),
                logins: vec![],
                added: vec![],
                downloads: Downloads::blank(),
                two_rows: store_two_rows,
                pins: vec![],
                found: vec![],
                jobs: VecDeque::new(),
                job_busy: false,
                helper: Page::None,
                middle: None,
                hot: Hit::None,
                press: Hit::None,
                notice: None,
                addr_auto: false,
                addr_left: false,
                ram: None,
                held: 0,
                before: HashMap::new(),
                gave: None,
                give_gap: GIVE_GAP,
                covered_since: None,
                covered: false,
                trimmed: None,
                trim_gap: TRIM_GAP,
                save: false,
                font_name: cfg.theme.font.clone(),
                font_size: cfg.theme.font_size,
                marked: false,
                book_rev: u32::MAX,
                tiles: vec![],
                home,
                tab_first: Cell::new(0),
                tab_shown: Cell::new((0, 0)),
                saved: vec![],
                tear: None,
                grip: None,
                carried: false,
                alone: true,
                last: true,
                gone: false,
                others: (false, false),
                shut: vec![],
                cfg,
                keys,
            };
            app.settle();
            Ok(app)
        }
    }

    unsafe fn sibling(&self, ses: &Session, tabs: Vec<Tab>, layout: Option<Node>) -> windows::core::Result<App> {
        unsafe {
            let hwnd = make_window(&self.profile)?;
            let mut app = App::make(hwnd, self.profile.clone(), self.store.blank(), self.cfg.clone(), self.keys.clone(), self.theme.clone(), ses, tabs, layout)?;
            app.secret = self.secret;
            Ok(app)
        }
    }

    fn trade(&mut self, o: &mut App) {
        macro_rules! swap {
            ($($f:ident)*) => { $(std::mem::swap(&mut self.$f, &mut o.$f);)* };
        }
        swap!(store cfg downloads added pins sites keep closed icons env env_state jobs job_busy helper fetching
            ram held before gave give_gap trimmed trim_gap saved);
    }

    fn take_tab(&mut self, id: TabId) -> Option<Tab> {
        if self.page_full == Some(id) {
            self.set_page_full(None);
        }
        if self.layout.contains(id) {
            if self.layout.leaves().len() > 1 {
                self.remove_pane(id);
            } else {
                let next = self.recent(id);
                self.layout.replace(id, next);
                self.focus_pane(next);
            }
        }
        let i = self.tabs.iter().position(|t| t.id == id)?;
        let t = self.tabs.remove(i);
        self.settle();
        self.save = true;
        self.arrange();
        Some(t)
    }

    fn adopt(&mut self, mut t: Tab, at: usize) {
        t.group = 0;
        let (id, w, probing) = (t.id, t.wid(), t.probing.clone());
        if let Some((c, _)) = t.live() {
            unsafe {
                let _ = c.SetParentWindow(self.hwnd);
                let _ = c.NotifyParentWindowPositionChanged();
            }
        }
        self.tabs.insert(at.min(self.tabs.len()), t);
        self.settle();
        if let Some(u) = probing {
            secure::probe(w, u, self.hwnd, WM_PROBE);
        }
        self.show_tab(id);
        self.save = true;
    }

    fn normal_size(&self) -> (i32, i32) {
        let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        let mut r = RECT::default();
        unsafe {
            if IsZoomed(self.hwnd).as_bool() {
                let _ = GetWindowPlacement(self.hwnd, &mut wp);
                r = wp.rcNormalPosition;
            } else {
                let _ = GetWindowRect(self.hwnd, &mut r);
            }
        }
        (r.right - r.left, r.bottom - r.top)
    }

    fn place_under(&mut self, p: POINT, (w, h): (i32, i32)) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, p.x, p.y, w, h, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            let d = GetDpiForWindow(self.hwnd).max(96);
            self.font = Font::new(&self.cfg.theme, d);
            self.bar = Font::new(&self.cfg.theme, d);
            self.pal_font = list_font(&self.cfg.theme, d);
            let r = self.tab_rects(self.areas().strip).into_iter().find(|t| t.0 == self.focus).map_or(Rc4 { x: 0, y: 0, w: 0, h: 0 }, |t| t.1);
            let mut at = POINT { x: r.x + r.w / 2, y: r.y + r.h / 2 };
            let _ = ClientToScreen(self.hwnd, &mut at);
            let (x, y) = (p.x - (at.x - p.x), p.y - (at.y - p.y));
            let _ = SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.arrange();
    }

    fn pull_tab(&mut self, x: i32, y: i32) -> bool {
        let (Hit::Tab(id), Some(from)) = (self.press, self.grip) else { return false };
        let (c, row, m) = (self.client(), self.rows(self.areas().strip).0, self.bar.lh);
        let out = y < row.y - m || y >= row.y + row.h + m || x < -m || x >= c.w + m;
        let whole = self.listed().count() == 1 && (x - from.0).abs().max((y - from.1).abs()) > m / 2 && !unsafe { IsZoomed(self.hwnd) }.as_bool();
        if !(out || whole) || self.fullscreen.is_some() {
            return false;
        }
        let mut p = POINT { x, y };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut p);
            let _ = ReleaseCapture();
        }
        (self.press, self.hot, self.grip, self.carried) = (Hit::None, Hit::None, None, false);
        self.tear = Some((id, p));
        true
    }

    fn keep_grip(&mut self) {
        if button() {
            unsafe { SetCapture(self.hwnd) };
        } else if std::mem::take(&mut self.carried) {
            (self.press, self.grip) = (Hit::None, None);
            self.focus_page();
            self.redraw();
        }
    }

    fn client(&self) -> Rc4 {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        Rc4 { x: 0, y: 0, w: r.right, h: r.bottom }
    }

    fn stacked(&self) -> bool {
        self.two_rows
    }

    fn areas(&self) -> Areas {
        let c = self.client();
        let lh = self.bar.lh;
        let row = if self.fullscreen.is_some() { 0 } else { lh * 5 / 3 * if self.stacked() { 2 } else { 1 } };
        let strip = Rc4 { h: row, ..c };
        let marks = (self.marks && row > 0).then_some(Rc4 { y: row, h: lh * 3 / 2, ..c });
        let row = row + marks.map_or(0, |m| m.h);
        let body = Rc4 { y: row, h: (c.h - row).max(0), ..c };
        Areas { strip, marks, panes: body }
    }

    fn rows(&self, s: Rc4) -> (Rc4, Rc4) {
        if !self.stacked() {
            return (s, s);
        }
        let h = s.h / 2;
        (Rc4 { h, ..s }, Rc4 { y: s.y + h, h: s.h - h, ..s })
    }

    fn caption_buttons(&self, s: Rc4) -> [(Hit, Rc4); 3] {
        let s = self.rows(s).0;
        let w = self.bar.lh * 23 / 12;
        let at = |i: i32| Rc4 { x: s.x + s.w - w * (3 - i), w, ..s };
        [(Hit::Min, at(0)), (Hit::Max, at(1)), (Hit::Close, at(2))]
    }

    fn tab_rects(&self, s: Rc4) -> Vec<(TabId, Rc4)> {
        self.tab_row(s).tabs
    }

    fn tab_row(&self, s: Rc4) -> TabRow {
        let lh = self.bar.lh;
        let b = self.bar_rects(s);
        let (x0, x1) = if self.stacked() { (b.home.x + b.home.w + self.bar.cw / 4 + self.pins_width(s), self.caption_buttons(s)[0].1.x) } else { (b.tabs_x, b.address.x) };
        let s = self.rows(s).0;
        let (mut list, mut marks) = (vec![], vec![]);
        for t in self.listed().filter(|t| !t.pinned) {
            let g = self.group(t.group);
            if let Some(g) = g.filter(|g| !marks.iter().any(|m: &(u32, usize, i32)| m.0 == g.id)) {
                let w = if g.name.is_empty() { lh } else { (text_width(&self.bar, &g.name) + 2 * self.bar.cw).min(lh * 6) };
                marks.push((g.id, list.len(), w + self.bar.cw / 2));
            }
            if self.in_row(t) {
                list.push(t);
            }
        }
        let (all, mode, gap) = (list.len(), self.cfg.general.tabs(), lh / 5);
        let avail = (x1 - x0 - lh * 2).max(0);
        let cap = avail / 2 / marks.len().max(1) as i32;
        marks.iter_mut().for_each(|m| m.2 = m.2.min(cap));
        let avail = avail - marks.iter().map(|m| m.2).sum::<i32>();
        let focus = list.iter().position(|t| t.id == self.focus);
        let at = |x: i32, w: i32| Rc4 { x, y: s.y + gap, w, h: s.h - 2 * gap };
        let mut tabs = vec![];
        if let Some(w) = self.pin_width(s) {
            let from = b.home.x + b.home.w + self.bar.cw / 4;
            tabs.extend(self.listed().filter(|t| t.pinned).enumerate().map(|(i, t)| (t.id, at(from + i as i32 * w, w))));
        }
        let paged = matches!(mode, 1 | 2) && all > 0 && avail / (all as i32) < lh * 10;
        let (first, n, full, small) = if paged {
            let room = (avail - if mode == 1 { lh * 5 / 2 } else { lh * 2 }).max(0);
            let count = tab_page(all, 0, None, room, lh).1;
            let seen = self.tab_shown.replace((self.focus, count)) == (self.focus, count);
            let (first, n, w) = tab_page(all, self.tab_first.get(), focus.filter(|_| !seen), room, lh);
            self.tab_first.set(first);
            (first, n, w, w)
        } else {
            self.tab_shown.set((0, 0));
            if all == 0 { (0, 0, 0, 0) } else { tab_widths(all, focus.unwrap_or(0), avail, lh) }
        };
        let arrow = lh * 5 / 4;
        let scroll = paged && mode == 1;
        let mut x = x0 + if scroll { arrow } else { 0 };
        let mut chips = vec![];
        for i in first..=first + n {
            for m in marks.iter().filter(|m| m.1 == i && (i < first + n || i == all)) {
                chips.push((m.0, at(x, m.2)));
                x += m.2;
            }
            if let Some(t) = list.get(i).filter(|_| i < first + n) {
                let r = at(x, if t.id == self.focus { full } else { small });
                x += r.w;
                tabs.push((t.id, r));
            }
        }
        let more = (paged && mode == 2).then(|| at(x + lh / 4, lh * 7 / 4));
        TabRow { tabs, chips, first, left: scroll.then(|| at(x0, arrow)), right: scroll.then(|| at(x, arrow)), more }
    }

    fn pin_width(&self, s: Rc4) -> Option<i32> {
        let n = self.listed().filter(|t| t.pinned).count() as i32;
        (n > 0).then(|| (self.bar.lh * 2).min(s.w / 3 / n))
    }

    fn pins_width(&self, s: Rc4) -> i32 {
        self.pin_width(s).map_or(0, |w| w * self.listed().filter(|t| t.pinned).count() as i32 + self.bar.cw / 4)
    }

    fn turn_tabs(&mut self, by: i32) {
        self.tab_first.set(self.tab_first.get().saturating_add_signed(by as isize));
        post(Ev::MouseLeave);
        self.redraw();
    }

    fn tab_menu(&mut self) {
        use menu::{Item, Kind, Pick};
        if menu::just_closed() {
            return self.focus_page();
        }
        let strip = self.areas().strip;
        let row = self.tab_row(strip);
        let Some(r) = row.more else { return };
        let hidden: Vec<&Tab> = self.shown().filter(|t| !row.tabs.iter().any(|s| s.0 == t.id)).collect();
        let mut items: Vec<Item> = hidden.iter().take(TAB_MENU).map(|t| {
            let mut name: String = t.name().chars().take(40).collect();
            if t.name().chars().count() > 40 {
                name.push('…');
            }
            Item::new("", &name, "", Kind::Do(Pick::Tab(t.id)))
        }).collect();
        if hidden.len() > TAB_MENU {
            items.push(Item::line());
            items.push(Item::new("", &trf!("Search all tabs ({} more)", "すべてのタブから探す（ほか {} 個）", "搜索所有标签页（另有 {} 个）", hidden.len() - TAB_MENU), self.keys.name(Action::Tabs), Kind::Do(Pick::Act(Action::Tabs))));
        }
        let mut at = POINT { x: r.x + r.w, y: r.y + r.h };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut at);
        }
        menu::open(self.hwnd, at, false, items, self.colors, Font::new(&self.cfg.theme, unsafe { GetDpiForWindow(self.hwnd) }.max(96)));
    }

    fn sync_float(&self) {
        let slot = match self.hot {
            Hit::Tab(id) | Hit::TabX(id) | Hit::TabR(id) if self.cfg.general.tabs() == 3 && self.press == Hit::None && !self.minimized => {
                let strip = self.areas().strip;
                self.tab_rects(strip).into_iter().find(|t| t.0 == id && t.1.w < self.bar.lh * 7)
            }
            _ => None,
        };
        let Some((id, r)) = slot else { return float::hide(self.hwnd) };
        let Some(t) = self.tab(id) else { return float::hide(self.hwnd) };
        let mut at = POINT { x: r.x, y: r.y + r.h };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut at);
        }
        if !float::shows(self.hwnd, id, t.name(), at) {
            float::show(self.hwnd, id, t.name(), at, self.colors, list_font(&self.cfg.theme, unsafe { GetDpiForWindow(self.hwnd) }.max(96)));
        }
    }

    fn tab_x(&self, id: TabId, r: Rc4) -> Option<Rc4> {
        let lh = self.bar.lh;
        let pinned = self.tab(id).is_some_and(|t| t.pinned);
        (!pinned && (r.w > lh * 4 || id == self.focus)).then(|| {
            let s = lh * 5 / 6;
            Rc4 { x: r.x + r.w - s - lh / 4, y: r.y + (r.h - s) / 2, w: s, h: s }
        })
    }

    fn tab_reload(&self, id: TabId, r: Rc4) -> Option<Rc4> {
        let x = self.tab_x(id, r)?;
        let ok = !self.stacked() && r.w > self.bar.lh * 5 && self.tab(id).is_some_and(|t| !t.is_start());
        ok.then_some(Rc4 { x: x.x - x.w - self.bar.lh / 6, ..x })
    }

    fn can_move(&self) -> (bool, bool) {
        let live = self.focused().live().map(|l| l.1);
        (
            live.is_some_and(|w| web::flag(|b| unsafe { w.CanGoBack(b) })),
            live.is_some_and(|w| web::flag(|b| unsafe { w.CanGoForward(b) })),
        )
    }

    fn bar_rects(&self, strip: Rc4) -> Bar {
        let two = self.stacked();
        let b = self.rows(strip).1;
        let (cw, lh) = (self.bar.cw, self.bar.lh);
        let s = lh * 4 / 3;
        let y = b.y + (b.h - s) / 2;
        let top = self.rows(strip).0;
        let again = two && !self.focused().is_start();
        let k = (!two || again) as i32;
        let left = |i: i32| Rc4 { x: b.x + cw / 2 + i * (s + cw / 4), y, w: s, h: s };
        let (can_back, can_forward) = self.can_move();
        let hide = |r: Rc4, on: bool| if on { r } else { Rc4 { w: 0, ..r } };
        let (f, r) = (can_back as i32, can_back as i32 + can_forward as i32);
        let shift = if two { 0 } else { self.pins_width(strip) };
        let past = |r: Rc4| Rc4 { x: r.x + shift, ..r };
        let (back, forward) = (hide(past(left(k)), can_back), hide(past(left(k + f)), can_forward));
        let reload = hide(left(0), again);
        let home = Rc4 { y: top.y + (top.h - s) / 2, ..left(0) };
        let tabs_x = left(k + r).x + cw / 4 + shift;
        let end = if two { b.x + b.w } else { self.caption_buttons(strip)[0].1.x };
        let menu = Rc4 { x: end - s - cw / 2, y, w: s, h: s };
        let pw = if self.secret && b.w > 90 * cw { text_width(&self.bar, self.secret_name()) + lh + 4 * cw } else { s };
        let profile = Rc4 { x: menu.x - pw - cw / 4, w: pw, ..menu };
        let books = Rc4 { x: profile.x - s - cw / 4, ..menu };
        let downloads = Rc4 { x: books.x - s - cw / 4, ..menu };
        let ext = Rc4 { x: downloads.x - s - cw / 4, ..menu };
        let rw = if b.w > 90 * cw { 12 * cw } else { 0 };
        let n = self.pins.len().min(((b.w - 70 * cw) / (s + cw / 4)).clamp(0, 10) as usize) as i32;
        let pins: Vec<Rc4> = (0..n).map(|i| Rc4 { x: ext.x - (n - i) * (s + cw / 4), ..menu }).collect();
        let ram = Rc4 { x: pins.first().map_or(ext.x, |p| p.x) - rw, w: rw, ..menu };
        let (x0, x1) = (tabs_x, ram.x - cw);
        let g = lh / 6;
        let gone = self.focused().blank();
        let want = if self.addr.open { 60 * cw } else { (b.w * 2 / 25).max(30 * cw) };
        let (x, w) = if two { middle(b.x, b.w, x0, x1, 50 * cw) } else { side(x1, want.min(x1 - x0 - lh * 7)) };
        let (x, w) = if gone { (x1, 0) } else { (x, w) };
        let address = Rc4 { x, y: b.y + g, w, h: (b.h - 1 - 2 * g).max(0) };
        let i = if self.addr.open || gone { 0 } else { lh * 7 / 6 };
        let star = Rc4 { x: x + w - i - cw / 2, w: i, ..address };
        let v = if video::is_video(&self.focused().url) { i } else { 0 };
        let video = Rc4 { x: star.x - v, w: v, ..star };
        let key = Rc4 { x: video.x - i, ..star };
        Bar { home, reload, back, forward, tabs_x, address, star, video, key, ram, ext, pins, downloads, books, profile, menu }
    }

    fn hit(&self, x: i32, y: i32) -> Hit {
        let a = self.areas();
        if a.strip.contains(x, y) {
            if let Some(b) = self.caption_buttons(a.strip).iter().find(|b| b.1.contains(x, y)) {
                return b.0;
            }
            let (top, bar) = self.rows(a.strip);
            let on = |r: &Rc4| {
                let y0 = if r.y >= bar.y { bar.y } else { top.y };
                Rc4 { y: y0, h: r.y + r.h - y0, ..*r }.contains(x, y)
            };
            let b = self.bar_rects(a.strip);
            if on(&b.key) && self.has_login() {
                return Hit::Key;
            }
            if let Some(i) = b.pins.iter().position(&on) {
                return Hit::Pin(i);
            }
            let list = [
                (b.home, Hit::Home), (b.reload, Hit::Reload), (b.back, Hit::Back), (b.forward, Hit::Forward), (b.star, Hit::Star), (b.video, Hit::Video),
                (b.address, Hit::Address), (b.ext, Hit::Ext), (b.downloads, Hit::Downloads), (b.books, Hit::Books), (b.profile, Hit::Profile), (b.menu, Hit::Menu),
            ];
            if let Some(i) = list.iter().find(|i| on(&i.0)) {
                return i.1;
            }
            let row = self.tab_row(a.strip);
            for (r, h) in [(row.left, Hit::TabLeft), (row.right, Hit::TabRight), (row.more, Hit::TabMore)] {
                if r.is_some_and(|r| on(&r)) {
                    return h;
                }
            }
            if let Some(c) = row.chips.iter().find(|c| on(&c.1)) {
                return Hit::Group(c.0);
            }
            return row.tabs.iter().find(|t| on(&t.1)).map_or(Hit::None, |&(id, r)| {
                if self.tab_x(id, r).is_some_and(|r| r.contains(x, y)) {
                    Hit::TabX(id)
                } else if self.tab_reload(id, r).is_some_and(|r| r.contains(x, y)) {
                    Hit::TabR(id)
                } else {
                    Hit::Tab(id)
                }
            });
        }
        if let Some(m) = a.marks.filter(|m| m.contains(x, y)) {
            let (list, more) = self.mark_rects(m);
            let on = |r: &Rc4| (r.x..r.x + r.w).contains(&x);
            if more.is_some_and(|r| on(&r)) {
                return Hit::MarkMore;
            }
            return list.iter().position(on).map_or(Hit::MarkBar, Hit::Mark);
        }
        if let Some((id, r)) = self.layout.rects(a.panes).into_iter().find(|(_, r)| r.contains(x, y))
            && self.tab(id).is_some_and(|t| t.warn.is_some())
            && let Some(b) = self.warn_buttons(self.inner(r)).iter().find(|b| b.1.contains(x, y))
        {
            return Hit::Warn(id, b.0);
        }
        if let Some((id, r)) = self.layout.rects(a.panes).into_iter().find(|(_, r)| r.contains(x, y))
            && self.tab(id).is_some_and(|t| t.is_start() && t.error.is_none())
        {
            if id == self.focus && self.start_box(self.inner(r)).contains(x, y) {
                return Hit::Address;
            }
            if let Some(i) = self.site_rects(self.inner(r)).iter().position(|r| r.contains(x, y)) {
                return Hit::Site(id, i);
            }
        }
        Hit::None
    }

    fn inner(&self, r: Rc4) -> Rc4 {
        if !self.is_split() {
            return r;
        }
        let g = (self.font.lh / 12).max(1);
        Rc4 { x: r.x + g, y: r.y + self.font.lh, w: (r.w - 2 * g).max(0), h: (r.h - self.font.lh - g).max(0) }
    }

    fn is_split(&self) -> bool {
        matches!(self.layout, Node::Split { .. })
    }

    fn tab(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }
    fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }
    fn cur(&mut self, w: Wid) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.wid() == w)
    }
    fn focused(&self) -> &Tab {
        self.tab(self.focus).expect("focus always points at an existing tab")
    }

    fn add_tab(&mut self, url: String, title: String) -> TabId {
        if url.is_empty() {
            self.load_sites();
        }
        let id = next_id();
        let at = self.tabs.iter().position(|t| t.id == self.focus && t.id != self.home).map_or(self.tabs.len(), |i| i + 1);
        let group = self.tab(self.focus).filter(|t| t.id != self.home).map_or(0, |t| t.group);
        self.tabs.insert(at, Tab { group, ..Tab::new(id, url, title) });
        self.settle();
        self.save = true;
        id
    }

    fn drop_tab(&mut self, id: TabId) {
        if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
            let mut t = self.tabs.remove(i);
            if let Some(p) = t.pending.take() {
                p.finish(None);
            }
            if let Some((c, _)) = t.live() {
                let_go(t.wid(), self.secret, t.downloads, c.clone());
            }
            if self.page_full == Some(id) {
                self.set_page_full(None);
            }
        }
        self.settle();
        self.save = true;
    }

    fn show_tab(&mut self, id: TabId) {
        if self.tab(id).is_none() {
            return;
        }
        if !self.layout.contains(id) {
            self.layout.replace(self.focus, id);
        }
        self.focus_pane(id);
        self.addr_left = false;
        self.arrange();
    }

    fn listed(&self) -> impl Iterator<Item = &Tab> {
        self.tabs.iter().filter(|t| !t.blank())
    }

    fn shown(&self) -> impl Iterator<Item = &Tab> {
        self.listed().filter(|t| self.in_row(t))
    }

    fn in_row(&self, t: &Tab) -> bool {
        self.layout.contains(t.id) || self.group(t.group).is_none_or(|g| !g.shut)
    }

    fn group(&self, id: u32) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    fn settle(&mut self) {
        let App { tabs, groups, .. } = self;
        for t in tabs.iter_mut().filter(|t| t.pinned || !groups.iter().any(|g| g.id == t.group)) {
            t.group = 0;
        }
        groups.retain(|g| tabs.iter().any(|t| t.group == g.id));
        let order = groups::order(&tabs.iter().map(|t| (t.pinned, t.group)).collect::<Vec<_>>());
        if order.iter().enumerate().any(|(i, j)| i != *j) {
            let mut old: Vec<Option<Tab>> = std::mem::take(tabs).into_iter().map(Some).collect();
            tabs.extend(order.into_iter().filter_map(|i| old[i].take()));
        }
    }

    fn pin(&mut self, id: TabId) {
        let Some(t) = self.tab_mut(id).filter(|t| !t.blank()) else { return };
        t.pinned = !t.pinned;
        self.settle();
        self.save = true;
    }

    fn join(&mut self, id: TabId, g: u32) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id && !t.blank()) else { return };
        let mut t = self.tabs.remove(i);
        (t.pinned, t.group) = (t.pinned && g == 0, g);
        let last = self.tabs.iter().rposition(|t| g != 0 && t.group == g);
        self.tabs.insert(last.map_or(i, |l| l + 1), t);
        self.settle();
        self.save = true;
    }

    fn new_group(&mut self, id: TabId) {
        if self.tab(id).is_none_or(|t| t.blank()) {
            return;
        }
        let g = groups::fresh(&self.groups);
        let new = g.id;
        self.groups.push(g);
        self.join(id, new);
        self.name_group(new);
    }

    fn name_group(&mut self, id: u32) {
        let Some(name) = self.group(id).map(|g| g.name.clone()) else { return };
        self.redraw();
        self.show_palette(Mode::Rename, &name);
        self.renaming.clear();
        self.naming = Some(id);
    }

    fn fold(&mut self, id: u32) {
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == id) {
            g.shut = !g.shut;
        }
        self.save = true;
    }

    fn reload_tab(&mut self, id: TabId) {
        if id == self.focus && !self.focused().loading {
            return self.act(Action::Reload);
        }
        match self.tab(id).and_then(|t| t.live().map(|l| (l.1, t.loading))) {
            Some((w, loading)) => unsafe {
                let _ = if loading { w.Stop() } else { w.Reload() };
            },
            None => self.show_tab(id),
        }
    }

    fn drag_tab(&mut self, from: TabId, to: TabId) {
        let find = |id| self.tabs.iter().position(|t| t.id == id);
        let (Some(i), Some(j)) = (find(from), find(to)) else { return };
        let (a, b) = (&self.tabs[i], &self.tabs[j]);
        if i == j || a.pinned != b.pinned {
            return;
        }
        let (mine, other) = (a.group, b.group);
        let alone = mine != 0 && mine != other && self.tabs.iter().filter(|t| t.group == mine).count() == 1;
        if alone && other != 0 {
            let edge = if i < j { self.tabs.iter().rposition(|t| t.group == other) } else { self.tabs.iter().position(|t| t.group == other) };
            if edge != Some(j) {
                return;
            }
        }
        let mut t = self.tabs.remove(i);
        if !alone {
            t.group = other;
        }
        self.tabs.insert(j, t);
        self.settle();
        self.save = true;
        self.redraw();
    }

    fn tab_popup(&mut self, x: i32, y: i32) -> bool {
        use menu::{Item, Kind, Pick};
        const DOT: &str = "\u{E91F}";
        let item = |icon, label: &str, p| Item::new(icon, label, "", Kind::Do(p));
        let stay = |on: bool, p| Item::new("\u{E72E}", tr!("Never unload", "アンロードしない", "不释放"), "", Kind::Do(p)).switch(on);
        let h = self.hit(x, y);
        let items = if let Hit::Group(g) = h {
            let Some(now) = self.group(g).map(|g| g.color % groups::COLORS.len()) else { return false };
            let colors = groups::COLORS.iter().enumerate().map(|(i, (c, n))| {
                Item::new(DOT, lang::pick(*n), if i == now { "\u{2713}" } else { "" }, Kind::Do(Pick::GroupColor(g, i))).tint(*c)
            });
            vec![
                item("\u{E8AC}", tr!("Rename group", "グループの名前を変える", "重命名分组"), Pick::GroupName(g)),
                Item::new("\u{E790}", tr!("Color", "色", "颜色"), "", Kind::Sub(colors.collect())),
                stay(self.group(g).is_some_and(|g| g.stay), Pick::GroupStay(g)),
                Item::line(),
                item("", tr!("Ungroup", "グループを解除", "取消分组"), Pick::GroupFree(g)),
                item("\u{E711}", tr!("Close all tabs in the group", "グループのタブをすべて閉じる", "关闭分组中的所有标签页"), Pick::GroupClose(g)),
            ]
        } else if let Some(t) = self.tab_at(x, y).and_then(|id| self.tab(id)) {
            let id = t.id;
            let pin = if t.pinned { ("\u{E77A}", tr!("Unpin tab", "ピン留めを外す", "取消固定标签页")) } else { ("\u{E718}", tr!("Pin tab", "タブをピン留め", "固定标签页")) };
            let mut v = vec![
                item("\u{E72C}", tr!("Reload", "再読み込み", "重新加载"), Pick::TabReload(id)),
                item(pin.0, pin.1, Pick::TabPin(id)),
                stay(t.stay, Pick::TabStay(id)),
                Item::line(),
                item("\u{E8F4}", tr!("Add to new group", "新しいグループに追加", "添加到新分组"), Pick::TabNewGroup(id)),
            ];
            let others: Vec<Item> = self.groups.iter().filter(|g| g.id != t.group).map(|g| {
                let mut name: String = g.label().chars().take(40).collect();
                if g.label().chars().count() > 40 {
                    name.push('…');
                }
                item(DOT, &name, Pick::TabGroup(id, g.id)).tint(g.rgb())
            }).collect();
            if !others.is_empty() {
                v.push(Item::new("", tr!("Add to group", "グループに追加", "添加到分组"), "", Kind::Sub(others)));
            }
            if t.group != 0 {
                v.push(item("", tr!("Remove from group", "グループから外す", "从分组中移除"), Pick::TabGroup(id, 0)));
            }
            v.push(Item::line());
            v.push(item("\u{E711}", tr!("Close tab", "タブを閉じる", "关闭标签页"), Pick::TabClose(id)));
            if self.listed().any(|o| o.id != id && !o.pinned) {
                v.push(item("", tr!("Close other tabs", "ほかのタブを閉じる", "关闭其他标签页"), Pick::TabOthers(id)));
            }
            if !(if self.secret { &self.secret_closed } else { &self.closed }).is_empty() {
                v.push(Item::new("\u{E7A7}", tr!("Reopen closed tab", "閉じたタブを開き直す", "重新打开关闭的标签页"), self.keys.name(Action::TabReopen), Kind::Do(Pick::Act(Action::TabReopen))));
            }
            v
        } else {
            return false;
        };
        float::hide(self.hwnd);
        let mut at = POINT { x, y };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut at);
        }
        menu::open(self.hwnd, at, true, items, self.colors, Font::new(&self.cfg.theme, unsafe { GetDpiForWindow(self.hwnd) }.max(96)));
        true
    }

    fn tab_pick(&mut self, p: menu::Pick) {
        use menu::Pick::*;
        match p {
            TabPin(id) => self.pin(id),
            TabStay(id) => {
                if let Some(t) = self.tab_mut(id) {
                    t.stay = !t.stay;
                }
                self.save = true;
            }
            GroupStay(g) => {
                if let Some(g) = self.groups.iter_mut().find(|o| o.id == g) {
                    g.stay = !g.stay;
                }
                self.save = true;
            }
            TabReload(id) => self.reload_tab(id),
            TabClose(id) => self.close_tab(id),
            TabOthers(id) => {
                self.show_tab(id);
                let all: Vec<TabId> = self.listed().filter(|t| t.id != id && !t.pinned).map(|t| t.id).collect();
                self.close_tabs(all);
            }
            TabNewGroup(id) => return self.new_group(id),
            TabGroup(id, g) => self.join(id, g),
            GroupName(g) => return self.name_group(g),
            GroupColor(g, c) => {
                if let Some(g) = self.groups.iter_mut().find(|o| o.id == g) {
                    g.color = c;
                }
                self.save = true;
            }
            GroupFree(g) => {
                self.groups.retain(|o| o.id != g);
                self.settle();
                self.save = true;
            }
            GroupClose(g) => {
                let all: Vec<TabId> = self.tabs.iter().filter(|t| t.group == g).map(|t| t.id).collect();
                self.close_tabs(all);
            }
            _ => {}
        }
        self.focus_page();
        self.redraw();
    }

    fn recent(&self, not: TabId) -> TabId {
        self.shown().filter(|t| t.id != not).max_by_key(|t| t.seen).map_or(self.home, |t| t.id)
    }

    fn tidy(&mut self) {
        let (home, focus) = (self.home, self.focus);
        if !self.is_split() && focus != home && self.tab(focus).is_some_and(|t| t.blank()) {
            self.layout.replace(focus, home);
            self.focus_pane(home);
        }
        let old: Vec<TabId> = self.tabs.iter().filter(|t| t.blank() && t.id != home && !self.layout.contains(t.id)).map(|t| t.id).collect();
        old.into_iter().for_each(|id| self.drop_tab(id));
    }

    fn tab_at(&self, x: i32, y: i32) -> Option<TabId> {
        match self.hit(x, y) {
            Hit::Tab(id) | Hit::TabX(id) | Hit::TabR(id) => Some(id),
            _ => None,
        }
    }

    fn focus_pane(&mut self, id: TabId) {
        if self.focus != id {
            self.addr_left = false;
        }
        self.focus = id;
        if id == self.home {
            self.load_sites();
        }
        self.clock += 1;
        let c = self.clock;
        if let Some(t) = self.tab_mut(id) {
            t.seen = c;
        }
        if self.page_full.is_some_and(|p| p != id) {
            self.set_page_full(None);
        }
        self.save = true;
        self.update_caption();
    }

    fn last_live(&self, ids: &[TabId]) -> [bool; 2] {
        let rest = self.tabs.iter().any(|t| t.held() && !ids.contains(&t.id));
        [!(self.others.0 || rest), !(self.others.1 || self.secret && rest)]
    }

    fn stop_all(&mut self, open: bool, secret: bool) {
        self.downloads.stop(open, secret);
        close_left(open, secret);
        if if self.secret { secret } else { open } {
            self.tabs.iter_mut().for_each(|t| t.downloads = 0);
        }
    }

    fn cut_by_closing(&mut self, ids: &[TabId]) -> Vec<String> {
        let [open, secret] = self.last_live(ids);
        let mut files = if open { self.downloads.running(false) } else { vec![] };
        if secret {
            files.extend(self.downloads.running(true));
        }
        files
    }

    fn close_tab(&mut self, id: TabId) {
        self.close_tabs(vec![id]);
    }

    fn close_tabs(&mut self, ids: Vec<TabId>) {
        let live = self.tabs.iter().any(|t| ids.contains(&t.id) && t.live().is_some());
        if live && self.downloads.busy() && !self.cut_by_closing(&ids).is_empty() {
            self.shut = ids;
            unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_SHUT, WPARAM(0), LPARAM(0));
            }
            return;
        }
        self.end_tabs(ids);
    }

    fn end_tabs(&mut self, ids: Vec<TabId>) {
        if ids.len() > 1 && ids.contains(&self.focus) {
            let next = self.shown().filter(|t| !ids.contains(&t.id)).max_by_key(|t| t.seen).map_or(self.home, |t| t.id);
            self.show_tab(next);
        }
        ids.into_iter().for_each(|id| self.end_tab(id));
    }

    fn end_tab(&mut self, id: TabId) {
        let Some(t) = self.tab(id) else { return };
        if !t.url.is_empty() {
            let e = (t.url.clone(), t.title.clone());
            let list = if self.secret { &mut self.secret_closed } else { &mut self.closed };
            list.push(e);
            if list.len() > 50 {
                list.remove(0);
            }
        }
        if self.layout.contains(id) {
            if self.layout.leaves().len() > 1 {
                self.remove_pane(id);
            } else {
                let next = self.recent(id);
                self.layout.replace(id, next);
                self.focus_pane(next);
            }
        }
        if id != self.home {
            self.drop_tab(id);
        }
        self.arrange();
        self.focus_page();
    }

    fn remove_pane(&mut self, id: TabId) {
        let area = self.areas().panes;
        let near = [Side::Left, Side::Up, Side::Right, Side::Down].iter().find_map(|s| self.layout.neighbor(id, *s, area));
        if let Some(l) = self.layout.clone().without(id) {
            self.layout = l;
            if self.focus == id {
                let n = near.unwrap_or_else(|| self.layout.leaves()[0]);
                self.focus_pane(n);
            }
        }
    }

    fn split(&mut self, axis: Axis) -> TabId {
        let id = self.add_tab(String::new(), String::new());
        self.layout.split(self.focus, id, axis);
        self.focus_pane(id);
        self.arrange();
        id
    }

    fn open(&mut self, url: String, how: How) {
        let start = self.focused().is_start();
        if self.focus == self.home || how == How::Tab && !start {
            let id = self.add_tab(url, String::new());
            self.show_tab(id);
            return self.focus_page();
        }
        if how == How::Split && !start {
            self.split(Axis::Row);
        }
        let id = self.focus;
        self.go(id, url);
        self.arrange();
        self.focus_page();
    }

    fn go(&mut self, id: TabId, url: String) {
        let Some(t) = self.tab_mut(id) else { return };
        t.error = None;
        (t.warn, t.probing) = (None, None);
        t.dirty = false;
        if let Page::Live { wv, .. } = &t.page {
            let u = wide(&url);
            if unsafe { wv.Navigate(PCWSTR(u.as_ptr())) }.is_err() {
                self.say(tr!("This URL cannot be opened", "このURLは開けません", "无法打开此网址"));
                return;
            }
            t.loading = true;
        } else {
            t.title.clear();
        }
        t.url = url;
        self.save = true;
    }

    fn ensure(&mut self, id: TabId) {
        let Some(t) = self.tab(id) else { return };
        if !matches!(t.page, Page::None) || t.error.is_some() || (t.url.is_empty() && t.pending.is_none()) {
            return;
        }
        match self.env_state {
            Env::Starting => {}
            Env::None => self.start_env(),
            Env::Ready => {
                let t = self.tab_mut(id).unwrap();
                t.generation += 1;
                t.page = Page::Creating;
                let w = t.wid();
                self.create(w);
            }
        }
    }

    fn no_webview(&self) -> bool {
        self.focused().error.as_deref() == Some(web::missing())
    }

    fn start_env(&mut self) {
        self.env_state = Env::Starting;
        if let Err(e) = web::create_environment(&data_dir("LOCALAPPDATA"), &self.cfg.memory.browser_args) {
            post(Ev::EnvReady(Err(e)));
        }
    }

    fn create(&self, w: Wid) {
        let Some(env) = &self.env else { return };
        let h = webview2_com::CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, c| {
            post(Ev::Controller(w, match (r, c) {
                (Ok(()), Some(c)) => Ok(c),
                (Err(e), _) => Err(web::start_error(&e)),
                _ => Err(tr!("Could not create the page", "ページを作成できません", "无法创建页面").into()),
            }));
            Ok(())
        }));
        if let Err(e) = unsafe { create_page(env, self.hwnd, &self.profile.id, self.secret && w != HELPER, &h) } {
            post(Ev::Controller(w, Err(web::start_error(&e))));
        }
    }

    fn controller_ready(&mut self, w: Wid, r: Result<ICoreWebView2Controller, String>) {
        if w == HELPER {
            let made = r.and_then(|ctl| unsafe {
                let _ = ctl.SetIsVisible(false);
                let _ = ctl.SetParentWindow(self.hwnd);
                let wv = ctl.CoreWebView2().map_err(|e| e.message())?;
                Ok(Page::Live { ctl, wv })
            });
            match made {
                Ok(p) => {
                    self.helper = p;
                    self.run_jobs();
                }
                Err(e) => self.drop_jobs(&e),
            }
            return;
        }
        let keys = self.keys.clone();
        let back = self.cur(w).map(|t| t.at.clone()).filter(|a| a.1 > 0 && self.tab(w.0).is_some_and(|t| t.url == a.0));
        let still = self.cur(w).map(|t| t.pending.as_ref().map_or_else(|| t.url.clone(), NewWindow::url)).filter(|u| video::plays(u));
        let o = PageOptions { dark: self.page_scheme(), save_passwords: self.cfg.general.save_passwords && !self.secret, secret: self.secret, back, still };
        let size = self.inner(self.areas().panes);
        let hwnd = self.hwnd;
        let Some(t) = self.cur(w) else {
            if let Ok(c) = r {
                unsafe {
                    let _ = c.Close();
                }
            }
            return;
        };
        let made = r.and_then(|ctl| unsafe {
            let _ = ctl.SetBounds(rect(size));
            let _ = ctl.SetParentWindow(hwnd);
            let wv = ctl.CoreWebView2().map_err(|e| e.message())?;
            web::attach(w, &ctl, &wv, keys, &o).map_err(|e| e.message())?;
            Ok((ctl, wv))
        });
        match made {
            Err(e) => {
                t.page = Page::None;
                t.error = Some(e);
                if let Some(p) = t.pending.take() {
                    p.finish(None);
                }
            }
            Ok((ctl, wv)) => {
                t.suspended = false;
                t.suspending = false;
                t.audio = false;
                t.dirty = false;
                t.downloads = 0;
                t.zoom = 1.0;
                t.loading = true;
                t.page = Page::Live { ctl, wv };
            }
        }
        self.arrange();
        if w.0 == self.focus {
            self.focus_page();
        }
    }

    fn discard(&mut self, id: TabId) {
        let secret = self.secret;
        let Some(t) = self.tab_mut(id) else { return };
        if let Page::Live { ctl, .. } = std::mem::take(&mut t.page) {
            let_go(t.wid(), secret, t.downloads, ctl);
        }
        t.generation += 1;
        (t.warn, t.probing) = (None, None);
        t.loading = false;
        t.suspended = false;
        t.suspending = false;
        t.audio = false;
        t.dirty = false;
        t.downloads = 0;
        if self.page_full == Some(id) {
            self.set_page_full(None);
        }
    }

    fn kept(&self, url: &str) -> bool {
        site_in(&self.cfg.memory.keep, url) || site_in(&self.keep, url)
    }

    fn stays(&self, t: &Tab) -> bool {
        t.stay || self.group(t.group).is_some_and(|g| g.stay)
    }

    fn manage_memory(&mut self) {
        for t in &mut self.tabs {
            if t.loading || t.audio || t.suspended || t.suspending || t.settle.is_none_or(|s| s.elapsed().as_secs() < SETTLE) {
                continue;
            }
            t.settle = None;
            if let Some((_, wv)) = t.live() {
                web::collect(wv);
            }
        }
        let m = &self.cfg.memory;
        let (s, d) = (m.suspend_after_sec, m.discard_after_min.saturating_mul(60));
        let over = self.over_limit();
        let (mut sleep, mut gone, mut extra) = (vec![], vec![], vec![]);
        for t in &self.tabs {
            let Some(since) = t.hidden.filter(|_| t.live().is_some()) else { continue };
            if t.audio || t.loading || t.downloads > 0 || self.kept(&t.url) {
                continue;
            }
            let age = since.elapsed().as_secs();
            let shown = self.layout.contains(t.id);
            let timeout = d > 0 && age >= d && !shown;
            let tight = over && s > 0 && age >= if shown { s.max(AWAY_DISCARD) } else { s };
            let free = !t.dirty && !self.stays(t);
            if free && timeout {
                gone.push(t.id);
            } else if free && tight {
                extra.push((since, t.id));
            } else if s > 0 && age >= s && !t.suspended && !t.suspending {
                sleep.push(t.id);
            }
        }
        extra.sort();
        let n = extra.len().div_ceil(3);
        gone.extend(extra.into_iter().take(n).map(|e| e.1));
        for id in sleep {
            if let Some(t) = self.tab_mut(id) {
                t.suspending = true;
                if let Some((_, wv)) = t.live() {
                    web::suspend(t.wid(), wv);
                }
            }
        }
        self.keep_one(&mut gone);
        let freed = !gone.is_empty();
        for id in gone {
            self.discard(id);
        }
        if !over {
            self.trim_gap = TRIM_GAP;
        } else if !freed && self.trimmed.is_none_or(|t| t.elapsed().as_secs() >= self.trim_gap) {
            if let Some((_, wv)) = self.tabs.iter().filter(|t| t.hidden.is_none()).find_map(|t| t.live()) {
                web::trim(wv);
                self.trim_gap = if self.trimmed.is_some() { (self.trim_gap * 2).min(300) } else { TRIM_GAP };
                self.trimmed = Some(Instant::now());
            }
        }
    }

    fn keep_one(&mut self, gone: &mut Vec<TabId>) {
        if (self.secret || self.downloads.busy() && !self.cut_by_closing(gone).is_empty()) && !self.tabs.iter().any(|t| t.live().is_some() && !gone.contains(&t.id)) {
            gone.pop();
        }
    }

    fn over_limit(&self) -> bool {
        let limit = self.cfg.memory.limit_mb;
        limit > 0 && self.held / 1_048_576 > limit
    }

    fn check_covered(&mut self) {
        let s = self.cfg.memory.suspend_after_sec;
        let now = s > 0 && !self.minimized && unsafe { is_covered(self.hwnd) };
        if !now {
            self.covered_since = None;
        }
        let since = now.then(|| *self.covered_since.get_or_insert_with(Instant::now));
        let covered = since.is_some_and(|t| t.elapsed().as_secs() >= s);
        if covered == self.covered {
            return;
        }
        self.covered = covered;
        unsafe {
            if covered {
                SetTimer(Some(self.hwnd), COVER_TIMER, 200, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), COVER_TIMER);
            }
        }
        self.arrange();
    }

    fn measure_ram(&mut self) {
        let mut pids = vec![std::process::id()];
        if let Some(e) = &self.env {
            pids.extend(web::process_ids(e));
        }
        let now: Vec<(u32, u64)> = pids.into_iter().filter_map(|p| Some((p, private_bytes(p)?))).collect();
        self.before.retain(|p, _| now.iter().any(|n| n.0 == *p));
        self.ram = Some(now.iter().map(|n| n.1).sum());
        self.held = now.iter().map(|n| n.1.max(self.before.get(&n.0).copied().unwrap_or(0))).sum();
    }

    fn give_back(&mut self) {
        let target = self.cfg.memory.target_mb;
        let over = target > 0 && self.ram.is_some_and(|r| r / 1_048_576 > target);
        if !over || self.gave.is_some_and(|t| t.elapsed().as_secs() < self.give_gap) || in_use() {
            return;
        }
        if self.tabs.iter().any(|t| t.loading || matches!(t.page, Page::Creating) || t.hidden.is_none() && t.settle.is_some() && !t.audio) {
            return;
        }
        self.release();
        self.gave = Some(Instant::now());
        self.give_gap = (self.give_gap * 10).min(GIVE_GAP_MAX);
    }

    fn release(&mut self) {
        let Some(e) = &self.env else { return };
        for p in web::process_ids(e) {
            let Some(n) = private_bytes(p) else { continue };
            if release_unused(p) {
                self.before.insert(p, n);
            }
        }
    }

    fn give_back_loading(&mut self) {
        let busy = self.tabs.iter().any(|t| t.live().is_some() && (t.loading || t.hidden.is_none() && t.settle.is_some_and(|s| s.elapsed().as_secs() < SETTLE)));
        if !busy {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), LOAD_TIMER);
            }
            return;
        }
        self.measure_ram();
        if self.ram.is_some_and(|r| r / 1_048_576 > self.cfg.memory.target_mb) {
            self.release();
        }
    }

    fn start_box(&self, r: Rc4) -> Rc4 {
        let f = &self.pal_font;
        let w = (r.w - 2 * f.lh).clamp(0, f.lh * 20);
        Rc4 { x: r.x + (r.w - w) / 2, y: r.y + r.h / 7, w, h: f.lh * 2 }
    }

    fn page_box(&self) -> Option<Rc4> {
        if self.page_full.is_some() || !self.focused().blank() {
            return None;
        }
        let r = self.layout.rects(self.areas().panes).into_iter().find(|r| r.0 == self.focus)?.1;
        Some(self.start_box(self.inner(r)))
    }

    fn address(&self) -> (Rc4, &Font) {
        match self.page_box() {
            Some(r) => (Rc4 { x: r.x + self.pal_font.lh, w: (r.w - 2 * self.pal_font.lh).max(0), ..r }, &self.pal_font),
            None => {
                let (r, cw) = (self.bar_rects(self.areas().strip).address, self.bar.cw);
                (Rc4 { x: r.x + cw * 3 / 2, w: (r.w - 3 * cw).max(0), ..r }, &self.bar)
            }
        }
    }

    fn place_addr(&self) {
        let (r, f) = self.address();
        self.addr.place(r, f);
    }

    fn open_addr(&mut self, text: &str) {
        self.addr_left = false;
        self.addr_auto = self.wants_addr();
        if self.addr.open {
            self.addr.focus();
            return self.addr.select_all();
        }
        self.notice = None;
        self.addr.open = true;
        self.place_addr();
        self.addr.show(text);
        self.redraw();
    }

    fn close_addr(&mut self) {
        if self.addr.open {
            let back = self.addr.focused();
            self.addr.hide();
            self.redraw();
            if back && self.wants_addr() {
                unsafe {
                    let _ = SetFocus(Some(self.hwnd));
                }
            } else if back {
                self.focus_page();
            }
        }
    }

    fn arrange(&mut self) {
        self.tidy();
        self.place_addr();
        let area = self.areas().panes;
        let full = self.page_full;
        let client = self.client();
        let rects: HashMap<TabId, Rc4> = match full {
            Some(id) => HashMap::from([(id, client)]),
            None => self.layout.rects(area).into_iter().map(|(t, r)| (t, self.inner(r))).collect(),
        };
        let minimized = self.minimized || self.covered;
        let since = self.covered_since.filter(|_| self.covered);
        for t in &mut self.tabs {
            match rects.get(&t.id).filter(|_| !minimized) {
                Some(r) => {
                    if let Page::Live { ctl, .. } = &t.page {
                        unsafe {
                            let _ = ctl.SetBounds(rect(*r));
                            let _ = ctl.SetIsVisible(t.warn.is_none());
                        }
                    }
                    t.hidden = None;
                    t.suspended = false;
                    t.suspending = false;
                }
                None => {
                    if let Page::Live { ctl, .. } = &t.page
                        && !t.suspended
                    {
                        unsafe {
                            let _ = ctl.SetIsVisible(false);
                        }
                    }
                    t.hidden.get_or_insert_with(|| since.unwrap_or_else(Instant::now));
                }
            }
        }
        if !minimized {
            for id in rects.into_keys() {
                self.ensure(id);
            }
        }
        let waiting: Vec<TabId> = self.tabs.iter().filter(|t| t.pending.is_some()).map(|t| t.id).collect();
        for id in waiting {
            self.ensure(id);
        }
        self.redraw();
    }

    fn redraw(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn say(&mut self, s: &str) {
        self.notice = Some((s.into(), Instant::now()));
        self.redraw();
    }

    fn secret_name(&self) -> &'static str {
        tr!("Private", "シークレット", "无痕")
    }

    fn update_caption(&self) {
        let who = if self.profile.id.is_empty() { String::new() } else { trf!(" ({})", "（{}）", "（{}）", self.profile.name) };
        let who = if self.secret { trf!("{} (Private)", "{}（シークレット）", "{}（无痕）", who) } else { who };
        let t = wide(&format!("{} - Kanso{who}", self.focused().name()));
        unsafe {
            let _ = SetWindowTextW(self.hwnd, PCWSTR(t.as_ptr()));
        }
    }

    fn wants_addr(&self) -> bool {
        !self.addr_left && self.focused().blank() && self.page_full.is_none()
    }

    fn focus_page(&mut self) {
        if self.pal.open || self.minimized || unsafe { GetForegroundWindow() } != self.hwnd {
            return;
        }
        if self.carried || DRAG.get() == self.hwnd {
            return;
        }
        let want = self.wants_addr();
        if self.addr.open && (want || !self.addr_auto) {
            return self.addr.focus();
        }
        if want {
            self.addr_auto = true;
            self.addr.open = true;
            self.place_addr();
            self.addr.show("");
            return self.redraw();
        }
        if self.addr.open {
            self.addr.hide();
            self.redraw();
        }
        unsafe {
            match self.focused().live().filter(|_| self.focused().warn.is_none()) {
                Some((c, _)) => {
                    let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
                None => {
                    if GetFocus() != self.hwnd {
                        let _ = SetFocus(Some(self.hwnd));
                    }
                }
            }
        }
    }

    fn draw(&self) {
        paint(self.hwnd, &self.font, self.colors, |p, _| {
            if self.page_full.is_some() {
                return;
            }
            let a = self.areas();
            if self.fullscreen.is_none() {
                p.with_font(&self.bar, |p| {
                    self.draw_strip(p, a.strip);
                    self.draw_bar(p, a.strip);
                });
            }
            if let Some(m) = a.marks {
                p.with_font(&self.bar, |p| self.draw_marks(p, m));
            }
            for (id, r) in &self.layout.rects(a.panes) {
                let Some(t) = self.tab(*id) else { continue };
                if self.is_split() {
                    let on = *id == self.focus;
                    let (cw, lh) = (p.f.cw, p.f.lh);
                    p.text(Rc4 { x: r.x + cw, y: r.y, w: r.w - 2 * cw, h: lh }, t.name(), if on { p.c.text } else { p.c.dim });
                    if on {
                        let i = self.inner(*r);
                        let h = (lh / 12).max(2);
                        p.fill(Rc4 { y: i.y - h, h, ..i }, p.c.accent);
                    }
                }
                if t.warn.is_some() {
                    self.draw_warn(p, self.inner(*r), t);
                } else if t.live().is_none() {
                    self.draw_empty(p, self.inner(*r), t);
                }
            }
        });
    }

    fn draw_strip(&self, p: &Painter, s: Rc4) {
        let (cw, lh, c) = (p.f.cw, p.f.lh, p.c);
        let row = self.tab_row(s);
        let on = |h: Hit| self.hot == h;
        let all = self.shown().count();
        let last = row.first + row.tabs.len() >= all;
        for (r, h, g, can) in [(row.left, Hit::TabLeft, "\u{E76B}", row.first > 0), (row.right, Hit::TabRight, "\u{E76C}", !last)] {
            let Some(r) = r else { continue };
            if can && on(h) {
                p.pill(r, c.bar);
            }
            p.glyph(r, g, if can { c.text } else { c.line }, true);
        }
        if let Some(r) = row.more {
            p.pill(r, if on(Hit::TabMore) { c.line } else { c.bar });
            p.text_center(r, &format!("+{}", all - row.tabs.len()), c.text);
        }
        let under = |r: Rc4, g: &Group| p.fill(Rc4 { y: r.y + r.h + 1, h: (lh / 10).max(2), ..r }, g.rgb());
        for (id, r) in &row.chips {
            let Some(g) = self.group(*id) else { continue };
            let q = Rc4 { x: r.x + 2, y: r.y + lh / 8, w: r.w - 2 - cw / 2, h: r.h - lh / 4 };
            let q = if g.name.is_empty() { center(q, lh * 3 / 4) } else { q };
            p.round(q, q.h.min(lh * 2 / 3), if on(Hit::Group(*id)) { mix(g.rgb(), c.text, 0.25) } else { g.rgb() });
            if !g.name.is_empty() {
                let w = p.width(&g.name);
                if w <= q.w - cw {
                    p.text_center(q, &g.name, groups::INK);
                } else {
                    p.text(Rc4 { x: q.x + cw / 2, w: q.w - cw, ..q }, &g.name, groups::INK);
                }
            }
            if row.tabs.iter().any(|t| self.tab(t.0).is_some_and(|t| t.group == *id)) {
                under(*r, g);
            }
        }
        for (id, slot) in row.tabs {
            let Some(t) = self.tab(id) else { continue };
            if let Some(g) = self.group(t.group) {
                under(slot, g);
            }
            let cur = id == self.focus;
            let over = on(Hit::Tab(id)) || on(Hit::TabX(id)) || on(Hit::TabR(id));
            let roomy = slot.w >= lh * 3;
            let r = Rc4 { x: slot.x + 2, w: slot.w - 4, ..slot };
            let d = lh * 2 / 3;
            if cur {
                let e = (lh / 12).max(1);
                p.round(r, d, c.accent);
                p.round(Rc4 { x: r.x + e, y: r.y + e, w: r.w - 2 * e, h: r.h - 2 * e }, d - 2 * e, c.tab);
            } else {
                p.round(r, d, if over { c.bar } else { c.panel });
            }
            let size = lh * 2 / 3;
            let shut = self.tab_x(id, slot).filter(|_| over);
            let ic = Rc4 { x: r.x + if roomy || shut.is_some() { cw * 3 / 2 - 2 } else { (r.w - size) / 2 }, y: r.y + (r.h - size) / 2, w: size, h: size };
            let awake = self.layout.contains(id) || (t.live().is_some() && !t.suspended);
            let mut end = r.x + r.w - if roomy { cw - 2 } else { 0 };
            if let Some(x) = shut {
                p.glyph(x, "\u{E8BB}", if on(Hit::TabX(id)) { c.text } else { c.dim }, true);
                end = x.x - cw / 2;
                if let Some(r) = self.tab_reload(id, slot) {
                    let s = if t.loading { Shape::Stop } else { Shape::Reload };
                    icons::draw_sized(p, r, s, if on(Hit::TabR(id)) { c.text } else { c.dim }, lh * 3 / 5);
                    end = r.x - cw / 2;
                }
            }
            if ic.x + ic.w > end {
                continue;
            }
            if t.audio {
                p.glyph(ic, "\u{E767}", c.accent, false);
            } else if t.loading || matches!(t.page, Page::Creating) {
                p.glyph(ic, "\u{E895}", c.accent, false);
            } else if let Some(i) = &t.icon {
                p.icon(ic, i);
            } else {
                p.glyph(ic, "\u{E774}", c.dim, false);
            }
            let x = ic.x + ic.w + cw;
            if roomy && end - x > 2 * cw {
                p.text(Rc4 { x, w: end - x, ..r }, t.name(), if awake { c.text } else { c.dim });
            }
        }
        let h = self.bar_rects(s).home;
        let here = self.focus == self.home;
        if here || on(Hit::Home) {
            p.pill(h, if here { c.tab } else { c.bar });
        }
        icons::draw(p, h, Shape::Home, if here { c.accent } else { c.text });
        let max = if unsafe { IsZoomed(self.hwnd) }.as_bool() { "\u{E923}" } else { "\u{E922}" };
        for ((h, r), g) in self.caption_buttons(s).into_iter().zip(["\u{E921}", max, "\u{E8BB}"]) {
            if on(h) {
                p.fill(r, if h == Hit::Close { [0xC4, 0x2B, 0x1C] } else { c.sel });
            }
            p.glyph(r, g, c.text, true);
        }
    }

    fn draw_bar(&self, p: &Painter, r: Rc4) {
        let (cw, c) = (p.f.cw, p.c);
        if !self.marks {
            p.fill(Rc4 { y: r.y + r.h - 1, h: 1, ..r }, c.line);
        }
        let b = self.bar_rects(r);
        let t = self.focused();
        for (r, h, g) in [
            (b.reload, Hit::Reload, if t.loading { Shape::Stop } else { Shape::Reload }),
            (b.back, Hit::Back, Shape::Back),
            (b.forward, Hit::Forward, Shape::Forward),
            (b.ext, Hit::Ext, Shape::Puzzle),
            (b.downloads, Hit::Downloads, Shape::Download),
            (b.books, Hit::Books, Shape::Books),
            (b.menu, Hit::Menu, Shape::Menu),
        ] {
            if r.w == 0 {
                continue;
            }
            let busy = h == Hit::Downloads && self.downloads.busy();
            icons::draw(p, r, g, if busy { c.accent } else { c.text });
        }
        for (i, (r, (_, ic))) in b.pins.iter().zip(&self.pins).enumerate() {
            let s = p.f.lh * if self.hot == Hit::Pin(i) { 11 } else { 9 } / 10;
            match ic {
                Some(ic) => p.icon(center(*r, s), ic),
                None => icons::draw(p, *r, Shape::Puzzle, c.dim),
            }
        }
        if let Some(m) = self.ram.filter(|_| b.ram.w > 0) {
            p.text_right(Rc4 { w: b.ram.w - cw, ..b.ram }, &format!("{} MB", m / 1_048_576), c.dim);
        }
        if b.address.w > 0 {
            p.pill(b.address, if self.hot == Hit::Address && !self.addr.open { mix(c.bar, c.text, 0.06) } else { c.bar });
        }
        if self.secret {
            let q = Rc4 { y: b.profile.y + (b.profile.h - p.f.lh * 7 / 6) / 2, h: p.f.lh * 7 / 6, ..b.profile };
            p.pill(q, SECRET);
            let ic = if q.w > 2 * q.h { Rc4 { x: q.x + cw, w: p.f.lh, ..q } } else { q };
            p.glyph(ic, "\u{E727}", [0xFF; 3], true);
            if q.w > 2 * q.h {
                p.text(Rc4 { x: ic.x + ic.w + cw / 2, w: q.x + q.w - ic.x - ic.w - cw / 2, ..q }, self.secret_name(), [0xFF; 3]);
            }
        } else {
            let dot = center(b.profile, p.f.lh);
            p.round(dot, dot.w, profile_color(&self.profile));
            let head: String = self.profile.name.chars().take(1).collect();
            p.text_center(dot, &head, [0xFF; 3]);
        }
        if self.addr.open || b.address.w == 0 {
            return;
        }
        let mut l = Rc4 { x: b.address.x + cw * 3 / 2, w: b.address.w - 3 * cw, ..b.address };
        if !t.url.is_empty() {
            l.w = b.video.x - l.x - cw / 2;
            if self.has_login() {
                l.w = b.key.x - l.x - cw / 2;
                p.glyph(b.key, "\u{E8D7}", c.text, false);
            }
            if b.video.w > 0 {
                let on = video::is_light(&t.url);
                icons::draw(p, b.video, Shape::Video, if on { c.accent } else if self.hot == Hit::Video { c.text } else { c.dim });
            }
            let on = self.store.bookmarked(&video::page(&t.url));
            icons::draw(p, b.star, if on { Shape::StarOn } else { Shape::Star }, if on { c.accent } else if self.hot == Hit::Star { c.text } else { c.dim });
            let mut parts = vec![];
            if (t.zoom - 1.0).abs() > 0.005 {
                parts.push(format!("{:.0}%", t.zoom * 100.0));
            }
            if self.kept(&t.url) {
                parts.push(tr!("Keep in memory", "常にアクティブ", "始终活动").into());
            }
            while !parts.is_empty() && text_width(p.f, &parts.join("   ")) > l.w / 2 {
                parts.pop();
            }
            let used = p.text_right(l, &parts.join("   "), c.dim);
            l.w -= if used > 0 { used + cw } else { 0 };
        }
        if let Some((s, _)) = &self.notice {
            let right = b.address.x + b.address.w;
            let w = (text_width(p.f, s) + 5 * cw).min(right - b.tabs_x);
            if w > b.address.w {
                let wide = Rc4 { x: right - w, w, ..b.address };
                p.fill(Rc4 { x: wide.x - cw, w: w + cw, ..wide }, c.bg);
                l.x = wide.x + cw * 3 / 2;
                p.pill(wide, c.bar);
                l.w = w - 3 * cw;
            }
            p.text(l, s, c.accent);
        } else if t.url.is_empty() {
            let s = tr!("Search or enter URL", "検索・URL", "搜索或输入网址");
            self.draw_address(p, l, Some(("\u{E721}", c.dim)), ["", "", s]);
        } else {
            let (head, rest) = t.url.split_at(t.url.find("://").map_or(0, |i| i + 3));
            let host = search::host(&t.url);
            let at = rest.find(host).map_or(0, |i| i + host.len());
            let (site, path) = rest.split_at(at);
            let path = if path == "/" && at > 0 { "" } else { path };
            let safe = head.eq_ignore_ascii_case("https://");
            let mark = if safe { Some(("\u{E72E}", c.dim)) } else { (t.warn.is_none() && secure::is_plain(&t.url)).then_some(("\u{E785}", c.accent)) };
            let (site, path) = if at == 0 { (path, "") } else { (site, path) };
            self.draw_address(p, l, mark, [if safe { "" } else { head }, site, path]);
        }
    }

    fn draw_address(&self, p: &Painter, l: Rc4, mark: Option<(&str, [u8; 3])>, [head, site, path]: [&str; 3]) {
        let (c, cw, s) = (p.c, p.f.cw, p.f.lh * 4 / 5);
        let icon = if mark.is_some() { s + cw / 2 } else { 0 };
        let mut x = l.x;
        let end = l.x + l.w;
        if let Some((g, col)) = mark {
            p.glyph(Rc4 { x, y: l.y + (l.h - s) / 2, w: s, h: s }, g, col, true);
            x += icon;
        }
        for (t, col) in [(head, c.dim), (site, c.text), (path, c.dim)] {
            if x < end {
                x += p.text(Rc4 { x, w: end - x, ..l }, t, col);
            }
        }
    }

    fn mark_rects(&self, b: Rc4) -> (Vec<Rc4>, Option<Rc4>) {
        let (cw, lh) = (self.bar.cw, self.bar.lh);
        let y = b.y + lh / 8;
        let h = b.h - 1 - lh / 4;
        let list = &self.store.bookmarks;
        let more = Rc4 { x: b.x + b.w - lh * 3 / 2, y, w: lh * 4 / 3, h };
        let mut x = b.x + cw / 2;
        let mut out = vec![];
        for (i, m) in list.iter().enumerate() {
            let w = lh * 2 / 3 + cw * 5 / 2 + text_width(&self.bar, m.name()).min(20 * cw);
            let end = if i + 1 == list.len() { b.x + b.w - cw / 2 } else { more.x };
            if x + w > end {
                return (out, Some(more));
            }
            out.push(Rc4 { x, y, w, h });
            x += w;
        }
        (out, None)
    }

    fn draw_marks(&self, p: &Painter, b: Rc4) {
        let (cw, lh, c) = (p.f.cw, p.f.lh, p.c);
        p.fill(Rc4 { y: b.y + b.h - 1, h: 1, ..b }, c.line);
        let (rects, more) = self.mark_rects(b);
        if self.store.bookmarks.is_empty() {
            p.text(Rc4 { x: b.x + cw, w: b.w - 2 * cw, ..b }, tr!("Pages you add with the star appear here", "星の印で追加したページが、ここに並びます", "用星标添加的页面会显示在这里"), c.dim);
        }
        let grab = self.grab.as_ref().filter(|g| g.moved);
        let to = grab.and_then(|g| g.to.as_ref());
        for (i, (r, m)) in rects.iter().zip(&self.store.bookmarks).enumerate() {
            let into = to.is_some_and(|t| (t.row, t.side) == (i, 0));
            if into || (grab.is_none() && self.hot == Hit::Mark(i)) {
                p.round(*r, lh / 2, if into { c.line } else { c.sel });
            }
            let s = lh * 2 / 3;
            let ic = Rc4 { x: r.x + cw * 3 / 4, y: r.y + (r.h - s) / 2, w: s, h: s };
            let folder = m.children.is_some();
            match self.icons.get(&m.url).filter(|_| !folder) {
                Some(i) => p.icon(ic, i),
                None => p.glyph(ic, if folder { "\u{E8B7}" } else { "\u{E774}" }, if folder { c.accent } else { c.dim }, false),
            }
            let x = ic.x + s + cw * 3 / 4;
            p.text(Rc4 { x, w: r.x + r.w - x - cw / 2, ..*r }, m.name(), c.text);
            if let Some(t) = to.filter(|t| t.row == i && t.side != 0) {
                let w = (cw / 4).max(2);
                p.fill(Rc4 { x: if t.side < 0 { r.x } else { r.x + r.w - w }, w, ..*r }, c.accent);
            }
        }
        if let Some(r) = more {
            if self.hot == Hit::MarkMore {
                p.round(r, lh / 2, c.sel);
            }
            p.text_center(r, "»", c.text);
        }
    }

    fn mark_drop(&self, x: i32, y: i32) -> Option<Drop> {
        let b = self.areas().marks?;
        if !(b.y - b.h..b.y + 2 * b.h).contains(&y) {
            return None;
        }
        let (rects, _) = self.mark_rects(b);
        let last = rects.len().checked_sub(1)?;
        let i = rects.iter().position(|r| x < r.x + r.w).unwrap_or(last);
        let part = (x - rects[i].x) * 4 / rects[i].w.max(1);
        if (1..3).contains(&part) && self.store.bookmarks[i].children.is_some() {
            return Some(Drop { parent: vec![i], at: usize::MAX, row: i, side: 0 });
        }
        let right = part >= 2;
        Some(Drop { parent: vec![], at: i + right as usize, row: i, side: if right { 1 } else { -1 } })
    }

    fn mark_click(&mut self, i: usize, how: How) {
        let Some(m) = self.store.bookmarks.get(i) else { return };
        match &m.children {
            Some(_) => self.open_drawer(vec![i], 0),
            None => self.open(m.url.clone(), how),
        }
    }

    fn open_drawer(&mut self, path: Vec<usize>, from: usize) {
        let Some(b) = self.areas().marks else { return };
        if drawer::just_closed(&path) {
            return self.focus_page();
        }
        let (rects, more) = self.mark_rects(b);
        let x = path.first().map_or(more, |i| rects.get(*i).copied()).map_or(b.x, |r| r.x);
        let mut at = POINT { x, y: b.y + b.h };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut at);
        }
        let font = Font::new(&self.cfg.theme, unsafe { GetDpiForWindow(self.hwnd) }.max(96));
        drawer::open(self.hwnd, at, path, from, self.store.bookmarks.clone(), self.pictures(), self.colors, font);
    }

    fn capture(&self) {
        unsafe {
            if button() {
                SetCapture(self.hwnd);
            }
        }
    }

    fn book_drag(&mut self, x: i32, y: i32, left: bool) {
        if self.grab.is_none() {
            return;
        }
        if !left {
            self.grab = None;
            return self.redraw();
        }
        let to = self.mark_drop(x, y);
        if let Some(g) = &mut self.grab {
            g.moved |= (x - g.from.0).abs().max((y - g.from.1).abs()) >= self.font.lh / 3;
            g.to = to.filter(|t| !g.paths.iter().any(|p| t.parent.starts_with(p)));
        }
        self.redraw();
    }

    fn load_sites(&mut self) {
        self.tiles = match self.cfg.general.new_tab() {
            _ if self.secret => vec![],
            1 => self.store.frequent(SITES),
            2 => books::pages(&self.store.bookmarks).into_iter().take(SITES).map(|b| (b.url.clone(), b.name().to_string())).collect(),
            _ => vec![],
        };
        self.icons.want(self.tiles.iter().map(|s| s.0.as_str()), self.hwnd, WM_ICON);
    }

    fn site_rects(&self, r: Rc4) -> Vec<Rc4> {
        let lh = self.pal_font.lh;
        let (w, h, g) = (lh * 6, lh * 4, lh / 3);
        let cols = ((r.w - 2 * lh + g) / (w + g)).clamp(0, 4).min(self.tiles.len() as i32);
        let q = self.start_box(r);
        let top = q.y + q.h + lh;
        let rows = (r.y + r.h - top + g) / (h + g);
        if cols == 0 {
            return vec![];
        }
        let x = r.x + (r.w - cols * (w + g) + g) / 2;
        (0..self.tiles.len() as i32).filter(|i| i / cols < rows).map(|i| Rc4 { x: x + i % cols * (w + g), y: top + i / cols * (h + g), w, h }).collect()
    }

    fn site_click(&mut self, id: TabId, i: usize, how: How) {
        let Some((url, _)) = self.tiles.get(i).cloned() else { return };
        self.focus_pane(id);
        if how == How::Tab {
            let new = self.add_tab(url, String::new());
            self.show_tab(new);
            return self.focus_page();
        }
        self.open(url, how);
    }

    fn want_icons(&mut self) {
        self.load_sites();
        if self.marks || shelf::is_open() {
            let urls = books::pages(&self.store.bookmarks).into_iter().map(|b| b.url.as_str());
            self.icons.want(urls, self.hwnd, WM_ICON);
        }
    }

    fn books_changed(&mut self) {
        if self.store.save_bookmarks().is_err() {
            self.say(tr!("Could not save bookmarks", "ブックマークを保存できませんでした", "无法保存书签"));
        }
        self.want_icons();
        self.redraw();
    }

    fn book_menu(&mut self, x: i32, y: i32) {
        let h = self.hit(x, y);
        if let Hit::Pin(i) = h {
            let items = vec![(MENU_UNPIN, tr!("Unpin", "ピン留めを外す", "取消固定")), (MENU_EXT, tr!("Open the extension list", "拡張機能の一覧を開く", "打开扩展程序列表"))];
            MENU.set(Some(Menu { at: POINT { x, y }, items, path: vec![i], confirm: None }));
            unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_MENU, WPARAM(0), LPARAM(0));
            }
            return;
        }
        match h {
            Hit::Mark(i) => self.book_menu_for(x, y, vec![i]),
            Hit::MarkMore | Hit::MarkBar => self.book_menu_for(x, y, vec![]),
            _ => {}
        }
    }

    fn book_menu_for(&mut self, x: i32, y: i32, path: Vec<usize>) {
        let mut items = vec![];
        let mut confirm = None;
        if let Some(b) = books::get(&mut self.store.bookmarks, &path) {
            if let Some(c) = &b.children {
                let n = books::pages(c).len();
                if !c.is_empty() {
                    confirm = Some(trf!("Delete the folder “{}” and the {n} bookmarks inside it?\nThis cannot be undone.", "フォルダー「{}」と、中のブックマーク {n} 件を削除しますか？\n元に戻せません。", "要删除文件夹“{}”及其中的 {n} 个书签吗？\n此操作无法撤销。", b.name()));
                }
            } else {
                items.extend([(MENU_TAB, tr!("Open in new tab", "新しいタブで開く", "在新标签页中打开")), (MENU_SPLIT, tr!("Open in split on the right", "右に分割して開く", "在右侧分屏打开")), (0, "")]);
            }
            items.push((MENU_RENAME, tr!("Rename", "名前を変える", "重命名")));
            if b.children.is_none() {
                items.push((MENU_URL, tr!("Edit link", "リンクを編集", "编辑链接")));
            }
            if path.len() > 1 {
                items.push((MENU_OUT, tr!("Move out of folder", "フォルダーの外に出す", "移出文件夹")));
            }
            items.extend([(MENU_DELETE, tr!("Delete", "削除", "删除")), (0, "")]);
        }
        items.push((MENU_FOLDER, tr!("New folder", "新しいフォルダー", "新建文件夹")));
        items.extend([(0, ""), (MENU_MANAGE, tr!("Manage bookmarks", "ブックマークを管理する", "管理书签")), (MENU_HIDE, tr!("Hide bookmarks bar", "ブックマークバーを隠す", "隐藏书签栏"))]);
        MENU.set(Some(Menu { at: POINT { x, y }, items, path, confirm }));
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_MENU, WPARAM(0), LPARAM(0));
        }
    }

    fn book_cmd(&mut self, cmd: u32, path: Vec<usize>) {
        let list = &mut self.store.bookmarks;
        match cmd {
            MENU_HIDE => self.act(Action::BookmarkBar),
            MENU_MANAGE => self.act(Action::BookmarkManage),
            MENU_EXT => self.act(Action::Extensions),
            MENU_UNPIN => {
                if let Some((id, _)) = path.first().and_then(|i| self.pins.get(*i)) {
                    let id = id.clone();
                    self.toggle_pin(&id);
                }
            }
            MENU_TAB | MENU_SPLIT => {
                if let Some(u) = books::get(list, &path).map(|b| b.url.clone()) {
                    self.open(u, if cmd == MENU_TAB { How::Tab } else { How::Split });
                }
            }
            MENU_RENAME => {
                if let Some(t) = books::get(list, &path).map(|b| b.name().to_string()) {
                    self.naming = None;
                    self.renaming = path;
                    self.show_palette(Mode::Rename, &t);
                }
            }
            MENU_URL => {
                if let Some(u) = books::get(list, &path).filter(|b| b.children.is_none()).map(|b| b.url.clone()) {
                    self.renaming = path;
                    self.show_palette(Mode::BookUrl, &u);
                }
            }
            MENU_DELETE => {
                books::remove(list, &path);
                self.books_changed();
            }
            MENU_OUT => {
                let Some((_, home)) = path.split_last() else { return };
                let Some((i, up)) = home.split_last() else { return };
                if books::relocate(list, std::slice::from_ref(&path), up, i + 1).is_some() {
                    self.books_changed();
                }
            }
            MENU_FOLDER => {
                let new = Bookmark::folder(tr!("New folder", "新しいフォルダー", "新建文件夹"), vec![]);
                let made = match books::get(list, &path) {
                    Some(b) if b.children.is_some() => books::insert(list, &path, usize::MAX, new),
                    Some(_) => books::insert(list, &path[..path.len() - 1], path[path.len() - 1] + 1, new),
                    None => books::insert(list, &[], usize::MAX, new),
                };
                self.books_changed();
                if let Some(p) = made {
                    self.book_cmd(MENU_RENAME, p);
                }
            }
            _ => {}
        }
    }

    fn warn_buttons(&self, r: Rc4) -> [(bool, Rc4); 2] {
        let (cw, lh) = (self.font.cw, self.font.lh);
        let w = (32 * cw).min((r.w - 7 * cw) / 2).max(0);
        let at = |i: i32| Rc4 { x: r.x + 3 * cw + i * (w + cw), y: r.y + lh * 17 / 2, w, h: lh * 5 / 3 };
        [(false, at(0)), (true, at(1))]
    }

    fn draw_warn(&self, p: &Painter, r: Rc4, t: &Tab) {
        let (cw, lh, c) = (p.f.cw, p.f.lh, p.c);
        let line = |i: i32| Rc4 { x: r.x + 3 * cw, y: r.y + lh * (2 * i + 3) / 2, w: r.w - 6 * cw, h: lh };
        let at = t.warn.as_deref().map(search::host).unwrap_or_default();
        p.text(line(0), tr!("This site is not encrypted", "このサイトは暗号化されていません", "此网站未加密"), c.accent);
        p.text(line(1), at, c.text);
        p.text(line(3), tr!("Others on the network may be able to read or change what you see and what you type.", "通信の途中で、見た内容や入力した内容を読まれたり、書き換えられたりするおそれがあります。", "他人可能会在传输途中读取或篡改您看到和输入的内容。"), c.text);
        p.text(line(4), tr!("Do not enter passwords, card numbers or other private information.", "パスワードやカード番号などは入力しないでください。", "请不要输入密码、银行卡号等信息。"), c.text);
        for (go, b) in self.warn_buttons(r) {
            let hot = self.hot == Hit::Warn(t.id, go);
            p.pill(b, if go { if hot { c.sel } else { c.panel } } else { mix(c.accent, c.text, if hot { 0.15 } else { 0.0 }) });
            let s = if go { tr!("Open anyway (Ctrl+Enter)", "それでも開く（Ctrl+Enter）", "仍要打开（Ctrl+Enter）") } else { tr!("Go back (Enter)", "戻る（Enter）", "返回（Enter）") };
            p.text_center(b, s, if go { c.text } else { [0xFF; 3] });
        }
    }

    fn go_fresh(&mut self, id: TabId, url: String) {
        let src = self.tab(id).and_then(|t| t.live()).map(|l| web::take(|p| unsafe { l.1.Source(p) }));
        if src.is_some_and(|u| u.is_empty() || u == "about:blank") {
            self.discard(id);
        }
        self.go(id, url);
        self.arrange();
    }

    fn answer(&mut self, id: TabId, go: bool) {
        let Some(t) = self.tab_mut(id) else { return };
        let Some(url) = t.warn.take() else { return };
        if go {
            secure::allow(&url);
            self.go_fresh(id, url);
        } else {
            let old = t.live().map(|l| web::take(|p| unsafe { l.1.Source(p) })).filter(|u| !u.is_empty() && u != "about:blank");
            match old {
                Some(u) => t.url = u,
                None => {
                    t.url.clear();
                    t.title.clear();
                    t.icon = None;
                    self.discard(id);
                }
            }
        }
        self.save = true;
        self.arrange();
        self.focus_page();
    }

    fn warn(&mut self, w: Wid, url: String) {
        let Some(t) = self.cur(w) else { return };
        t.loading = false;
        t.probing = None;
        t.url = url.clone();
        t.warn = Some(url);
        self.hot = Hit::None;
        self.save = true;
        self.arrange();
        if w.0 == self.focus {
            self.focus_page();
        }
    }

    fn draw_empty(&self, p: &Painter, r: Rc4, t: &Tab) {
        let (cw, lh) = (p.f.cw, p.f.lh);
        let line = |i: i32| Rc4 { x: r.x + 3 * cw, y: r.y + lh * (i + 1), w: r.w - 6 * cw, h: lh };
        if let Some(e) = &t.error {
            p.text(line(0), e, p.c.accent);
            p.text(line(1), &t.url, p.c.dim);
            if e == web::missing() {
                p.text(line(3), tr!("1. Click here or press Enter to download it from Microsoft", "1. ここをクリックするか Enter を押すと、Microsoft からダウンロードします", "1. 点击这里或按 Enter，从 Microsoft 下载"), p.c.accent);
                p.text(line(4), tr!("2. Open the downloaded MicrosoftEdgeWebview2Setup.exe to install it", "2. ダウンロードした MicrosoftEdgeWebview2Setup.exe を開いて入れます", "2. 打开下载的 MicrosoftEdgeWebview2Setup.exe 进行安装"), p.c.text);
                p.text(line(5), &trf!("3. When it is done, press {} on this screen", "3. 終わったら、この画面で {} を押します", "3. 完成后，在此画面按 {}", self.keys.name(Action::Reload)), p.c.text);
                return;
            }
            p.text(line(3), &trf!("{}  Reload", "{}  再読み込みする", "{}  重新加载", self.keys.name(Action::Reload)), p.c.text);
            return;
        }
        if !t.is_start() {
            p.text(line(0), tr!("Loading", "読み込んでいます", "正在加载"), p.c.dim);
            return;
        }
        if t.id == self.focus && let Some((s, _)) = &self.notice {
            p.text(line(0), s, p.c.accent);
        }
        let (q, f) = (self.start_box(r), &self.pal_font);
        let mine = t.id == self.focus;
        p.pill(q, if mine && self.hot == Hit::Address && !self.addr.open { mix(p.c.bar, p.c.text, 0.06) } else { p.c.bar });
        if !(mine && self.addr.open) {
            p.with_font(f, |p| {
                p.text(Rc4 { x: q.x + f.lh, w: q.w - 2 * f.lh, ..q }, tr!("Search or enter URL", "検索・URL", "搜索或输入网址"), p.c.dim);
            });
        }
        let sites = self.site_rects(r);
        for (i, (q, (url, name))) in sites.iter().zip(&self.tiles).enumerate() {
            let hot = self.hot == Hit::Site(t.id, i);
            p.round(*q, lh / 2, if hot { p.c.sel } else { p.c.panel });
            let s = q.h * 2 / 5;
            let ic = Rc4 { x: q.x + (q.w - s) / 2, y: q.y + q.h / 6, w: s, h: s };
            match self.icons.get(url) {
                Some(i) => p.icon(ic, i),
                None => p.glyph(ic, "\u{E774}", p.c.dim, false),
            }
            p.text_center(Rc4 { x: q.x + cw, y: q.y + q.h - lh * 3 / 2, w: q.w - 2 * cw, h: lh }, name, p.c.text);
        }
        if self.secret {
            let lines = [
                (tr!("Private window", "シークレットウィンドウ", "无痕窗口"), p.c.text),
                (tr!("Pages you visit, searches and tabs are not recorded in Kanso.", "見たページ・検索・タブは、Kanso に記録されません。", "Kanso 不会记录您访问的网页、搜索和标签页。"), p.c.dim),
                (tr!("Sign-ins and cookies are deleted when you close all private windows.", "サインインと Cookie は、シークレットウィンドウをすべて閉じると消えます。", "关闭所有无痕窗口后，登录状态和 Cookie 会被删除。"), p.c.dim),
                (tr!("Downloaded files and new bookmarks stay on this PC.", "ダウンロードしたファイルと、追加したブックマークは残ります。", "下载的文件和新增的书签会保留在此电脑上。"), p.c.dim),
                (tr!("Extensions and the ad blocker do not work here.", "拡張機能と広告ブロックは、ここでは働きません。", "扩展程序和广告拦截在此不起作用。"), p.c.dim),
                (tr!("Websites, your workplace or your internet provider may still see what you do.", "見たサイト・会社や学校・回線の会社には、見たことが分かる場合があります。", "网站、单位或网络服务商仍可能看到您的活动。"), p.c.dim),
            ];
            for (i, (s, c)) in lines.into_iter().enumerate() {
                let y = q.y + q.h + lh + i as i32 * lh * 3 / 2;
                if y + lh < r.y + r.h {
                    p.text_center(Rc4 { x: r.x + cw, y, w: r.w - 2 * cw, h: lh }, s, c);
                }
            }
        }
        if self.cfg.general.shortcuts && !self.secret {
            p.with_font(&self.pal_font, |p| self.draw_shortcuts(p, r, &sites));
        }
    }

    fn draw_shortcuts(&self, p: &Painter, r: Rc4, sites: &[Rc4]) {
        use Action::*;
        let (cw, lh) = (p.f.cw, p.f.lh * 5 / 4);
        let mut list: Vec<(&str, &str)> = [TabNew, Palette, Links, SplitRight, BookmarkBar, History].iter().map(|a| (a.label(), self.keys.name(*a))).filter(|l| !l.1.is_empty()).collect();
        let wide = |f: fn(&(&str, &str)) -> usize, l: &[(&str, &str)]| l.iter().map(|x| p.width(if f(x) == 0 { x.0 } else { x.1 })).max().unwrap_or(0);
        let w = (wide(|_| 0, &list) + 4 * cw + wide(|_| 1, &list)).min(r.w - 4 * cw);
        let (x, end) = (r.x + r.w - w - 3 * cw, r.y + r.h - p.f.lh);
        let top = sites.iter().filter(|s| s.x + s.w > x - cw).map(|s| s.y + s.h).max().unwrap_or(r.y) + p.f.lh;
        list.truncate(((end - top) / lh).max(0) as usize);
        for (i, (name, key)) in list.iter().enumerate() {
            let q = Rc4 { x, y: end - lh * (list.len() - i) as i32, w, h: lh };
            let used = p.text_right(q, key, p.c.dim);
            p.text(Rc4 { w: w - used - cw, ..q }, name, p.c.text);
        }
    }

    fn set_window_full(&mut self, on: bool) {
        unsafe {
            if on && self.fullscreen.is_none() {
                let mut wp = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(self.hwnd, &mut wp);
                let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
                self.fullscreen = Some(wp);
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN).0 as isize);
                let m = mi.rcMonitor;
                let _ = SetWindowPos(self.hwnd, None, m.left, m.top, m.right - m.left, m.bottom - m.top, SWP_NOZORDER | SWP_FRAMECHANGED);
            } else if !on && let Some(wp) = self.fullscreen.take() {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN).0 as isize);
                let _ = SetWindowPlacement(self.hwnd, &wp);
                let _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
            }
        }
    }

    fn set_page_full(&mut self, id: Option<TabId>) {
        if self.page_full == id {
            return;
        }
        self.page_full = id;
        self.set_window_full(id.is_some());
        post(Ev::Resized);
    }

    fn zoom_text(&self) -> String {
        format!("{:.0}%", self.focused().zoom * 100.0)
    }

    fn show_menu(&mut self) {
        use Action::*;
        use menu::{Item, Kind, Pick};
        if menu::just_closed() {
            return self.focus_page();
        }
        let act = |icon, a: Action| Item::new(icon, a.label(), self.keys.name(a), Kind::Do(Pick::Act(a)));
        let named = |icon, label: &str, a: Action| Item::new(icon, label, self.keys.name(a), Kind::Do(Pick::Act(a)));
        let sub = |icon, g: usize| {
            let (name, _, list) = &crate::keys::GROUPS[g];
            Item::new(icon, lang::pick(*name), "", Kind::Sub(list.iter().map(|a| act("", *a)).collect()))
        };
        let items = vec![
            named("\u{E80F}", tr!("Home", "ホーム", "主页"), TabNew),
            named("\u{E7A7}", tr!("Reopen closed tab", "閉じたタブを開き直す", "重新打开关闭的标签页"), TabReopen),
            Item::line(),
            named("\u{E78B}", tr!("New window", "新しいウィンドウ", "新窗口"), WindowNew),
            named("\u{E727}", tr!("New private window", "新しいシークレットウィンドウ", "新建无痕窗口"), WindowSecret),
            Item::line(),
            Item::new("\u{E71E}", tr!("Zoom", "ズーム", "缩放"), "", Kind::Zoom(self.zoom_text())),
            Item::line(),
            sub("\u{E734}", 3),
            named("\u{E81C}", tr!("History", "履歴", "浏览记录"), History),
            named("\u{E896}", tr!("Downloads", "ダウンロード", "下载"), Downloads),
            sub("\u{EA86}", 6),
            sub("\u{E77B}", 5),
            Item::line(),
            sub("\u{E7C4}", 1),
            sub("\u{E7C3}", 2),
            sub("\u{E8A0}", 4),
            Item::new("\u{E749}", tr!("Print", "印刷", "打印"), "Ctrl+P", Kind::Do(Pick::Print)),
            Item::line(),
            named("\u{E713}", tr!("Settings", "設定", "设置"), Settings),
            Item::line(),
            Item::new("", tr!("Close Kanso", "Kanso を閉じる", "关闭 Kanso"), "", Kind::Do(Pick::Quit)),
        ];
        let strip = self.areas().strip;
        let b = self.bar_rects(strip).menu;
        let mut at = POINT { x: b.x + b.w, y: strip.y + strip.h };
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut at);
        }
        let font = Font::new(&self.cfg.theme, unsafe { GetDpiForWindow(self.hwnd) }.max(96));
        menu::open(self.hwnd, at, false, items, self.colors, font);
    }

    fn show_palette(&mut self, mode: Mode, text: &str) {
        let area = self.client();
        let mut o = POINT::default();
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut o);
        }
        QUEUE.with_borrow_mut(|q| q.retain(|(at, e)| *at != At::Win(self.hwnd) || !matches!(e, Ev::PaletteBlur)));
        self.pal.show(mode, text, area, (o.x, o.y), &self.pal_font);
        self.palette_input();
        self.pal.reveal();
    }

    fn page_scheme(&self) -> Option<bool> {
        if self.dark { self.cfg.general.dark.then_some(true) } else { Some(false) }
    }

    fn apply_theme(&mut self, name: &str) {
        let before = self.page_scheme();
        (self.colors, self.dark) = theme::colors(name, &self.cfg.theme);
        color_frame(self.hwnd, self.colors, self.dark);
        self.pal.set_colors(self.colors);
        self.addr.set_colors(self.colors);
        let now = self.page_scheme();
        if now != before
            && let Some((_, wv)) = self.tabs.iter().find_map(|t| t.live())
        {
            web::set_scheme(wv, now);
        }
        self.redraw();
    }

    fn apply_font(&mut self, name: &str) {
        let t = crate::store::Theme { font: name.into(), ..self.cfg.theme.clone() };
        let d = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let _old = std::mem::replace(&mut self.pal_font, list_font(&t, d));
        self.font = Font::new(&t, d);
        self.bar = Font::new(&t, d);
        self.pal.set_font(&self.pal_font);
        self.arrange();
        self.redraw();
    }

    fn hide_palette(&mut self) {
        if std::mem::take(&mut self.trying) {
            let name = self.theme.clone();
            self.apply_theme(&name);
        }
        if std::mem::take(&mut self.trying_font) {
            let name = self.cfg.theme.font.clone();
            self.apply_font(&name);
        }
        if self.pal.open {
            self.pal.open = false;
            unsafe {
                let fg = GetForegroundWindow();
                if let Some(s) = settings::window(self.hwnd) {
                    if fg == self.pal.hwnd || fg == self.hwnd {
                        let _ = SetForegroundWindow(s);
                        let _ = SetFocus(Some(s));
                    }
                } else if fg == self.pal.hwnd || fg == self.hwnd {
                    let _ = SetForegroundWindow(self.hwnd);
                    let _ = SetFocus(Some(self.hwnd));
                }
            }
            self.pal.hide();
            self.focus_page();
        }
    }

    fn refresh_downloads(&mut self) {
        if self.pal.mode == Mode::Downloads {
            self.refresh_palette();
            self.time_downloads();
        }
    }

    fn time_downloads(&self) {
        unsafe {
            if self.pal.open && self.pal.mode == Mode::Downloads && self.downloads.busy() {
                SetTimer(Some(self.hwnd), DOWNLOAD_TIMER, 500, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), DOWNLOAD_TIMER);
            }
        }
    }

    fn follow_downloads(&mut self) {
        let was = self.downloads.busy();
        self.downloads.update();
        if was != self.downloads.busy() {
            self.redraw();
        }
        let hot = self.pal.hot;
        self.refresh_downloads();
        self.pal.hot = hot;
        self.time_downloads();
    }

    fn refresh_palette(&mut self) {
        if !self.pal.open {
            return;
        }
        let mut order: Vec<&Tab> = self.tabs.iter().filter(|t| !t.is_start()).collect();
        order.sort_by_key(|t| std::cmp::Reverse(t.seen));
        let tabs = order
            .into_iter()
            .map(|t| TabInfo { id: t.id, title: t.name().into(), url: t.url.clone(), current: t.id == self.focus })
            .collect();
        let profiles = if self.pal.mode == Mode::Profiles { self.store.all_profiles() } else { vec![] };
        let s = Source { tabs, store: &self.store, keys: &self.keys, search: &self.cfg.general.search, own_search: &self.cfg.general.own_search, profiles, logins: &self.logins, themes: theme::names(&self.cfg.theme), theme: &self.theme, fonts: &self.fonts, font: &self.cfg.theme.font, startup: self.store.startup(self.cfg.general.restore), added: &self.added, found: &self.found, downloads: &self.downloads.list, secret: self.secret, profile: &self.profile.id };
        self.pal.refresh(&s);
    }

    fn palette_input(&mut self) {
        if !self.pal.open {
            return;
        }
        if self.pal.read_input() {
            self.pal.links = None;
            let t = self.focused();
            let w = t.wid();
            match t.live() {
                Some((_, wv)) => web::run_script(wv, web::LINKS_SCRIPT, move |j| post(Ev::Links(w, j))),
                None => self.pal.links = Some(vec![]),
            }
        }
        self.refresh_palette();
    }

    fn choose(&mut self, mods: u8) {
        let Some(Item { what, .. }) = self.pal.items.get(self.pal.sel).cloned() else { return };
        let how = how(mods);
        match what {
            What::Pin(id) => return self.toggle_pin(&id),
            _ => {}
        }
        self.hide_palette();
        match what {
            What::Pin(_) => {}
            What::Tab(id) => {
                if how == How::Split && !self.layout.contains(id) {
                    self.split(Axis::Row);
                }
                self.show_tab(id);
                self.focus_page();
            }
            What::Act(a) => self.act(a),
            What::Url(u) | What::Book(u) | What::Hist(u) => self.open(u, how),
            What::Link(i, u) => {
                if how != How::Here && (u.starts_with("http://") || u.starts_with("https://")) {
                    self.open(u, how);
                } else if let Some((_, wv)) = self.focused().live() {
                    web::run_script(wv, &web::click_script(i), |_| {});
                }
            }
            What::Profile(id) => {
                if id != self.profile.id {
                    self.open_profile(&id);
                }
            }
            What::NewProfile(n) => match self.store.add_profile(&n) {
                Ok(p) => self.open_profile(&p.id),
                Err(_) => self.say(tr!("Could not create the profile", "プロファイルを作れませんでした", "无法创建用户配置")),
            },
            What::Login(u) => self.fill_login(&u),
            What::Engine(name, url) => {
                let own = url == self.cfg.general.own_search;
                let ok = self.store.set_search(Some(url.as_str()).filter(|_| !own));
                self.cfg.general.search = url;
                self.say(&if ok { trf!("Search engine set to {name}", "検索エンジンを「{name}」にしました", "搜索引擎已设为“{name}”") } else { tr!("Could not save the setting", "設定を保存できませんでした", "无法保存设置").into() });
            }
            What::Startup(v) => {
                let ok = self.store.set_startup(v);
                self.say(if ok { tr!("This takes effect the next time you open a window", "次にウィンドウを開いたときから、この設定で開きます", "下次打开窗口时生效") } else { tr!("Could not save the setting", "設定を保存できませんでした", "无法保存设置") });
            }
            What::Theme(n) => {
                self.trying = false;
                self.theme = n.clone();
                self.apply_theme(&n);
                if !theme::save(&self.store.dir, &n) {
                    self.say(tr!("Could not save the theme", "テーマを保存できませんでした", "无法保存主题"));
                }
            }
            What::Font(n) => {
                self.trying_font = false;
                self.apply_font(&n);
                if !self.store.set_font(&n) {
                    self.say(tr!("Could not save the font", "フォントを保存できませんでした", "无法保存字体"));
                }
                self.font_name = n.clone();
                self.cfg.theme.font = n;
            }
            What::Ext(id, Some(page)) => self.open(format!("chrome-extension://{id}/{page}"), How::Tab),
            What::Ext(_, None) => self.say(tr!("This extension has no page to open. It works automatically inside web pages", "この拡張機能に開く画面はありません。ページの中で自動的に働きます", "此扩展程序没有可打开的页面，会在网页中自动工作")),
            What::AddExt(id) => {
                if let Some(f) = self.found.iter().find(|f| f.id == id).cloned() {
                    self.add_ext(&f.dir, &f.id);
                }
            }
            What::Rename(t) if self.naming.is_some() => {
                let id = self.naming.take();
                if let Some(g) = self.groups.iter_mut().find(|g| Some(g.id) == id) {
                    g.name = t.trim().to_string();
                }
                self.save = true;
                self.redraw();
            }
            What::Rename(t) => {
                let path = std::mem::take(&mut self.renaming);
                if let Some(b) = books::get(&mut self.store.bookmarks, &path) {
                    b.title = t;
                    self.books_changed();
                }
            }
            What::BookUrl(u) => {
                let path = std::mem::take(&mut self.renaming);
                if let Some(b) = books::get(&mut self.store.bookmarks, &path).filter(|b| b.children.is_none()) {
                    b.url = u;
                    self.books_changed();
                }
            }
            What::WebStore => self.open(webstore::HOME.into(), How::Tab),
            What::PickExt => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_PICK, WPARAM(1), LPARAM(0));
            },
            What::ClearLogins => {
                let ok = vault::clear(&self.store.dir);
                if ok {
                    self.sites.clear();
                }
                self.say(if ok { tr!("Imported passwords deleted", "インポートしたパスワードを削除しました", "已删除导入的密码") } else { tr!("Could not delete", "消せませんでした", "无法删除") });
            }
            What::GotDir => shell_open("shell:Downloads"),
            What::Got(p) => {
                if !std::path::Path::new(&p).exists() {
                    self.say(tr!("File not found. It may have been deleted or moved", "ファイルが見つかりません。消したか、移したようです", "找不到文件，可能已被删除或移动"));
                } else if self.downloads.list.iter().any(|g| g.path == p && !g.done()) {
                    self.say(tr!("Still downloading", "まだ受信が終わっていません", "尚未下载完成"));
                } else if how == How::Tab {
                    show_in_folder(&p);
                } else {
                    shell_open(&p);
                }
            }
            What::ClearHistory => {
                self.store.clear_history();
                self.load_sites();
                self.say(tr!("Browsing history cleared", "閲覧履歴の一覧を消しました", "已清除浏览记录"));
            }
            What::Cancel => {}
        }
    }

    fn ext_root(&self) -> PathBuf {
        let p = if self.profile.id.is_empty() { "main" } else { &self.profile.id };
        data_dir("LOCALAPPDATA").join("Extensions").join(p)
    }

    fn add_ext(&mut self, src: &std::path::Path, key: &str) {
        let Some(name) = ext::read_name(src) else {
            self.say(tr!("This is not an extension folder (no manifest.json)", "拡張機能のフォルダーではありません（manifest.json がありません）", "这不是扩展程序文件夹（没有 manifest.json）"));
            return;
        };
        match ext::copy_in(src, &self.ext_root(), key) {
            Ok(dir) => {
                self.say(&trf!("Adding “{name}”", "「{name}」を追加しています", "正在添加“{name}”"));
                self.jobs.push_back(Job::Add(dir, name));
                self.run_jobs();
            }
            Err(_) => self.say(tr!("Could not copy the extension", "拡張機能を写せませんでした", "无法复制扩展程序")),
        }
    }

    fn run_jobs(&mut self) {
        if self.job_busy {
            return;
        }
        if self.jobs.is_empty() {
            if let Page::Live { ctl, .. } = std::mem::take(&mut self.helper) {
                unsafe {
                    let _ = ctl.Close();
                }
            }
            return;
        }
        let helper = match &self.helper {
            Page::Live { wv, .. } => Some(wv),
            _ => None,
        };
        let Some(wv) = self.tabs.iter().filter(|_| !self.secret).find_map(|t| t.live()).map(|l| l.1).or(helper).cloned() else {
            match self.env_state {
                Env::None => self.start_env(),
                Env::Ready if matches!(self.helper, Page::None) => {
                    self.helper = Page::Creating;
                    self.create(HELPER);
                }
                _ => {}
            }
            return;
        };
        let Some(job) = self.jobs.pop_front() else { return };
        self.job_busy = true;
        match job {
            Job::Add(dir, name) => {
                let (d, n) = (dir.clone(), name.clone());
                if let Err(e) = web::add_extension(&wv, &dir, move |r| post(Ev::ExtAdded(d, n, r))) {
                    post(Ev::ExtAdded(dir, name, Err(e.message())));
                }
            }
            Job::Remove(id) => {
                let i = id.clone();
                if web::remove_extension(&wv, id.clone(), move |ok| post(Ev::ExtRemoved(i, ok))).is_err() {
                    post(Ev::ExtRemoved(id, false));
                }
            }
        }
    }

    fn drop_jobs(&mut self, e: &str) {
        self.helper = Page::None;
        for j in std::mem::take(&mut self.jobs) {
            if let Job::Add(dir, _) = j {
                ext::delete_copy(&dir, &self.ext_root());
            }
        }
        self.say(&trf!("Could not change the extension: {}", "拡張機能を変更できません: {}", "无法更改扩展程序：{}", e.trim()));
    }

    fn toggle_pin(&mut self, id: &str) {
        if let Some(a) = self.added.iter_mut().find(|a| a.id == id) {
            a.pin = !a.pin;
            self.save_exts();
            self.redraw();
        }
    }

    fn refresh_pins(&mut self) {
        let pinned = self.added.iter().filter(|a| a.pin);
        self.pins = pinned.map(|a| (a.id.clone(), ext::icon(&a.dir).and_then(|b| Icon::from_bytes(&b)))).collect();
    }

    fn save_exts(&mut self) {
        self.refresh_pins();
        let ok = serde_json::to_vec_pretty(&self.added).is_ok_and(|b| write_safely(&self.store.dir.join("extensions.json"), &b).is_ok());
        if !ok {
            self.say(tr!("Could not save the extension list", "拡張機能の一覧を保存できませんでした", "无法保存扩展程序列表"));
        }
        self.refresh_palette();
    }

    fn check_ad_block(&mut self) {
        const RENEW: u64 = 14 * 24 * 3600;
        let ours = self.added.iter().any(|a| a.id == webstore::AD_BLOCK);
        let other = self.added.iter().any(|a| {
            let n = a.name.to_lowercase();
            a.id != webstore::AD_BLOCK && ["ublock", "adblock", "adguard"].iter().any(|w| n.contains(w))
        });
        match self.store.ad_block() {
            None if other => {}
            None => self.fetch_ad_block(),
            Some(Some(t)) if ours && now().saturating_sub(t) > RENEW => self.fetch_ad_block(),
            _ => {}
        }
    }

    fn has_ad_block(&self) -> bool {
        self.added.iter().any(|a| webstore::is_ad_block(&a.id))
    }

    fn fetch_ad_block(&mut self) {
        if !self.fetching {
            self.fetching = true;
            webstore::fetch(webstore::AD_BLOCK.into(), self.ext_root(), format!("{}{}", webstore::AD_BLOCK, now()), self.hwnd, WM_AD_BLOCK);
        }
    }

    fn toggle_ad_block(&mut self) {
        if self.has_ad_block() {
            let list = self.added.iter().filter(|a| webstore::is_ad_block(&a.id));
            self.jobs.extend(list.map(|a| Job::Remove(a.id.clone())));
            self.run_jobs();
        } else if self.fetching {
            self.say(tr!("Still downloading. Please wait a moment", "ダウンロード中です。少し待ってください", "正在获取，请稍候"));
        } else {
            self.say(tr!("Downloading the ad blocker", "広告ブロックをダウンロードしています", "正在获取广告拦截程序"));
            self.fetch_ad_block();
        }
    }

    fn setting_pages(&self) -> Vec<Vec<settings::Row>> {
        use settings::{Control::*, Id, next, row};
        let (g, m, t) = (&self.cfg.general, &self.cfg.memory, &self.cfg.theme);
        let step = |list: &[u64], v: u64, unit: &str| {
            let shown = if v == 0 { tr!("Never", "しない", "从不").into() } else { format!("{v} {unit}") };
            Step(shown, next(list, v, -1).is_some(), next(list, v, 1).is_some())
        };
        let themes = theme::names(t);
        let mut theme = row(
            Id::Theme, tr!("Theme", "テーマ", "主题"), "",
            Choice(themes.iter().map(|n| theme::label(n).to_string()).collect(), themes.iter().position(|n| *n == self.theme).unwrap_or(0)),
        );
        theme.swatch = themes.iter().map(|n| theme::colors(n, t).0).map(|c| (c.bg, c.accent)).collect();
        let mut look = vec![
            row(Id::Language, tr!("Language", "言語（Language）", "语言（Language）"), "", Choice(lang::CHOICES.iter().map(|c| c.1.into()).collect(), lang::now())),
            theme,
            row(Id::NewTheme, tr!("Create a theme", "テーマを作成", "创建主题"), tr!("Choose the background, text and accent colors", "背景・文字・アクセントの色を選べます", "可选择背景、文字和强调色"), Button(tr!("Create…", "作成…", "创建…").into())),
            row(Id::Font, tr!("Font", "フォント", "字体"), tr!("Used in the Kanso window", "Kanso の画面で使うフォント", "用于 Kanso 界面"), Button(format!("{}  ▾", t.font))),
            row(
                Id::FontSize, tr!("Font size", "フォントサイズ", "字体大小"), tr!("This window changes when you reopen it", "この設定画面には、開き直すと反映されます", "此设置窗口在重新打开后生效"),
                Step(format!("{}", t.font_size), t.font_size > FONT_SIZES.0, t.font_size < FONT_SIZES.1),
            ),
            row(Id::Address, tr!("Address bar position", "アドレスバーの位置", "地址栏位置"), "", Choice(vec![tr!("Beside the tabs", "タブの横", "标签页旁边").into(), tr!("Below the tabs", "タブの下", "标签页下方").into()], self.two_rows as usize)),
            row(
                Id::Tabs, tr!("Tab layout", "タブの表示方法", "标签页显示方式"),
                [
                    tr!("Tabs shrink down to their icons when the row is full", "入りきらないときは、アイコンだけになるまで縮小します", "放不下时缩小到只剩图标"),
                    tr!("Tabs keep their width. Scroll with the arrows or the mouse wheel", "タブの幅は変えず、矢印かマウスホイールでスクロールします", "标签页宽度不变，用箭头或滚轮滚动"),
                    tr!("Tabs keep their width. The rest are listed under the “+” number", "タブの幅は変えず、入りきらないタブは「+」の数字から選びます", "标签页宽度不变，其余标签页从“+”数字中选择"),
                    tr!("Point at a shrunken tab to show its name and ×", "縮小したタブにマウスを乗せると、名前と×を表示します", "指向缩小的标签页时显示名称和 ×"),
                ][g.tabs()],
                Choice([tr!("Shrink", "縮小", "缩小"), tr!("Scroll", "スクロール", "滚动"), tr!("List", "一覧", "列表"), tr!("Shrink and show name", "縮小して名前を表示", "缩小并显示名称")].map(String::from).to_vec(), g.tabs()),
            ),
            row(Id::Marks, tr!("Show bookmarks bar", "ブックマークバーを表示", "显示书签栏"), tr!("Below the address bar", "アドレスバーの下に表示します", "显示在地址栏下方"), Switch(self.marks)),
            row(Id::Dark, tr!("Show sites in dark mode", "サイトをダークモードで表示", "以深色模式显示网站"), tr!("When off, follows the Windows setting", "オフのときは Windows の設定に従います", "关闭时跟随 Windows 设置"), Switch(g.dark)),
        ];
        if theme::is_own(&self.theme) {
            look.insert(3, row(Id::EditTheme, &trf!("Edit “{}”", "「{}」を編集", "编辑“{}”", self.theme), "", Button(tr!("Edit…", "編集…", "编辑…").into())));
        }
        let engines = search::engines(&g.own_search);
        let startup = self.store.startup(g.restore);
        let all = crate::store::Startup::ALL;
        let start = vec![
            row(
                Id::Browser, tr!("Default browser", "既定のブラウザ", "默认浏览器"),
                if browser::is_default() { tr!("Kanso is your default browser", "Kanso が既定のブラウザです", "Kanso 是默认浏览器") } else { tr!("Choose Kanso in the Windows settings", "Windows の設定画面で Kanso を選んでください", "请在 Windows 设置中选择 Kanso") },
                Button(tr!("Choose…", "設定…", "设置…").into()),
            ),
            row(
                Id::Search, tr!("Search engine", "検索エンジン", "搜索引擎"), "",
                Choice(engines.iter().map(|e| e.0.into()).collect(), engines.iter().position(|e| e.1 == g.search).unwrap_or(0)),
            ),
            row(
                Id::Startup, tr!("On startup", "起動時に開くページ", "启动时打开的页面"), tr!("For this profile only", "このプロファイルにだけ適用されます", "仅适用于此用户配置"),
                Choice(
                    [tr!("Home", "ホーム", "主页"), tr!("Last tabs and home", "前回のタブとホーム", "上次的标签页和主页"), tr!("Last tabs", "前回のタブ", "上次的标签页")].map(String::from).to_vec(),
                    all.iter().position(|s| s.0 == startup).unwrap_or(0),
                ),
            ),
            row(Id::NewTab, tr!("Sites on the home page", "ホームに表示するサイト", "主页上的网站"), "", Choice([tr!("None", "なし", "无"), tr!("Often visited", "よく見るサイト", "经常访问"), tr!("Bookmarks", "ブックマーク", "书签")].map(String::from).to_vec(), g.new_tab())),
            row(Id::Shortcuts, tr!("Show keyboard shortcuts on the home page", "ホームにショートカットキーを表示", "在主页显示快捷键"), tr!("At the bottom right", "右下に表示します", "显示在右下角"), Switch(g.shortcuts)),
            row(Id::AskProfile, tr!("Choose a profile on startup", "起動時にプロファイルを選択", "启动时选择用户配置"), tr!("When off, the last profile opens", "オフのときは、前回のプロファイルで開きます", "关闭时打开上次的用户配置"), Switch(self.store.ask_profile())),
        ];
        let mut safe = vec![
            row(Id::WarnHttp, tr!("Warn before opening insecure sites", "安全でないサイトを開く前に警告", "打开不安全的网站前发出警告"), tr!("Sites that start with http and are not encrypted", "暗号化されていない http のサイトが対象です", "适用于未加密的 http 网站"), Switch(g.warn_http)),
            row(Id::SavePasswords, tr!("Offer to save passwords", "パスワードを保存するか確認", "询问是否保存密码"), tr!("When you sign in to a site", "サイトにログインしたときに確認します", "登录网站时询问"), Switch(g.save_passwords)),
            row(Id::Import, tr!("Import passwords and bookmarks", "パスワードとブックマークをインポート", "导入密码和书签"), tr!("From a file exported by Chrome or another browser", "Chrome などからエクスポートしたファイルを使います", "使用从 Chrome 等浏览器导出的文件"), Button(tr!("Choose file…", "ファイルを選択…", "选择文件…").into())),
        ];
        if !self.sites.is_empty() {
            safe.push(row(Id::ClearLogins, tr!("Delete imported passwords", "インポートしたパスワードを削除", "删除导入的密码"), "", Button(tr!("Delete all…", "すべて削除…", "全部删除…").into())));
        }
        safe.push(row(Id::ClearHistory, tr!("Delete browsing history", "閲覧履歴を削除", "删除浏览记录"), &trf!("{} entries", "現在 {} 件", "现有 {} 条", self.store.history.len()), Button(tr!("Delete all…", "すべて削除…", "全部删除…").into())));
        let ad = self.has_ad_block();
        let others = self.added.iter().filter(|a| !webstore::is_ad_block(&a.id)).count();
        let ext = vec![
            row(Id::AdBlock, tr!("Ad blocker", "広告ブロック", "广告拦截"), if self.fetching { tr!("Downloading…", "ダウンロード中…", "正在下载…") } else { tr!("Uses uBlock Origin Lite", "uBlock Origin Lite を使用します", "使用 uBlock Origin Lite") }, Switch(ad)),
            row(Id::Extensions, tr!("Manage extensions", "拡張機能の管理", "管理扩展程序"), &trf!("{others} installed, not counting the ad blocker", "インストール済み {others} 個（広告ブロックを除く）", "已安装 {others} 个（不含广告拦截）"), Button(tr!("Manage", "管理", "管理").into())),
        ];
        let used = self.ram.map_or(String::new(), |r| trf!("Using {} MB", "現在の使用量 {} MB", "当前使用 {} MB", r / 1_048_576));
        let mut memory = vec![
            row(Id::Target, tr!("Start saving memory at", "メモリの節約を始める使用量", "开始节省内存的用量"), tr!("When Kanso uses more than this in total", "Kanso 全体の使用量がこれを超えると、使っていないメモリを解放します", "当 Kanso 的总用量超过此值时，释放闲置内存"), step(&TARGETS, m.target_mb, "MB")),
            row(Id::Limit, tr!("Unload tabs at", "タブを解放する使用量", "释放标签页的用量"), tr!("Unloaded tabs reload the next time you view them", "解放したタブは、次に表示するときに再読み込みします", "被释放的标签页会在下次查看时重新加载"), step(&LIMITS, m.limit_mb, "MB")),
            row(Id::Suspend, tr!("Suspend tabs after", "タブを休止するまでの時間", "标签页休眠前的时间"), tr!("“Never” also turns off unloading by memory use", "「しない」にすると、使用量による解放も止まります", "设为“从不”时，按用量释放也会停用"), step(&SUSPENDS, m.suspend_after_sec, tr!("s", "秒", "秒"))),
            row(Id::Discard, tr!("Unload tabs after", "タブを解放するまでの時間", "标签页释放前的时间"), tr!("Regardless of memory use", "メモリの使用量に関係なく解放します", "与内存用量无关"), step(&DISCARDS, m.discard_after_min, tr!("min", "分", "分钟"))),
        ];
        let host = self.site_name();
        if !host.is_empty() {
            let fixed = site_in(&m.keep, &self.focused().url);
            let note = if fixed { tr!("Set under keep in the settings file", "設定ファイルの keep で指定されています", "已在设置文件的 keep 中指定") } else { tr!("This site is never suspended or unloaded", "表示中のサイトを、休止も解放もしません", "当前网站不会休眠或释放") };
            memory.push(row(Id::KeepSite, &trf!("Keep {host} always active", "{host} を常にアクティブにする", "让 {host} 始终保持活动"), note, Switch(fixed || self.keep.contains(&host))));
        }
        memory.push(row(Id::FreeNow, tr!("Unload tabs now", "今すぐタブを解放", "立即释放标签页"), &used, Button(tr!("Unload", "解放", "释放").into())));
        let found = match update::state() {
            update::State::Idle => tr!("Check for a new version", "新しいバージョンがあるか確認します", "检查是否有新版本").into(),
            update::State::Checking => tr!("Checking…", "確認中…", "正在检查…").into(),
            update::State::Latest => tr!("You have the latest version", "最新のバージョンです", "已是最新版本").into(),
            update::State::Ready(v) => trf!("{v} is installed. Close all Kanso windows and reopen to use it", "{v} をインストールしました。Kanso をすべて閉じて開き直すと更新されます", "已安装 {v}。关闭所有 Kanso 窗口后重新打开即可使用"),
            update::State::Failed(e) => e.into(),
        };
        let rest = vec![
            row(Id::AutoUpdate, tr!("Automatic updates", "自動アップデート", "自动更新"), tr!("Updates take effect the next time you open Kanso", "次に Kanso を開いたときに更新されます", "下次打开 Kanso 时生效"), Switch(g.auto_update)),
            row(Id::Update, &format!("Kanso {}", update::VERSION), &found, Button(tr!("Check", "確認", "检查").into())),
            row(Id::News, news::TITLE, tr!("What changed in each version", "各バージョンの変更点", "各版本的变化"), Button(tr!("Show", "表示", "查看").into())),
            row(Id::Setup, tr!("Run setup again", "初期設定をやり直す", "重新进行初始设置"), tr!("Opens the next time Kanso starts", "次に Kanso を起動したときに表示します", "下次启动 Kanso 时显示"), Button(tr!("Run again", "やり直す", "重新设置").into())),
            row(Id::Config, tr!("Settings file", "設定ファイル", "设置文件"), tr!("Shortcuts and more. Save it and reopen Kanso to apply", "ショートカットキーなど。保存して Kanso を開き直すと反映されます", "快捷键等。保存后重新打开 Kanso 生效"), Button(tr!("Open", "開く", "打开").into())),
        ];
        vec![look, start, safe, ext, memory, rest]
    }

    fn refresh_settings(&self) {
        if settings::window(self.hwnd).is_none() {
            return;
        }
        let t = crate::store::Theme { font_size: settings::font_size().unwrap_or(self.cfg.theme.font_size), ..self.cfg.theme.clone() };
        let d = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let notice = self.notice.as_ref().filter(|n| n.1.elapsed() < Duration::from_secs(4)).map_or(String::new(), |n| n.0.clone());
        settings::update(self.setting_pages(), self.colors, list_font(&t, d), notice);
    }

    fn pictures(&self) -> shelf::Pictures {
        self.icons.shared(books::pages(&self.store.bookmarks).into_iter().map(|b| b.url.as_str()))
    }

    fn open_shelf(&mut self) {
        let font = list_font(&self.cfg.theme, unsafe { GetDpiForWindow(self.hwnd) }.max(96));
        shelf::open(self.hwnd, self.store.bookmarks.clone(), self.store.rev.get(), shelf::Pictures::new(), self.colors, font);
        self.want_icons();
        self.refresh_shelf(true);
    }

    fn refresh_shelf(&mut self, icons: bool) {
        let rev = self.store.rev.get();
        if shelf::stale(rev) || icons && shelf::is_open() {
            self.want_icons();
            shelf::sync(rev, &self.store.bookmarks, self.pictures());
        }
    }

    fn close_shelf(&mut self) {
        let front = shelf::window(self.hwnd) == Some(unsafe { GetForegroundWindow() });
        shelf::close();
        if front {
            unsafe {
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(Some(self.hwnd));
            }
        }
        self.focus_page();
    }

    fn close_settings(&mut self) {
        let front = settings::window(self.hwnd) == Some(unsafe { GetForegroundWindow() });
        settings::close();
        if front {
            unsafe {
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(Some(self.hwnd));
            }
        }
        self.focus_page();
    }

    fn change_setting(&mut self, id: settings::Id, c: settings::Change) {
        use settings::{Change::*, Id};
        let on = c == Turn(true);
        let ok = match (id, c) {
            (Id::Language, Pick(i)) => {
                let Some(c) = lang::CHOICES.get(i) else { return };
                lang::set(i);
                settings::retitle();
                self.cfg.general.language = c.0.into();
                let ok = self.store.set_config("general", "language", &format!("\"{}\"", c.0));
                let f = self.store.config().0.theme.font;
                if ok && f != self.cfg.theme.font {
                    self.apply_font(&f);
                    (self.font_name, self.cfg.theme.font) = (f.clone(), f);
                }
                ok
            }
            (Id::Theme, Pick(i)) => {
                let Some(n) = theme::names(&self.cfg.theme).get(i).cloned() else { return };
                self.apply_theme(&n);
                self.theme = n;
                theme::save(&self.store.dir, &self.theme)
            }
            (Id::Font, _) => return self.act(Action::Fonts),
            (Id::FontSize, Step(d)) => {
                let v = self.cfg.theme.font_size;
                let v = if d < 0 { (v - 1.0).ceil() } else { (v + 1.0).floor() }.clamp(FONT_SIZES.0, FONT_SIZES.1);
                self.cfg.theme.font_size = v;
                self.font_size = v;
                let n = self.cfg.theme.font.clone();
                self.apply_font(&n);
                self.store.set_config("theme", "font_size", &v.to_string())
            }
            (Id::Address, Pick(i)) => {
                if self.two_rows != (i == 1) {
                    self.act(Action::TwoRows);
                }
                true
            }
            (Id::NewTab, Pick(i)) => {
                let Some(s) = crate::store::General::NEW_TAB.get(i) else { return };
                self.cfg.general.new_tab = s.to_string();
                self.load_sites();
                self.redraw();
                self.store.set_config("general", "new_tab", &format!("\"{s}\""))
            }
            (Id::Tabs, Pick(i)) => {
                let Some(s) = crate::store::General::TABS.get(i) else { return };
                self.cfg.general.tabs = s.to_string();
                self.redraw();
                self.store.set_config("general", "tabs", &format!("\"{s}\""))
            }
            (Id::Shortcuts, Turn(_)) => {
                self.cfg.general.shortcuts = on;
                self.redraw();
                self.store.set_config("general", "shortcuts", &on.to_string())
            }
            (Id::Marks, Turn(_)) => {
                if self.marks != on {
                    self.act(Action::BookmarkBar);
                }
                true
            }
            (Id::Dark, Turn(_)) => {
                self.cfg.general.dark = on;
                if let Some((_, wv)) = self.tabs.iter().find_map(|t| t.live()) {
                    web::set_scheme(wv, self.page_scheme());
                }
                self.store.set_config("general", "dark", &on.to_string())
            }
            (Id::Search, Pick(i)) => {
                let own = self.cfg.general.own_search.clone();
                let Some(url) = search::engines(&own).get(i).map(|e| e.1.to_string()) else { return };
                let ok = self.store.set_search(Some(url.as_str()).filter(|u| *u != own));
                self.cfg.general.search = url;
                ok
            }
            (Id::Startup, Pick(i)) => crate::store::Startup::ALL.get(i).is_some_and(|s| self.store.set_startup(s.0)),
            (Id::AskProfile, Turn(_)) => self.store.set_ask_profile(on),
            (Id::WarnHttp, Turn(_)) => {
                self.cfg.general.warn_http = on;
                secure::set_on(on);
                self.store.set_config("general", "warn_http", &on.to_string())
            }
            (Id::SavePasswords, Turn(_)) => {
                self.cfg.general.save_passwords = on;
                self.store.set_config("general", "save_passwords", &on.to_string())
            }
            (Id::AdBlock, Turn(_)) => {
                if self.has_ad_block() != on {
                    self.toggle_ad_block();
                }
                true
            }
            (Id::Target | Id::Limit | Id::Suspend | Id::Discard, Step(d)) => {
                let m = &mut self.cfg.memory;
                let (list, v, key): (&[u64], _, _) = match id {
                    Id::Target => (&TARGETS, &mut m.target_mb, "target_mb"),
                    Id::Limit => (&LIMITS, &mut m.limit_mb, "limit_mb"),
                    Id::Suspend => (&SUSPENDS, &mut m.suspend_after_sec, "suspend_after_sec"),
                    _ => (&DISCARDS, &mut m.discard_after_min, "discard_after_min"),
                };
                let Some(n) = settings::next(list, *v, d) else { return };
                *v = n;
                self.store.set_config("memory", key, &n.to_string())
            }
            (Id::KeepSite, _) => {
                self.act(Action::TabKeep);
                true
            }
            (Id::FreeNow, _) => {
                self.act(Action::FreeMemory);
                true
            }
            (Id::AutoUpdate, Turn(_)) => {
                self.cfg.general.auto_update = on;
                self.store.set_config("general", "auto_update", &on.to_string())
            }
            (Id::Update, _) => {
                update::check(self.hwnd, WM_UPDATE);
                true
            }
            (Id::Browser, _) => browser::choose(),
            (Id::News, _) => {
                self.close_settings();
                return self.show_news(news::NOTES);
            }
            (Id::Setup, _) => return self.act(Action::Setup),
            (Id::ClearLogins, _) => return self.act(Action::PasswordsClear),
            (Id::ClearHistory, _) => return self.act(Action::HistoryClear),
            (Id::NewTheme | Id::EditTheme, _) => {
                self.close_settings();
                let old = Some(self.theme.clone()).filter(|_| id == Id::EditTheme);
                let font = list_font(&self.cfg.theme, unsafe { GetDpiForWindow(self.hwnd) }.max(96));
                return maker::open(self.hwnd, old, self.colors, self.colors, font);
            }
            (Id::Import | Id::Extensions | Id::Config, _) => {
                self.close_settings();
                return self.act(match id {
                    Id::Import => Action::Import,
                    Id::Extensions => Action::Extensions,
                    _ => Action::Config,
                });
            }
            _ => return,
        };
        if !ok {
            self.say(tr!("Could not save. There may be a mistake in the settings file", "保存できませんでした。設定ファイルに書き間違いがあるかもしれません", "无法保存。设置文件中可能有书写错误"));
        }
    }

    fn translate_page(&mut self, w: Wid) {
        let Some(t) = self.cur(w) else { return };
        let web = t.url.starts_with("http://") || t.url.starts_with("https://") || t.url.starts_with("file://");
        let Some((_, wv)) = t.live().filter(|_| web) else {
            return self.say(tr!("Available while a web page is open", "ページを開いているときに使えます", "打开网页时可用"));
        };
        if t.translate.is_some() {
            web::run_script(wv, crate::translate::BACK_SCRIPT, |_| {});
            t.translate = None;
            crate::translate::set_on(w.0, false);
            return self.say(tr!("Showing the original page", "元の言葉に戻しました", "已显示原文"));
        }
        t.translate = Some(crate::app::Translate { site: site_of(&t.url), turn: crate::translate::next_turn(), busy: false, told: false });
        crate::translate::set_on(w.0, true);
        self.say(tr!("Translating…", "翻訳中…", "正在翻译…"));
        self.translate_more();
    }

    fn translate_more(&mut self) {
        if !self.tabs.iter().any(|t| t.translate.is_some()) {
            unsafe {
                let _ = KillTimer(Some(self.hwnd), TRANSLATE_TIMER);
            }
            return;
        }
        unsafe { SetTimer(Some(self.hwnd), TRANSLATE_TIMER, 800, None) };
        if self.minimized || self.covered {
            return;
        }
        for t in &mut self.tabs {
            if t.hidden.is_some() || t.suspended {
                continue;
            }
            let w = t.wid();
            let Page::Live { wv, .. } = &t.page else { continue };
            let Some(n) = t.translate.as_mut().filter(|n| !n.busy) else { continue };
            n.busy = true;
            let turn = n.turn;
            web::run_script(wv, &crate::translate::collect_script(), move |j| post_tab(w.0, Ev::TranslateFound(w, turn, j)));
        }
    }

    fn show_news(&self, notes: &'static [news::Note]) {
        let font = list_font(&self.cfg.theme, unsafe { GetDpiForWindow(self.hwnd) }.max(96));
        news::open(self.hwnd, notes, self.colors, font);
    }

    fn apply_save_passwords(&self) {
        for t in &self.tabs {
            if let Some((_, wv)) = t.live() {
                web::set_save_passwords(wv, self.cfg.general.save_passwords && !self.secret);
            }
        }
    }

    fn site_name(&self) -> String {
        search::host(&self.focused().url).split(':').next().unwrap_or("").to_string()
    }

    fn has_login(&self) -> bool {
        !self.sites.is_empty() && vault::site(&self.focused().url).is_some_and(|s| self.sites.contains(&s))
    }

    fn password_fill(&mut self) {
        let Some(site) = vault::site(&self.focused().url) else { return };
        let Some(v) = vault::load(&self.store.dir) else {
            self.say(tr!("Could not read the saved passwords", "保存したパスワードを読めません", "无法读取已保存的密码"));
            return;
        };
        self.logins = v.into_iter().filter(|l| l.site == site).map(|l| l.user).collect();
        match self.logins.as_slice() {
            [] => self.say(tr!("No password for this site", "このサイトのパスワードはありません", "没有此网站的密码")),
            [u] => {
                let u = u.clone();
                self.fill_login(&u);
            }
            _ => self.show_palette(Mode::Logins, ""),
        }
    }

    fn fill_login(&mut self, user: &str) {
        let t = self.focused();
        let (Some(site), Some(origin), Some((_, wv))) = (vault::site(&t.url), vault::origin(&t.url), t.live()) else { return };
        let v = vault::load(&self.store.dir).unwrap_or_default();
        let Some(l) = v.iter().find(|l| l.site == site && l.user == user) else { return };
        web::run_script(wv, &vault::fill_script(&origin, l), |r| {
            match r.as_str() {
                "2" => {}
                "1" => post(Ev::Say(tr!("User name filled in. Press again on the next screen", "名前を入力しました。次の画面でもう一度押してください", "已填入用户名。请在下一个画面再按一次"))),
                _ => post(Ev::Say(tr!("No field to fill in was found", "入力できる欄が見つかりません", "找不到可填写的输入框"))),
            }
        });
    }

    fn import(&mut self, path: &std::path::Path) -> String {
        let Ok(raw) = std::fs::read(path) else { return tr!("Could not read the file.", "ファイルを読めませんでした。", "无法读取文件。").into() };
        let text = String::from_utf8_lossy(&raw);
        if text.trim_start_matches('\u{feff}').trim_start().starts_with('<') {
            let v = books::parse_html(&text);
            if v.is_empty() {
                return tr!("No bookmarks were found.", "ブックマークが見つかりませんでした。", "没有找到书签。").into();
            }
            let all = books::pages(&v).len();
            let r = match self.store.add_bookmarks(v) {
                Ok((n, moved)) => trf!(
                    "Added {n} bookmarks.\nAlready there: {} ({moved} of them moved into folders)", "ブックマークを {n} 件追加しました。\nすでにあったもの: {} 件（うち {moved} 件をフォルダーへ移しました）", "已添加 {n} 个书签。\n已存在：{} 个（其中 {moved} 个已移入文件夹）",
                    all.saturating_sub(n)
                ),
                Err(_) => tr!("Could not save bookmarks.", "ブックマークを保存できませんでした。", "无法保存书签。").into(),
            };
            self.want_icons();
            return r;
        }
        let Some((new, skipped)) = vault::parse_csv(&text) else {
            return tr!("This file cannot be imported.\nChoose a CSV file for passwords or an HTML file for bookmarks.", "インポートできないファイルです。\nパスワードは CSV、ブックマークは HTML で書き出したファイルを選んでください。", "此文件无法导入。\n密码请选择导出的 CSV 文件，书签请选择 HTML 文件。").into();
        };
        let Some(mut all) = vault::load(&self.store.dir) else {
            return tr!("Stopped, because the previously imported passwords could not be read.\nNothing was overwritten.", "前にインポートしたパスワードを読めないため、中止しました。\n上書きはしていません。", "无法读取之前导入的密码，因此已中止。\n没有覆盖任何内容。").into();
        };
        let (added, updated) = vault::merge(&mut all, new);
        if !vault::save(&self.store.dir, &all) {
            return tr!("Could not save the passwords.", "パスワードを保存できませんでした。", "无法保存密码。").into();
        }
        self.sites = all.into_iter().map(|l| l.site).collect();
        trf!(
            "Imported passwords into profile “{}”.\nAdded {added}, updated {updated}, unusable rows {skipped}\n\nThe CSV file you chose contains your passwords as plain text.\nWhen you are done, delete it and empty the Recycle Bin.", "プロファイル「{}」にパスワードをインポートしました。\n追加 {added} 件、更新 {updated} 件、使えない行 {skipped} 件\n\n\
             選んだ CSV ファイルには、パスワードがそのまま書かれています。\n用が済んだら削除し、ごみ箱も空にしてください。", "已将密码导入用户配置“{}”。\n新增 {added} 条，更新 {updated} 条，无法使用 {skipped} 行\n\n您选择的 CSV 文件中直接写有密码。\n用完后请删除该文件，并清空回收站。",
            self.profile.name
        )
    }

    fn mark_taskbar(&mut self) {
        if !self.marked && self.store.all_profiles().len() > 1 {
            self.marked = taskbar::mark(self.hwnd, &self.profile).is_ok();
        }
    }

    fn open_profile(&mut self, id: &str) {
        let ok = std::env::current_exe().and_then(|e| {
            unsafe {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
            }
            std::process::Command::new(e).args(["--profile", id]).spawn()
        });
        if ok.is_err() {
            self.say(tr!("Could not open the profile", "プロファイルを開けませんでした", "无法打开用户配置"));
        }
    }

    fn palette_delete(&mut self) {
        let Some(it) = self.pal.items.get(self.pal.sel).cloned() else { return };
        match it.what {
            What::Tab(id) => {
                self.close_tab(id);
            }
            What::Book(u) => {
                self.store.toggle_bookmark(&u, "");
            }
            What::Hist(u) => {
                self.store.forget(&u);
                self.load_sites();
            }
            What::Got(p) => self.downloads.forget(&p),
            What::Ext(id, _) => {
                self.jobs.push_back(Job::Remove(id));
                self.run_jobs();
            }
            _ => return,
        }
        self.redraw();
        self.refresh_palette();
    }

    fn act(&mut self, a: Action) {
        use Action::*;
        if self.pal.open {
            self.hide_palette();
        }
        if a != Open {
            self.close_addr();
        }
        let area = self.areas().panes;
        match a {
            Palette => self.show_palette(Mode::All, ""),
            Commands => self.show_palette(Mode::Commands, ""),
            Open => {
                let u = self.focused().url.clone();
                if self.page_box().is_none() && (self.fullscreen.is_some() || self.page_full.is_some()) {
                    self.show_palette(Mode::Open, &u);
                } else {
                    self.open_addr(&u);
                }
            }
            TabNew => {
                self.show_tab(self.home);
                self.focus_page();
            }
            Links => self.show_palette(Mode::Links, ""),
            Tabs => self.show_palette(Mode::Tabs, ""),
            Bookmarks => self.show_palette(Mode::Bookmarks, ""),
            BookmarkManage => self.open_shelf(),
            BookmarkImport => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_PICK, WPARAM(2), LPARAM(0));
            },
            BookmarkBar => {
                self.marks = !self.marks;
                self.want_icons();
                self.grab = None;
                self.save = true;
                self.arrange();
            }
            History => self.show_palette(Mode::History, ""),
            Downloads => {
                self.downloads.update();
                self.show_palette(Mode::Downloads, "");
                self.time_downloads();
            }
            ProfileAsk => {
                let on = !self.store.ask_profile();
                self.say(if !self.store.set_ask_profile(on) {
                    tr!("Could not save the setting", "設定を保存できませんでした", "无法保存设置")
                } else if on {
                    tr!("The profile picker will be shown from the next start", "次の起動から、プロファイルの選択画面を出します", "从下次启动起显示用户配置选择画面")
                } else {
                    tr!("The last profile will open directly from the next start", "次の起動から、最後に開いたプロファイルをそのまま開きます", "从下次启动起直接打开上次的用户配置")
                });
            }
            Profiles => self.show_palette(Mode::Profiles, ""),
            PasswordFill => self.password_fill(),
            Settings => {
                let t = &self.cfg.theme;
                let d = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
                settings::open(self.hwnd, self.setting_pages(), self.colors, list_font(t, d), t.font_size);
            }
            Setup => {
                let ok = self.store.set_setup(true);
                self.say(if ok { tr!("Close all Kanso windows and start again to see the first-run setup", "Kanso をすべて閉じて起動すると、初期設定が表示されます", "关闭所有 Kanso 窗口后重新启动，即可看到初始设置画面") } else { tr!("Could not save the setting", "設定を保存できませんでした", "无法保存设置") });
            }
            SearchEngine => {
                self.show_palette(Mode::Engines, "");
                let g = &self.cfg.general;
                self.pal.sel = search::engines(&g.own_search).iter().position(|e| e.1 == g.search).unwrap_or(0);
            }
            Startup => {
                let now = self.store.startup(self.cfg.general.restore);
                self.show_palette(Mode::Startup, "");
                self.pal.sel = crate::store::Startup::ALL.iter().position(|v| v.0 == now).unwrap_or(0);
            }
            AdBlock => self.toggle_ad_block(),
            Themes => {
                self.show_palette(Mode::Themes, "");
                self.pal.sel = theme::names(&self.cfg.theme).iter().position(|n| *n == self.theme).unwrap_or(0);
            }
            Fonts => {
                self.fonts = crate::ui::font_names();
                self.show_palette(Mode::Fonts, "");
                self.pal.sel = self.fonts.iter().position(|n| n.eq_ignore_ascii_case(&self.cfg.theme.font)).unwrap_or(0);
                self.pal.step(Move::By(0));
            }
            Extensions => {
                let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
                self.found = ext::discover(&local);
                self.show_palette(Mode::Extensions, "");
            }
            PasswordsClear => self.show_palette(Mode::ConfirmLogins, ""),
            Import => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_PICK, WPARAM(0), LPARAM(0));
            },
            HistoryClear => self.show_palette(Mode::ConfirmClear, ""),
            TabClose => self.close_tab(self.focus),
            TabReopen => match if self.secret { self.secret_closed.pop() } else { self.closed.pop() } {
                Some((u, t)) => {
                    let id = self.add_tab(u, t);
                    self.join(id, 0);
                    self.show_tab(id);
                    self.focus_page();
                }
                None => self.say(tr!("No closed tab to reopen", "開き直せるタブがありません", "没有可以重新打开的标签页")),
            },
            TabNext | TabPrev => {
                let ids: Vec<TabId> = self.shown().map(|t| t.id).collect();
                let n = ids.len();
                if n == 0 {
                    return;
                }
                let j = match (ids.iter().position(|i| *i == self.focus), a == TabNext) {
                    (Some(i), true) => (i + 1) % n,
                    (Some(i), false) => (i + n - 1) % n,
                    (None, next) => if next { 0 } else { n - 1 },
                };
                self.show_tab(ids[j]);
                self.focus_page();
            }
            Tab1 | Tab2 | Tab3 | Tab4 | Tab5 | Tab6 | Tab7 | Tab8 | Tab9 => {
                let id = if a == Tab9 { self.shown().last() } else { self.shown().nth(a as usize - Tab1 as usize) }.map(|t| t.id);
                if let Some(id) = id {
                    self.show_tab(id);
                    self.focus_page();
                }
            }
            WindowNew => self.spawn = Some(false),
            WindowSecret => self.spawn = Some(true),
            TabPin => {
                self.pin(self.focus);
                self.redraw();
            }
            TabGroup => self.new_group(self.focus),
            TabKeep => {
                let host = search::host(&self.focused().url).split(':').next().unwrap_or("").to_string();
                if host.is_empty() {
                    return;
                }
                if let Some(i) = self.keep.iter().position(|k| *k == host) {
                    self.keep.remove(i);
                    self.say(&trf!("{host} can be suspended and unloaded again", "{host} を休止・解放の対象に戻しました", "{host} 已恢复为可休眠、可释放"));
                } else if self.kept(&self.focused().url) {
                    self.say(tr!("Always kept by keep in the settings file", "設定ファイルの keep で対象外になっています", "已由设置文件的 keep 排除"));
                } else {
                    self.say(&trf!("{host} will not be suspended or unloaded", "{host} を常にアクティブにします", "{host} 不会被休眠或释放"));
                    self.keep.push(host);
                }
                self.save = true;
            }
            SplitRight | SplitDown => {
                self.split(if a == SplitRight { Axis::Row } else { Axis::Col });
                self.show_palette(Mode::All, "");
            }
            PaneClose => {
                if self.layout.leaves().len() > 1 {
                    let id = self.focus;
                    self.remove_pane(id);
                    self.arrange();
                    self.focus_page();
                }
            }
            FocusLeft | FocusDown | FocusUp | FocusRight => {
                let s = match a {
                    FocusLeft => Side::Left,
                    FocusDown => Side::Down,
                    FocusUp => Side::Up,
                    _ => Side::Right,
                };
                if let Some(id) = self.layout.neighbor(self.focus, s, area) {
                    self.focus_pane(id);
                    self.focus_page();
                    self.redraw();
                }
            }
            ResizeLeft | ResizeDown | ResizeUp | ResizeRight => {
                let s = match a {
                    ResizeLeft => Side::Left,
                    ResizeDown => Side::Down,
                    ResizeUp => Side::Up,
                    _ => Side::Right,
                };
                if self.layout.resize(self.focus, s, 0.03) {
                    self.save = true;
                    self.arrange();
                }
            }
            Back if self.focused().warn.is_some() => self.answer(self.focus, false),
            Reload if self.focused().warn.is_some() => {
                let u = self.focused().url.clone();
                self.go(self.focus, u);
                self.arrange();
            }
            Back | Forward => {
                if let Some((_, w)) = self.focused().live() {
                    unsafe {
                        let _ = if a == Back { w.GoBack() } else { w.GoForward() };
                    }
                }
            }
            Reload => {
                let id = self.focus;
                if let Some((_, w)) = self.focused().live() {
                    unsafe {
                        let _ = w.Reload();
                    }
                } else if let Some(t) = self.tab_mut(id) {
                    t.error = None;
                    self.arrange();
                }
            }
            VideoOnly => {
                let t = self.focused();
                let (w, u) = (t.wid(), t.url.clone());
                if !video::is_video(&u) {
                    return self.say(tr!("Available while a YouTube video is open", "YouTubeの動画を開いているときに使えます", "打开 YouTube 视频时可用"));
                }
                match t.live() {
                    Some((_, wv)) => web::run_script(wv, video::STATE_SCRIPT, move |j| {
                        let (sec, on): (u64, u8) = serde_json::from_str(&j).unwrap_or_default();
                        post(Ev::Video(w, u, sec, on == 1));
                    }),
                    None => post(Ev::Video(w, u, 0, false)),
                }
            }
            BookmarkToggle => {
                let t = self.focused();
                if t.url.is_empty() {
                    return;
                }
                let (u, n, png) = (video::page(&t.url), t.name().to_string(), t.icon_png.clone());
                let on = self.store.toggle_bookmark(&u, &n);
                if on {
                    self.icons.put(&u, &png);
                    self.want_icons();
                }
                self.say(if on { tr!("Bookmark added", "ブックマークに追加しました", "已添加书签") } else { tr!("Bookmark removed", "ブックマークを解除しました", "已移除书签") });
            }
            Translate => {
                let w = self.focused().wid();
                self.translate_page(w);
            }
            TranslateText => {
                let t = self.focused();
                let w = t.wid();
                if let Some((_, wv)) = t.live() {
                    web::run_script(wv, "String(getSelection())", move |j| post(Ev::TranslateText(w, serde_json::from_str(&j).unwrap_or_default())));
                }
            }
            CopyUrl => {
                let u = video::page(&self.focused().url);
                if !u.is_empty() {
                    let ok = copy(self.hwnd, &u);
                    self.say(if ok { tr!("URL copied", "URLをコピーしました", "已复制网址") } else { tr!("Could not copy", "コピーできませんでした", "无法复制") });
                }
            }
            External => {
                let u = &video::page(&self.focused().url);
                if u.starts_with("http://") || u.starts_with("https://") {
                    shell_open(u);
                }
            }
            TwoRows => {
                self.two_rows = !self.two_rows;
                if !self.store.set_two_rows(self.two_rows) {
                    self.say(tr!("Could not save the address bar position", "段の数を保存できませんでした", "无法保存地址栏位置"));
                }
                self.arrange();
                if self.addr.open {
                    self.place_addr();
                }
            }
            Fullscreen => {
                let on = self.fullscreen.is_none();
                self.page_full = None;
                self.set_window_full(on);
                self.arrange();
            }
            FreeMemory => {
                let mut ids: Vec<TabId> = self
                    .tabs
                    .iter()
                    .filter(|t| {
                        !self.layout.contains(t.id) && t.live().is_some() && !t.audio && !t.dirty && t.downloads == 0 && !self.kept(&t.url) && !self.stays(t)
                    })
                    .map(|t| t.id)
                    .collect();
                self.keep_one(&mut ids);
                let n = ids.len();
                ids.into_iter().for_each(|id| self.discard(id));
                self.say(&if n == 0 { tr!("No tabs to unload", "解放できるタブはありません", "没有可释放的标签页").into() } else { trf!("Tabs unloaded: {n}", "{n}個のタブを解放しました", "已释放 {n} 个标签页") });
            }
            Config => shell_open(&self.store.config_path().to_string_lossy()),
            DevTools => {
                if let Some((_, w)) = self.focused().live() {
                    unsafe {
                        let _ = w.OpenDevToolsWindow();
                    }
                }
            }
        }
    }

    fn record(&mut self, w: Wid) {
        let Some(t) = self.cur(w) else { return };
        if t.loading || t.recorded == t.url {
            return;
        }
        t.recorded = t.url.clone();
        if self.secret {
            return;
        }
        let Some(t) = self.cur(w) else { return };
        let (u, n) = (video::page(&t.url), t.title.clone());
        self.store.visit(&u, &n);
    }

    fn handle(&mut self, e: Ev) {
        match e {
            Ev::EnvReady(Ok(env)) => {
                self.env = Some(env);
                self.env_state = Env::Ready;
                self.arrange();
                self.run_jobs();
            }
            Ev::EnvReady(Err(e)) => {
                self.env_state = Env::None;
                if !self.jobs.is_empty() {
                    self.drop_jobs(&e);
                }
                let shown = self.layout.leaves();
                for t in self.tabs.iter_mut().filter(|t| shown.contains(&t.id) && !t.url.is_empty()) {
                    t.error = Some(if e == web::missing() { e.clone() } else { trf!("Could not start WebView2: {}", "WebView2 を開始できません: {}", "无法启动 WebView2：{}", e.trim()) });
                }
                self.redraw();
            }
            Ev::Controller(w, r) => self.controller_ready(w, r),
            Ev::Plain(w, u, moved) => {
                let hwnd = self.hwnd;
                let Some(t) = self.cur(w) else { return };
                let h = search::host(&u).to_string();
                if moved || t.raised.as_ref().is_some_and(|r| r.0 == h && r.1.elapsed().as_secs() < 10) {
                    return self.warn(w, u);
                }
                t.probing = Some(u.clone());
                t.loading = true;
                secure::probe(w, u, hwnd, WM_PROBE);
                self.redraw();
            }
            Ev::Probed(w, u, r) => {
                let Some(t) = self.cur(w).filter(|t| t.probing.as_ref() == Some(&u)) else { return };
                match r {
                    Probe::No => self.warn(w, u),
                    Probe::Yes => {
                        t.raised = Some((search::host(&u).into(), Instant::now()));
                        self.go_fresh(w.0, secure::https(&u));
                    }
                    Probe::NoSite => {
                        secure::allow_once(&u);
                        self.go_fresh(w.0, u);
                    }
                }
                self.redraw();
            }
            Ev::NavStart(w) => {
                let hidden = self.cur(w).is_some_and(|t| t.warn.is_some());
                if self.cfg.memory.target_mb > 0 {
                    unsafe { SetTimer(Some(self.hwnd), LOAD_TIMER, LOAD_GIVE, None) };
                }
                if let Some(t) = self.cur(w) {
                    t.loading = true;
                    t.dirty = false;
                    t.recorded.clear();
                    (t.warn, t.probing) = (None, None);
                    if let Some(n) = &mut t.translate {
                        (n.turn, n.busy) = (crate::translate::next_turn(), false);
                    }
                }
                if hidden {
                    self.arrange();
                }
                self.redraw();
            }
            Ev::NavDone(w, ok) => {
                self.give_gap = GIVE_GAP;
                if self.cur(w).is_some_and(|t| t.probing.is_some() || t.warn.is_some()) {
                    return;
                }
                if let Some(t) = self.cur(w) {
                    t.loading = false;
                    t.settle = Some(Instant::now());
                    if !ok {
                        t.recorded = t.url.clone();
                    }
                }
                if ok {
                    self.record(w);
                }
                self.redraw();
            }
            Ev::Source(w, u) => {
                if self.cur(w).is_some_and(|t| t.url != u) {
                    self.give_gap = GIVE_GAP;
                }
                if let Some(t) = self.cur(w) {
                    if t.translate.as_ref().is_some_and(|n| n.site != site_of(&u)) {
                        t.translate = None;
                        crate::translate::set_on(w.0, false);
                    }
                    t.url = u;
                    t.settle = Some(Instant::now());
                    self.save = true;
                }
                self.redraw();
            }
            Ev::Title(w, s) => {
                if let Some(t) = self.cur(w) {
                    t.title = s;
                    self.save = true;
                }
                self.record(w);
                if w.0 == self.focus {
                    self.update_caption();
                }
                self.redraw();
            }
            Ev::Audio(w, on) => {
                if let Some(t) = self.cur(w) {
                    t.audio = on;
                    if t.hidden.is_some() {
                        t.hidden = Some(Instant::now());
                    }
                }
                self.redraw();
            }
            Ev::Zoom(w, z) => {
                if let Some(t) = self.cur(w) {
                    t.zoom = z;
                }
                self.redraw();
            }
            Ev::IconsReady => {
                self.icons.collect();
                self.refresh_shelf(true);
                self.redraw();
            }
            Ev::Favicon(w, src, png) => {
                let i = Icon::from_bytes(&png);
                if i.is_some() && !self.secret && books::pages(&self.store.bookmarks).iter().any(|b| search::host(&b.url) == search::host(&src)) {
                    self.icons.put(&src, &png);
                }
                if let Some(t) = self.cur(w) {
                    t.icon = i;
                    t.icon_png = png;
                }
                self.redraw();
            }
            Ev::NewWindow(w, n, user, ctrl) => {
                if self.cur(w).is_none() || (!user && self.focus != w.0) {
                    n.finish(None);
                    return;
                }
                let back = ctrl || self.middle.take().is_some_and(|m| m.elapsed() < Duration::from_secs(1));
                let id = self.add_tab(String::new(), String::new());
                if let Some(t) = self.tab_mut(id) {
                    t.pending = Some(n);
                }
                if back {
                    self.arrange();
                } else {
                    if self.layout.contains(w.0) {
                        self.focus_pane(w.0);
                    }
                    self.show_tab(id);
                }
            }
            Ev::CloseRequested(w) => {
                if self.cur(w).is_some() {
                    self.close_tab(w.0);
                }
            }
            Ev::PageFullscreen(w, on) => {
                if self.cur(w).is_some() {
                    if on && self.focus == w.0 {
                        self.set_page_full(Some(w.0));
                    } else if !on && self.page_full == Some(w.0) {
                        self.set_page_full(None);
                    }
                }
            }
            Ev::PageFocused(w) => {
                if self.cur(w).is_some() && self.focus != w.0 && self.layout.contains(w.0) {
                    self.focus_pane(w.0);
                    self.redraw();
                }
            }
            Ev::ReadAt(w, url, y) => {
                if let Some(t) = self.cur(w) {
                    t.at = (url, y);
                }
            }
            Ev::Video(w, u, sec, on) => {
                if self.cur(w).is_none_or(|t| t.url != u) {
                    return;
                }
                let Some(to) = video::other(&u, sec, on) else { return };
                self.discard(w.0);
                self.go(w.0, to);
                self.arrange();
                self.focus_page();
            }
            Ev::Prepared(w) => {
                let Some(t) = self.cur(w) else { return };
                let Some((_, wv)) = t.live() else { return };
                let wv = wv.clone();
                if let Some(p) = t.pending.take() {
                    t.loading = false;
                    p.finish(Some(&wv));
                } else {
                    let u = wide(&t.url);
                    if unsafe { wv.Navigate(PCWSTR(u.as_ptr())) }.is_err() {
                        t.loading = false;
                        t.error = Some(tr!("This URL cannot be opened", "このURLは開けません", "无法打开此网址").into());
                        self.redraw();
                    }
                }
            }
            Ev::Dirty(w) => {
                if let Some(t) = self.cur(w) {
                    t.dirty = true;
                }
            }
            Ev::StoreAdd(w) => {
                let Some(id) = self.cur(w).and_then(|t| webstore::id_of(&t.url).map(String::from)) else { return };
                if !self.fetching {
                    self.fetching = true;
                    self.say(tr!("Downloading the extension", "拡張機能をダウンロードしています", "正在获取扩展程序"));
                    webstore::fetch(id.clone(), self.ext_root(), format!("{id}{}", now()), self.hwnd, WM_STORE);
                }
            }
            Ev::StoreRemove(w) => {
                let id = self.cur(w).and_then(|t| webstore::id_of(&t.url).map(String::from));
                if let Some(a) = self.added.iter().find(|a| Some(&a.id) == id.as_ref()).cloned() {
                    self.say(&trf!("Removed “{}”. Reload the page to update it", "「{}」を削除しました。ページを再読み込みすると表示も変わります", "已删除“{}”。重新加载页面后显示会更新", a.name));
                    self.jobs.push_back(Job::Remove(a.id));
                    self.run_jobs();
                }
            }
            Ev::StoreDone(add, s) => {
                self.fetching = false;
                self.say(&s);
                if let Some((dir, name)) = add {
                    self.jobs.push_back(Job::Add(dir, name));
                    self.run_jobs();
                }
            }
            Ev::MiddleClick => self.middle = Some(Instant::now()),
            Ev::Download(w, d) => {
                if let Some(t) = self.cur(w) {
                    t.downloads = (t.downloads + d).max(0);
                } else {
                    left_counts(w, d);
                }
                self.downloads.update();
                self.redraw();
                self.refresh_downloads();
            }
            Ev::DownloadNew(op, secret) => {
                self.downloads.start(op, secret);
                self.redraw();
                self.refresh_downloads();
            }
            Ev::DownloadHanded(op) => {
                if let Some(n) = self.downloads.hand_off(&op) {
                    self.say(&trf!("Sent to HyperDownload: {n}", "HyperDownload に渡しました: {n}", "已交给 HyperDownload：{n}"));
                }
                self.redraw();
                self.refresh_downloads();
            }
            Ev::Suspended(w, ok) => {
                if ok {
                    self.give_gap = GIVE_GAP;
                }
                if let Some(t) = self.cur(w) {
                    t.suspending = false;
                    if t.hidden.is_some() {
                        t.suspended = ok;
                    }
                }
                self.redraw();
            }
            Ev::Crashed(w, whole) => {
                if self.cur(w).is_none() {
                    return;
                }
                let ids: Vec<TabId> = if whole { self.tabs.iter().map(|t| t.id).collect() } else { vec![w.0] };
                for id in ids {
                    let seen = self.layout.contains(id);
                    if whole && let Some(t) = self.tab_mut(id) {
                        t.downloads = 0;
                    }
                    self.discard(id);
                    if let Some(t) = self.tab_mut(id)
                        && seen
                        && !t.url.is_empty()
                    {
                        t.error = Some(tr!("The page process stopped", "ページのプロセスが停止しました", "页面进程已停止").into());
                    }
                }
                if whole {
                    self.downloads.stop(true, true);
                    close_left(true, true);
                    self.helper = Page::None;
                    self.job_busy = false;
                    self.jobs.clear();
                    self.env = None;
                    self.env_state = Env::None;
                }
                self.arrange();
            }
            Ev::Links(w, j) => {
                if self.pal.open && self.pal.mode == Mode::Links && self.focused().wid() == w {
                    let raw: Vec<(usize, String, String, u8, u8)> = serde_json::from_str(&j).unwrap_or_default();
                    let v = raw.into_iter().map(|(index, text, url, f, v)| Link { index, text, url, field: f == 1, visible: v == 1 });
                    self.pal.links = Some(v.collect());
                    self.refresh_palette();
                }
            }
            Ev::Act(a) => {
                self.act(a);
                self.redraw();
            }
            Ev::Enter if self.focused().warn.is_some() => self.answer(self.focus, false),
            Ev::Enter if self.no_webview() => shell_open(web::GET_WEBVIEW),
            Ev::Enter => self.act(Action::Open),
            Ev::CtrlEnter => self.answer(self.focus, true),
            Ev::Typed(c) => {
                if !self.pal.open {
                    if !self.focused().is_start() || c == b' ' as u16 {
                        return;
                    }
                    if self.fullscreen.is_none() || self.page_box().is_some() {
                        if !self.addr.open {
                            self.open_addr("");
                        }
                        return self.addr.type_char(c);
                    }
                    self.show_palette(Mode::Open, "");
                }
                self.pal.type_char(c);
            }
            Ev::AddrEnter(mods) => {
                let q = self.addr.text();
                self.close_addr();
                if !q.is_empty() {
                    let u = search::as_url(&q).unwrap_or_else(|| search::search_url(&self.cfg.general.search, &q));
                    self.open(u, how(mods));
                }
            }
            Ev::AddrClose => self.close_addr(),
            Ev::AddrBlur => {
                let fg = unsafe { GetForegroundWindow() };
                let away = self.addr_auto && self.wants_addr() && fg != self.hwnd && fg != self.pal.hwnd;
                if !self.addr.focused() && !away {
                    self.close_addr();
                }
            }
            Ev::PaletteInput => self.palette_input(),
            Ev::PaletteMove(d) => {
                self.pal.step(Move::By(d));
                if let Some(What::Theme(n)) = self.pal.items.get(self.pal.sel).map(|i| i.what.clone()) {
                    self.trying = true;
                    self.apply_theme(&n);
                }
                if let Some(What::Font(n)) = self.pal.items.get(self.pal.sel).map(|i| i.what.clone()) {
                    self.trying_font = true;
                    self.apply_font(&n);
                }
            }
            Ev::PaletteEnter(m) => self.choose(m),
            Ev::PaletteDelete => self.palette_delete(),
            Ev::PaletteClick(x, y) => match self.pal.row_at(y) {
                Some(i) => {
                    self.pal.sel = i;
                    self.choose(web::mods());
                }
                None => self.pal.click_hint(x, y),
            },
            Ev::PaletteHover(y) => self.pal.hover(y),
            Ev::PaletteWheel(d, y) => self.pal.wheel(d, y),
            Ev::PaletteClose => self.hide_palette(),
            Ev::PaletteBlur => self.hide_palette(),
            Ev::Resized => {
                let min = unsafe { IsIconic(self.hwnd) }.as_bool();
                self.minimized = min;
                maker::follow(self.hwnd);
                self.save = true;
                self.arrange();
            }
            Ev::Moved => {
                maker::follow(self.hwnd);
                for t in &self.tabs {
                    if let Some((c, _)) = t.live() {
                        unsafe {
                            let _ = c.NotifyParentWindowPositionChanged();
                        }
                    }
                }
                self.save = true;
            }
            Ev::Activated(on) => {
                let fg = unsafe { GetForegroundWindow() };
                let early = on && fg != self.hwnd && fg != self.pal.hwnd && !popup::owned(fg, self.hwnd);
                unsafe {
                    if early {
                        SetTimer(Some(self.hwnd), FOCUS_TIMER, 100, None);
                    } else {
                        let _ = KillTimer(Some(self.hwnd), FOCUS_TIMER);
                    }
                }
                if on {
                    self.mark_taskbar();
                }
                if on && !early {
                    if fg == self.hwnd && !self.pal.open {
                        settings::close();
                        news::close();
                        crate::translate::close();
                        shelf::close();
                    }
                    self.check_covered();
                    self.focus_page();
                }
            }
            Ev::Dpi(d) => {
                self.font = Font::new(&self.cfg.theme, d);
                self.bar = Font::new(&self.cfg.theme, d);
                self.pal_font = list_font(&self.cfg.theme, d);
                self.arrange();
            }
            Ev::AltClick(x, y) => match self.tab_at(x, y) {
                Some(id) => {
                    self.press = Hit::None;
                    self.close_tab(id);
                }
                None => self.handle(Ev::Click(x, y)),
            },
            Ev::Click(x, y) => {
                let a = self.areas();
                self.press = self.hit(x, y);
                if let Hit::Tab(id) = self.press {
                    self.show_tab(id);
                } else if self.press == Hit::Address {
                    self.act(Action::Open);
                } else if self.press != Hit::None {
                    if let Hit::Mark(i) = self.press {
                        self.grab = Some(Grab { paths: vec![vec![i]], from: (x, y), moved: false, to: None });
                        self.capture();
                    }
                    return;
                } else if let Some((id, _)) = self.layout.rects(a.panes).into_iter().find(|(_, r)| r.contains(x, y)) {
                    self.focus_pane(id);
                    self.addr_left = true;
                    let r = self.layout.rects(a.panes).into_iter().find(|p| p.0 == id).unwrap().1;
                    if self.no_webview() && (4..5).contains(&((y - r.y).div_euclid(self.font.lh))) {
                        shell_open(web::GET_WEBVIEW);
                    }
                }
                self.focus_page();
                self.redraw();
                if let Hit::Tab(_) = self.press {
                    self.grip = Some((x, y));
                    self.capture();
                }
            }
            Ev::Dragged | Ev::ThemeMade(..) => {}
            Ev::Grip => self.keep_grip(),
            Ev::Release(x, y) => {
                self.grip = None;
                if std::mem::take(&mut self.carried) {
                    self.press = Hit::None;
                    self.focus_page();
                    return self.redraw();
                }
                if self.addr.open && self.press != Hit::Address {
                    post(Ev::AddrClose);
                }
                if let Some(g) = self.grab.take().filter(|g| g.moved) {
                    self.press = Hit::None;
                    if let Some(t) = g.to
                        && books::relocate(&mut self.store.bookmarks, &g.paths, &t.parent, t.at).is_some()
                    {
                        self.books_changed();
                    }
                    self.redraw();
                    return;
                }
                let h = self.hit(x, y);
                if std::mem::replace(&mut self.press, Hit::None) != h {
                    return;
                }
                match h {
                    Hit::None | Hit::Tab(_) | Hit::Address | Hit::MarkBar => return,
                    Hit::Mark(i) => {
                        self.mark_click(i, if web::mods() & crate::keys::CTRL != 0 { How::Tab } else { How::Here });
                        if self.store.bookmarks.get(i).is_some_and(|b| b.children.is_some()) {
                            return;
                        }
                    }
                    Hit::MarkMore => {
                        let n = self.areas().marks.map_or(0, |b| self.mark_rects(b).0.len());
                        return self.open_drawer(vec![], n);
                    }
                    Hit::TabX(id) => self.close_tab(id),
                    Hit::Home => self.act(Action::TabNew),
                    Hit::TabLeft | Hit::TabRight => {
                        let pins = self.listed().filter(|t| t.pinned).count();
                        let n = ((self.tab_rects(self.areas().strip).len() - pins) as i32 - 1).max(1);
                        self.turn_tabs(if h == Hit::TabLeft { -n } else { n });
                    }
                    Hit::TabMore => return self.tab_menu(),
                    Hit::Back => self.act(Action::Back),
                    Hit::Forward => self.act(Action::Forward),
                    Hit::Reload => match self.focused().live().filter(|_| self.focused().loading) {
                        Some((_, w)) => unsafe {
                            let _ = w.Stop();
                        },
                        None => self.act(Action::Reload),
                    },
                    Hit::Group(g) => self.fold(g),
                    Hit::TabR(id) => self.reload_tab(id),
                    Hit::Star => self.act(Action::BookmarkToggle),
                    Hit::Video => self.act(Action::VideoOnly),
                    Hit::Key => self.act(Action::PasswordFill),
                    Hit::Ext => self.act(Action::Extensions),
                    Hit::Pin(i) => {
                        let Some(a) = self.pins.get(i).and_then(|p| self.added.iter().find(|a| a.id == p.0)) else { return };
                        let (popup, options) = ext::pages(&a.dir);
                        match popup.or(options) {
                            Some(page) => self.open(format!("chrome-extension://{}/{page}", a.id), How::Tab),
                            None => self.say(tr!("This extension has no page to open. It works automatically inside web pages", "この拡張機能に開く画面はありません。ページの中で自動的に働きます", "此扩展程序没有可打开的页面，会在网页中自动工作")),
                        }
                    }
                    Hit::Downloads => self.act(Action::Downloads),
                    Hit::Warn(id, go) => return self.answer(id, go),
                    Hit::Site(id, i) => return self.site_click(id, i, if web::mods() & crate::keys::CTRL != 0 { How::Tab } else { How::Here }),
                    Hit::Books => self.act(Action::BookmarkBar),
                    Hit::Profile => self.act(Action::Profiles),
                    Hit::Menu => return self.show_menu(),
                    Hit::Min | Hit::Max | Hit::Close => unsafe {
                        if h == Hit::Close {
                            let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                        } else {
                            let max = IsZoomed(self.hwnd).as_bool();
                            let _ = ShowWindow(self.hwnd, if h == Hit::Min { SW_MINIMIZE } else if max { SW_RESTORE } else { SW_MAXIMIZE });
                        }
                        return;
                    },
                }
                self.focus_page();
                self.redraw();
            }
            Ev::Mouse(x, y, left) => {
                if left && self.pull_tab(x, y) {
                    return self.redraw();
                }
                let h = self.hit(x, y);
                if let (true, Hit::Tab(from), Hit::Tab(to) | Hit::TabX(to) | Hit::TabR(to)) = (left, self.press, h) {
                    self.drag_tab(from, to);
                }
                let h = if left && matches!(self.press, Hit::Tab(_)) { self.press } else { h };
                self.book_drag(x, y, left);
                if self.hot != h {
                    self.hot = h;
                    self.redraw();
                }
            }
            Ev::MouseLeave => {
                let mut p = POINT::default();
                let h = unsafe {
                    let _ = GetCursorPos(&mut p);
                    if float::over(p) {
                        return;
                    }
                    let over = WindowFromPoint(p) == self.hwnd;
                    let _ = ScreenToClient(self.hwnd, &mut p);
                    if over { self.hit(p.x, p.y) } else { Hit::None }
                };
                if self.hot != h {
                    self.hot = h;
                    self.redraw();
                }
            }
            Ev::RightUp(x, y) => {
                if !self.tab_popup(x, y) {
                    self.book_menu(x, y);
                }
            }
            Ev::BookMenu(x, y, path) => self.book_menu_for(x, y, path),
            Ev::BookCmd(c, path) => self.book_cmd(c, path),
            Ev::SearchText(w, q) => {
                if self.tab(w.0).is_some() {
                    self.focus_pane(w.0);
                }
                self.open(search::search_url(&self.cfg.general.search, &q), How::Tab);
            }
            Ev::TranslateText(_, s) => {
                if s.trim().is_empty() {
                    return self.say(tr!("Select text on the page first", "先に、ページの文字を選んでください", "请先选择网页中的文字"));
                }
                let font = list_font(&self.cfg.theme, unsafe { GetDpiForWindow(self.hwnd) }.max(96));
                crate::translate::open(self.hwnd, &s, self.colors, font, WM_TRANSLATE);
            }
            Ev::TranslatePage(w) => self.translate_page(w),
            Ev::TranslateMore => self.translate_more(),
            Ev::DownloadTick => self.follow_downloads(),
            Ev::TranslateFound(w, turn, j) => {
                let hwnd = self.hwnd;
                let Some(t) = self.cur(w) else { return };
                let loading = t.loading;
                let Some(n) = t.translate.as_mut().filter(|n| n.turn == turn) else { return };
                match crate::translate::found(&j).filter(|f| !f.is_empty()) {
                    Some(f) => crate::translate::page(w, turn, f, hwnd, WM_TRANSLATE),
                    None => {
                        n.busy = false;
                        if !n.told && !loading {
                            n.told = true;
                            self.say(tr!("There is no text to translate here", "ここには訳す文字がありません", "此处没有可翻译的文字"));
                        }
                    }
                }
            }
            Ev::TranslateDone(w, turn, a) => {
                let Some(t) = self.cur(w) else { return };
                if t.translate.as_ref().is_none_or(|n| n.turn != turn) {
                    return;
                }
                match a {
                    Ok(js) => {
                        if let Some((_, wv)) = t.live() {
                            web::run_script(wv, &js, |_| {});
                        }
                        let first = t.translate.as_mut().is_some_and(|n| {
                            n.busy = false;
                            !std::mem::replace(&mut n.told, true)
                        });
                        if first {
                            self.say(tr!("Translated by Google. Do the same again to show the original", "Google 翻訳で訳しました。同じ操作で元に戻ります", "已由 Google 翻译。再次操作可显示原文"));
                        }
                        self.translate_more();
                    }
                    Err(e) => {
                        if let Some((_, wv)) = t.live() {
                            web::run_script(wv, crate::translate::BACK_SCRIPT, |_| {});
                        }
                        t.translate = None;
                        crate::translate::set_on(w.0, false);
                        self.say(e);
                    }
                }
            }
            Ev::OpenMark(u, how) => {
                self.open(u, how);
                self.focus_page();
            }
            Ev::MiddleUp(x, y) => {
                if let Hit::Site(id, i) = self.hit(x, y) {
                    return self.site_click(id, i, How::Tab);
                }
                if let Hit::Mark(i) = self.hit(x, y) {
                    if self.store.bookmarks[i].children.is_none() {
                        self.mark_click(i, How::Tab);
                    }
                    return;
                }
                if let Some(id) = self.tab_at(x, y) {
                    self.close_tab(id);
                }
            }
            Ev::Wheel(d) if self.cfg.general.tabs() == 1 && matches!(self.hot, Hit::Tab(_) | Hit::TabX(_) | Hit::TabR(_) | Hit::TabLeft | Hit::TabRight) => {
                self.turn_tabs(if d > 0 { -1 } else { 1 });
            }
            Ev::Wheel(_) => {}
            Ev::FloatClick(id, shut) => {
                self.hot = Hit::None;
                if shut {
                    self.close_tab(id);
                } else {
                    self.show_tab(id);
                }
                self.focus_page();
                self.redraw();
            }
            Ev::Tick => {
                crate::hyper::finish();
                if self.downloads.busy() {
                    self.follow_downloads();
                }
                self.check_covered();
                self.measure_ram();
                self.manage_memory();
                self.give_back();
                if self.notice.as_ref().is_some_and(|n| n.1.elapsed() > Duration::from_secs(4)) {
                    self.notice = None;
                }
                update::tick(self.cfg.general.auto_update, self.hwnd, WM_UPDATE);
                if let Some(v) = update::news() {
                    let (title, text) = (trf!("Kanso {v} is available", "Kanso {v} が出ました", "Kanso {v} 已发布"), tr!("It is already installed. Close all Kanso windows and reopen to use it.", "もう入れてあります。Kanso をすべて閉じて開き直すと使えます。", "已安装完成。关闭所有 Kanso 窗口后重新打开即可使用。"));
                    crate::notify::show(self.hwnd, &title, text, WM_NOTIFY_CLICK);
                    self.say(&trf!("Kanso {v} is installed. It starts the next time you open Kanso", "Kanso {v} を入れました。次に開いたときに変わります", "已安装 Kanso {v}，下次打开时生效"));
                }
                if !self.minimized && !self.covered {
                    self.redraw();
                }
                if std::mem::take(&mut self.save) {
                    self.save_session();
                }
            }
            Ev::Cover => self.check_covered(),
            Ev::LoadTick => self.give_back_loading(),
            Ev::Say(s) => self.say(s),
            Ev::Menu(p) => {
                use menu::Pick;
                match p {
                    Pick::Act(a) => return self.act(a),
                    Pick::Tab(id) => {
                        self.show_tab(id);
                        self.focus_page();
                        self.redraw();
                    }
                    Pick::Quit => unsafe {
                        let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    },
                    Pick::Print => {
                        if let Some((_, wv)) = self.focused().live() {
                            web::run_script(wv, "window.print()", |_| {});
                        }
                        self.focus_page();
                    }
                    Pick::Zoom(d) => {
                        const STEPS: [f64; 16] = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0];
                        let now = self.focused().zoom;
                        let next = if d < 0 { STEPS.iter().rev().find(|s| **s < now - 0.005) } else { STEPS.iter().find(|s| **s > now + 0.005) };
                        if let (Some(z), Some((ctl, _))) = (next.copied(), self.focused().live()) {
                            let ok = unsafe { ctl.SetZoomFactor(z) }.is_ok();
                            let id = self.focus;
                            if let Some(t) = self.tab_mut(id).filter(|_| ok) {
                                t.zoom = z;
                            }
                            self.redraw();
                        }
                        menu::set_zoom(self.zoom_text());
                    }
                    p => self.tab_pick(p),
                }
            }
            Ev::Setting(id, c) => self.change_setting(id, c),
            Ev::News(seen) => {
                self.store.set_seen_version(update::VERSION);
                self.show_news(news::since(seen.as_deref()));
            }
            Ev::SettingsClose => self.close_settings(),
            Ev::Taskbar => {
                self.marked = false;
                self.mark_taskbar();
            }
            Ev::ExtFolder(p) => self.add_ext(&p, &format!("f{}", now())),
            Ev::ExtAdded(dir, name, r) => {
                self.job_busy = false;
                match r {
                    Ok(id) => {
                        let had = self.added.iter().any(|a| a.id == id);
                        if id != webstore::AD_BLOCK {
                            self.say(&trf!("Added “{name}”. Reload open pages to use it", "「{name}」を追加しました。開いているページは再読み込みすると反映されます", "已添加“{name}”。重新加载已打开的页面后生效"));
                        } else {
                            self.store.set_ad_block(Some(now()));
                            if !had {
                                self.say(tr!("Ad blocker added. Reload open pages to use it", "広告ブロックを入れました。開いているページは再読み込みすると反映されます", "已启用广告拦截。重新加载已打开的页面后生效"));
                            }
                        }
                        if webstore::is_ad_block(&id) && !had {
                            let twins = self.added.iter().filter(|a| a.id != id && webstore::is_ad_block(&a.id));
                            self.jobs.extend(twins.map(|a| Job::Remove(a.id.clone())));
                        }
                        let at = self.added.iter().position(|a| a.id == id).unwrap_or(self.added.len());
                        let old: Vec<Added> = self.added.extract_if(.., |a| a.id == id).collect();
                        for o in old.iter().filter(|o| o.dir != dir) {
                            ext::delete_copy(&o.dir, &self.ext_root());
                        }
                        let pin = old.iter().any(|o| o.pin);
                        self.added.insert(at.min(self.added.len()), Added { id, name, dir, pin });
                        self.save_exts();
                    }
                    Err(e) => {
                        if !self.added.iter().any(|a| a.dir == dir) {
                            ext::delete_copy(&dir, &self.ext_root());
                        }
                        self.say(&trf!("Could not add “{name}”: {}", "「{name}」は追加できません: {}", "无法添加“{name}”：{}", e.trim()));
                    }
                }
                self.run_jobs();
            }
            Ev::AdBlockReady(r) => {
                self.fetching = false;
                match r {
                    Ok(f) => {
                        self.jobs.push_back(Job::Add(f.dir, f.name));
                        self.run_jobs();
                    }
                    Err(_) if self.added.iter().any(|a| a.id == webstore::AD_BLOCK) => {}
                    Err(_) => self.say(tr!("Could not download the ad blocker. Kanso will try again at the next start", "広告ブロックをダウンロードできませんでした。次に起動したときに、もう一度試します", "无法获取广告拦截程序。下次启动时会再试")),
                }
            }
            Ev::ExtRemoved(id, ok) => {
                self.job_busy = false;
                if ok {
                    if webstore::is_ad_block(&id) && !self.added.iter().any(|a| a.id != id && webstore::is_ad_block(&a.id)) {
                        self.store.set_ad_block(None);
                        self.say(tr!("Ad blocker removed. Reload open pages to update them", "広告ブロックを外しました。開いているページは再読み込みすると反映されます", "已停用广告拦截。重新加载已打开的页面后生效"));
                    }
                    let root = self.ext_root();
                    self.added.retain(|a| {
                        if a.id == id {
                            ext::delete_copy(&a.dir, &root);
                        }
                        a.id != id
                    });
                    self.save_exts();
                } else {
                    self.say(tr!("Could not remove the extension", "拡張機能を削除できませんでした", "无法删除扩展程序"));
                }
                self.run_jobs();
            }
            Ev::DrawerSave(list) => {
                self.store.bookmarks = list;
                self.books_changed();
            }
            Ev::MarkOver(at) => {
                self.grab = at.map(|(path, x, y)| Grab { to: self.mark_drop(x, y).filter(|t| !t.parent.starts_with(&path)), paths: vec![path], from: (x, y), moved: true });
                self.redraw();
            }
            Ev::MarkDrop(path, x, y) => {
                self.grab = None;
                if let Some(t) = self.mark_drop(x, y)
                    && books::relocate(&mut self.store.bookmarks, &[path], &t.parent, t.at).is_some()
                {
                    drawer::close();
                    self.books_changed();
                }
                self.redraw();
            }
            Ev::BookPick => self.act(Action::BookmarkImport),
            Ev::ShelfClose => self.close_shelf(),
            Ev::ShelfOpen(u) => {
                self.close_shelf();
                self.open(u, How::Tab);
                self.focus_page();
            }
            Ev::ShelfSave(list) => {
                self.renaming.clear();
                self.grab = None;
                self.store.bookmarks = list;
                self.books_changed();
                shelf::saved(self.store.rev.get());
                self.refresh_shelf(true);
            }
            Ev::Import(p) => {
                REPORT.set(Some(self.import(&p)));
                self.redraw();
                unsafe {
                    let _ = PostMessageW(Some(self.hwnd), WM_REPORT, WPARAM(0), LPARAM(0));
                }
            }
            Ev::OpenExternal(u) => {
                unsafe {
                    if IsIconic(self.hwnd).as_bool() {
                        let _ = ShowWindow(self.hwnd, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(self.hwnd);
                }
                if !u.is_empty() {
                    self.hide_palette();
                    self.open(u, How::Tab);
                }
            }
            Ev::Shut(ids) => {
                let [open, secret] = self.last_live(&ids);
                self.stop_all(open, secret);
                self.end_tabs(ids);
                self.redraw();
                if self.pal.open {
                    self.refresh_palette();
                }
            }
            Ev::Quit => {
                let ids: Vec<TabId> = self.tabs.iter().map(|t| t.id).collect();
                let [open, secret] = self.last_live(&ids);
                self.stop_all(open || self.alone, secret || self.alone);
                if self.alone {
                    self.save_session();
                    if let Page::Live { ctl, .. } = std::mem::take(&mut self.helper) {
                        unsafe {
                            let _ = ctl.Close();
                        }
                    }
                } else if !self.secret {
                    if self.last {
                        self.save_session();
                    }
                    self.closed.extend(self.tabs.iter().filter(|t| !t.url.is_empty()).map(|t| (t.url.clone(), t.title.clone())));
                    let n = self.closed.len().saturating_sub(50);
                    self.closed.drain(..n);
                }
                for t in &mut self.tabs {
                    if let Some(p) = t.pending.take() {
                        p.finish(None);
                    }
                    if let Page::Live { ctl, .. } = std::mem::take(&mut t.page) {
                        let_go(t.wid(), self.secret, t.downloads, ctl);
                    }
                }
                self.gone = true;
            }
        }
    }

    fn session(&self) -> Session {
        let mut wp = self.fullscreen.unwrap_or_default();
        if self.fullscreen.is_none() {
            wp.length = size_of::<WINDOWPLACEMENT>() as u32;
            unsafe {
                let _ = GetWindowPlacement(self.hwnd, &mut wp);
            }
        }
        let r = wp.rcNormalPosition;
        let mut layout = Some(self.layout.clone());
        for t in self.tabs.iter().filter(|t| t.url.is_empty()) {
            layout = layout.and_then(|l| l.without(t.id));
        }
        Session {
            tabs: self
                .tabs
                .iter()
                .filter(|t| !t.url.is_empty())
                .map(|t| SavedTab { id: t.id, url: t.url.clone(), title: t.title.clone(), at: if t.at.0 == t.url { t.at.1 } else { 0 }, pinned: t.pinned, stay: t.stay, group: t.group })
                .collect(),
            layout,
            focus: self.focus,
            marks: self.marks,
            window: Some([r.left, r.top, r.right - r.left, r.bottom - r.top]),
            maximized: wp.showCmd == SW_SHOWMAXIMIZED.0 as u32 || wp.flags.contains(WPF_RESTORETOMAXIMIZED),
            keep: self.keep.clone(),
            groups: self.groups.clone(),
            more: vec![],
        }
    }

    fn save_session(&mut self) {
        if self.secret {
            return;
        }
        let (me, s) = (self.hwnd.0 as isize, self.session());
        match self.saved.iter_mut().find(|o| o.0 == me) {
            Some(o) => o.1 = s,
            None => self.saved.push((me, s)),
        }
        let mut list = self.saved.iter().map(|o| &o.1).filter(|s| !s.tabs.is_empty());
        let mut all = list.next().unwrap_or(&self.saved[0].1).clone();
        all.more = list.cloned().collect();
        self.store.save_session(&all);
    }
}

unsafe fn create_page(
    env: &ICoreWebView2Environment, hwnd: HWND, profile: &str, secret: bool, done: &ICoreWebView2CreateCoreWebView2ControllerCompletedHandler,
) -> windows::core::Result<()> {
    unsafe {
        if profile.is_empty() && !secret {
            return env.CreateCoreWebView2Controller(hwnd, done);
        }
        let env: ICoreWebView2Environment10 = env.cast()?;
        let o = env.CreateCoreWebView2ControllerOptions()?;
        if !profile.is_empty() {
            o.SetProfileName(&HSTRING::from(profile))?;
        }
        if secret {
            o.SetIsInPrivateModeEnabled(true)?;
        }
        env.CreateCoreWebView2ControllerWithOptions(hwnd, &o, done)
    }
}

pub fn profile_color(p: &Profile) -> [u8; 3] {
    const C: [[u8; 3]; 5] = [[0x4F, 0x7F, 0xA8], [0xB0, 0x5C, 0x7E], [0x5B, 0x8C, 0x5A], [0x8A, 0x68, 0xB0], [0xB0, 0x7A, 0x3A]];
    match p.id.strip_prefix('p').and_then(|n| n.parse::<usize>().ok()) {
        Some(n) => C[1 + (n + 3) % 4],
        None => C[0],
    }
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: i32, buf: *mut core::ffi::c_void, len: u32, need: *mut u32) -> i32;
}

fn private_from_list(pid: u32) -> Option<u64> {
    const PROCESSES: i32 = 5;
    const PRIVATE: usize = 8;
    const PID: usize = 80;
    let mut buf: Vec<u64> = vec![0; 1 << 17];
    let ok = (0..4).any(|_| {
        let mut need = 0;
        let r = unsafe { NtQuerySystemInformation(PROCESSES, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut need) };
        if r < 0 {
            buf.resize((need as usize / 8 + (1 << 14)).max(buf.len()), 0);
        }
        r >= 0
    });
    let mut at = 0;
    while ok && at + PID + 8 <= buf.len() * 8 {
        let get = |o: usize| buf[(at + o) / 8];
        if get(PID) == pid as u64 {
            return Some(get(PRIVATE)).filter(|n| *n > 0);
        }
        match get(0) as u32 {
            0 => break,
            next => at += next as usize,
        }
    }
    None
}

fn release_unused(pid: u32) -> bool {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, false, pid) else { return false };
        let ok = K32EmptyWorkingSet(h).as_bool();
        let _ = CloseHandle(h);
        ok
    }
}

fn place_ime(hwnd: HWND) {
    use windows::Win32::UI::Input::Ime::*;
    let at = with(hwnd, |a| {
        let (r, f) = a.address();
        POINT { x: r.x, y: r.y + (r.h - f.th) / 2 }
    });
    let Some(p) = at else { return };
    unsafe {
        let c = ImmGetContext(hwnd);
        let f = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: p, rcArea: RECT::default() };
        let _ = ImmSetCompositionWindow(c, &f);
        let _ = ImmReleaseContext(hwnd, c);
    }
}

fn in_use() -> bool {
    let mut b = [0u16; 32];
    let n = unsafe { GetClassNameW(GetForegroundWindow(), &mut b) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n]).starts_with("KansoMain") && idle_ms() < GIVE_IDLE
}

fn idle_ms() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if GetLastInputInfo(&mut i).as_bool() { windows::Win32::System::SystemInformation::GetTickCount().wrapping_sub(i.dwTime) } else { 0 }
    }
}

fn private_bytes(pid: u32) -> Option<u64> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
        let r = if K32GetProcessMemoryInfo(h, &mut m as *mut _ as *mut _, m.cb).as_bool() && m.PrivateWorkingSetSize > 0 {
            Some(m.PrivateWorkingSetSize as u64)
        } else if let Some(n) = private_from_list(pid) {
            Some(n)
        } else {
            let mut m = PROCESS_MEMORY_COUNTERS::default();
            K32GetProcessMemoryInfo(h, &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32)
                .as_bool()
                .then_some(m.WorkingSetSize as u64)
        };
        let _ = CloseHandle(h);
        r
    }
}

pub fn copy(hwnd: HWND, s: &str) -> bool {
    let w = wide(s);
    unsafe {
        if OpenClipboard(Some(hwnd)).is_err() {
            return false;
        }
        let ok = (|| {
            EmptyClipboard().ok()?;
            let h = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2).ok()?;
            let p = GlobalLock(h) as *mut u16;
            if p.is_null() {
                return None;
            }
            std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
            let _ = GlobalUnlock(h);
            SetClipboardData(13 , Some(HANDLE(h.0))).ok()
        })()
        .is_some();
        let _ = CloseClipboard();
        ok
    }
}

fn side(end: i32, w: i32) -> (i32, i32) {
    (end - w.max(0), w.max(0))
}

fn middle(x: i32, w: i32, from: i32, to: i32, least: i32) -> (i32, i32) {
    let n = (w / 3).max(least).min(to - from).max(0);
    ((x + (w - n) / 2).min(to - n).max(from), n)
}

fn list_font(t: &crate::store::Theme, dpi: u32) -> Font {
    let base = Font::new(t, dpi);
    let mut t = t.clone();
    t.font_size *= 1.3;
    let mut f = Font::new(&t, dpi);
    (f.cw, f.lh) = (base.cw, base.lh.max(f.th + 2));
    f
}

fn show_in_folder(path: &str) {
    let w = wide(&format!("/select,\"{path}\""));
    unsafe {
        ShellExecuteW(None, w!("open"), w!("explorer.exe"), PCWSTR(w.as_ptr()), None, SW_SHOWNORMAL);
    }
}

fn shell_open(s: &str) {
    let w = wide(s);
    unsafe {
        ShellExecuteW(None, w!("open"), PCWSTR(w.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

pub fn paint_palette(hwnd: HWND) {
    let done = with(owner(hwnd), |a| a.pal.draw(&a.pal_font, a.colors)).is_some();
    if !done {
        repaint_later(hwnd);
    }
}

fn repaint_later(hwnd: HWND) {
    unsafe {
        let _ = ValidateRect(Some(hwnd), None);
        let _ = PostMessageW(Some(hwnd), WM_APP + 2, WPARAM(0), LPARAM(0));
    }
}

fn how(mods: u8) -> How {
    if mods & crate::keys::ALT != 0 {
        How::Split
    } else if mods & crate::keys::CTRL != 0 {
        How::Tab
    } else {
        How::Here
    }
}

pub fn edit_key(mods: u8, vk: u16) -> Option<Action> {
    let edit = mods == crate::keys::CTRL && matches!(vk as u8, b'A' | b'C' | b'V' | b'X' | b'Z');
    let arrow = (0x21..=0x2E).contains(&vk);
    if edit || arrow {
        return None;
    }
    KEYS.with_borrow(|k| k.get((mods, vk)))
}

pub fn palette_key(hwnd: HWND, mods: u8, vk: u16) -> bool {
    let post = |e| post_from(hwnd, e);
    match edit_key(mods, vk) {
        Some(Action::Palette) => post(Ev::PaletteClose),
        Some(a) => post(Ev::Act(a)),
        None => return false,
    }
    true
}

fn hidden_taskbar(r: &RECT) -> [bool; 4] {
    use windows::Win32::UI::Shell::*;
    let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        if SHAppBarMessage(ABM_GETSTATE, &mut d) as u32 & ABS_AUTOHIDE == 0 {
            return [false; 4];
        }
        let _ = GetMonitorInfoW(MonitorFromRect(r, MONITOR_DEFAULTTONEAREST), &mut mi);
        let mut on: [bool; 4] = std::array::from_fn(|edge| {
            d.uEdge = edge as u32;
            d.rc = mi.rcMonitor;
            SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut d) != 0
        });
        if on == [false; 4] {
            on[3] = true;
        }
        on
    }
}

fn paint_edges(hwnd: HWND) {
    unsafe {
        let (mut w, mut c, mut at) = (RECT::default(), RECT::default(), POINT::default());
        let _ = GetWindowRect(hwnd, &mut w);
        let _ = GetClientRect(hwnd, &mut c);
        let _ = ClientToScreen(hwnd, &mut at);
        let (x, y) = (at.x - w.left, at.y - w.top);
        let dc = GetWindowDC(Some(hwnd));
        let brush = CreateSolidBrush(BG.get());
        ExcludeClipRect(dc, x, y, x + c.right, y + c.bottom);
        FillRect(dc, &RECT { left: 0, top: 0, right: w.right - w.left, bottom: w.bottom - w.top }, brush);
        let _ = DeleteObject(brush.into());
        ReleaseDC(Some(hwnd), dc);
    }
}

fn alt_down() -> bool {
    unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x12) < 0 }
}

fn title_hit(hwnd: HWND, lp: LPARAM) -> Option<u32> {
    let mut p = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
    unsafe {
        let _ = ScreenToClient(hwnd, &mut p);
        let framed = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
        if framed && !IsZoomed(hwnd).as_bool() && p.y < GetDpiForWindow(hwnd) as i32 / 19 {
            return Some(HTTOP);
        }
    }
    with(hwnd, |a| match a.hit(p.x, p.y) {
        Hit::Min => Some(HTMINBUTTON),
        Hit::Max => Some(HTMAXBUTTON),
        Hit::Close => Some(HTCLOSE),
        Hit::None if a.areas().strip.contains(p.x, p.y) => Some(HTCAPTION),
        _ => None,
    })?
}

unsafe fn is_covered(hwnd: HWND) -> bool {
    unsafe {
        let frame = |h: HWND| {
            let mut r = RECT::default();
            let p = &mut r as *mut RECT as *mut _;
            DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, p, size_of::<RECT>() as u32).ok().map(|_| r)
        };
        let Some(me) = frame(hwnd) else { return false };
        let mut h = hwnd;
        while let Ok(up) = GetWindow(h, GW_HWNDPREV) {
            h = up;
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            let glass = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOREDIRECTIONBITMAP.0;
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || ex & glass != 0 {
                continue;
            }
            let mut cloaked = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4);
            if cloaked == 0
                && let Some(r) = frame(h)
                && r.left <= me.left
                && r.top <= me.top
                && r.right >= me.right
                && r.bottom >= me.bottom
            {
                return true;
            }
        }
        false
    }
}

fn ask(hwnd: HWND, text: &str, yes: Option<&'static str>) -> bool {
    ask_or(hwnd, text, yes, popup::no_label(yes.is_some()))
}

fn ask_or(hwnd: HWND, text: &str, yes: Option<&'static str>, no: &'static str) -> bool {
    let look = with(hwnd, |a| (a.colors, list_font(&a.cfg.theme, unsafe { GetDpiForWindow(hwnd) }.max(96))));
    look.is_some_and(|(c, f)| popup::ask(shelf::window(hwnd).unwrap_or(hwnd), text, yes, no, c, f))
}

fn cut_by_closing(hwnd: HWND) -> Vec<String> {
    APPS.with(|a| {
        let Ok(mut apps) = a.try_borrow_mut() else { return vec![] };
        let Some(i) = apps.iter().position(|a| a.hwnd == hwnd) else { return vec![] };
        enter(&mut apps, i);
        apps[i].others = others(&apps, i);
        let a = &mut apps[i];
        let ids: Vec<TabId> = a.tabs.iter().map(|t| t.id).collect();
        a.cut_by_closing(&ids)
    })
}

fn may_close(hwnd: HWND) -> bool {
    stop_downloads(hwnd, cut_by_closing(hwnd), tr!("Closing the window now stops the download.", "今ウィンドウを閉じると、ダウンロードは途中で止まります。", "现在关闭窗口，下载将会中断。"))
}

fn stop_downloads(hwnd: HWND, files: Vec<String>, why: &str) -> bool {
    if files.is_empty() {
        return true;
    }
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
    let mut names = files.iter().take(3).map(|f| trf!("- {}", "・{}", "・{}", f)).collect::<Vec<_>>().join("\n");
    if files.len() > 3 {
        names += &trf!("\n- and {} more", "\n・ほか {} 個", "\n・另有 {} 个", files.len() - 3);
    }
    let s = trf!("Still downloading:\n{names}\n\n{why}", "ダウンロード中のファイルがあります。\n{names}\n\n{why}", "以下文件正在下载：\n{names}\n\n{why}");
    ask_or(hwnd, &s, Some(tr!("Close anyway", "閉じる", "仍要关闭")), tr!("Keep downloading (Esc)", "ダウンロードを続ける（Esc）", "继续下载（Esc）"))
}

fn confirm_store(hwnd: HWND, r: Result<webstore::Fetched, String>) {
    let post = |e| post_to(hwnd, e);
    let f = match r {
        Ok(f) => f,
        Err(e) => return post(Ev::StoreDone(None, trf!("Could not add: {e}", "追加できません: {e}", "无法添加：{e}"))),
    };
    let can = if f.can.is_empty() { tr!("- Uses no special permissions", "・特別な許可は使いません", "・不使用特殊权限").into() } else { trf!("- {}", "・{}", "・{}", f.can.join(tr!("\n- ", "\n・", "\n・"))) };
    let s = trf!("Add “{}”?\n\nThis extension can:\n{can}", "「{}」を追加しますか？\n\nこの拡張機能ができること:\n{can}", "要添加“{}”吗？\n\n此扩展程序可以：\n{can}", f.name);
    if ask(hwnd, &s, Some(tr!("Add", "追加する", "添加"))) {
        post(Ev::StoreDone(Some((f.dir, f.name.clone())), trf!("Adding “{}”", "「{}」を追加しています", "正在添加“{}”", f.name)));
    } else {
        if let Some(root) = f.dir.parent() {
            ext::delete_copy(&f.dir, root);
        }
        post(Ev::StoreDone(None, tr!("Not added", "追加をやめました", "已取消添加").into()));
    }
}

fn show_menu(hwnd: HWND, m: Menu) {
    let post = |e| post_to(hwnd, e);
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        for (id, name) in &m.items {
            let w = wide(name);
            let _ = AppendMenuW(menu, if *id == 0 { MF_SEPARATOR } else { MF_STRING }, *id as usize, PCWSTR(w.as_ptr()));
        }
        let mut p = m.at;
        let _ = ClientToScreen(hwnd, &mut p);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None).0 as u32;
        let _ = DestroyMenu(menu);
        if cmd == MENU_DELETE
            && let Some(s) = &m.confirm
            && !ask(hwnd, s, Some(tr!("Delete", "削除する", "删除")))
        {
            return;
        }
        if cmd != 0 {
            post(Ev::BookCmd(cmd, m.path));
        }
    }
}

fn pick_folder(hwnd: HWND) -> Option<PathBuf> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        let _ = d.SetTitle(&HSTRING::from(tr!("Choose the extension folder (the one that contains manifest.json)", "拡張機能のフォルダーを選ぶ（manifest.json が入っているフォルダー）", "选择扩展程序文件夹（包含 manifest.json 的文件夹）")));
        d.Show(Some(hwnd)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

fn pick_file(hwnd: HWND, books: bool) -> Option<PathBuf> {
    let mut buf = [0u16; 1024];
    let filter = wide(if books { tr!("Exported bookmarks (*.html)\0*.html;*.htm\0", "書き出したブックマーク (*.html)\0*.html;*.htm\0", "导出的书签 (*.html)\0*.html;*.htm\0") } else { tr!("Exported files (*.csv, *.html)\0*.csv;*.html;*.htm\0All files\0*.*\0", "書き出したファイル (*.csv, *.html)\0*.csv;*.html;*.htm\0すべてのファイル\0*.*\0", "导出的文件 (*.csv, *.html)\0*.csv;*.html;*.htm\0所有文件\0*.*\0") });
    let title = wide(if books { tr!("Choose the bookmarks file exported from another browser", "ほかのブラウザから書き出したブックマークのファイルを選ぶ", "选择从其他浏览器导出的书签文件") } else { tr!("Choose the file to import (CSV for passwords, HTML for bookmarks)", "インポートするファイルを選ぶ（パスワードは CSV、ブックマークは HTML）", "选择要导入的文件（密码为 CSV，书签为 HTML）") });
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: windows::core::PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY | OFN_DONTADDTORECENT | OFN_EXPLORER,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut o) }.as_bool() {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

unsafe fn track_leave(hwnd: HWND, nc: bool) {
    let mut t = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: if nc { TME_LEAVE | TME_NONCLIENT } else { TME_LEAVE },
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut t);
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    let post = |e| post_to(hwnd, e);
    unsafe {
        match msg {
            _ if msg == BUTTON_READY.get() => {
                post(Ev::Taskbar);
                return LRESULT(0);
            }
            WM_QUEUE => {
                drain();
                return LRESULT(0);
            }
            m if m == WM_APP + 2 => {
                let _ = InvalidateRect(Some(hwnd), None, false);
                return LRESULT(0);
            }
            WM_PICK if wp.0 == 1 => {
                if let Some(p) = pick_folder(hwnd) {
                    post(Ev::ExtFolder(p));
                }
                return LRESULT(0);
            }
            WM_PICK => {
                if let Some(p) = pick_file(shelf::window(hwnd).unwrap_or(hwnd), wp.0 == 2) {
                    post(Ev::Import(p));
                }
                return LRESULT(0);
            }
            WM_MENU => {
                if let Some(m) = MENU.take() {
                    show_menu(hwnd, m);
                }
                return LRESULT(0);
            }
            WM_PROBE => {
                for (w, u, r) in secure::DONE.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default() {
                    post(Ev::Probed(w, u, r));
                }
                return LRESULT(0);
            }
            WM_NOTIFY_CLICK => {
                if crate::notify::clicked(lp) {
                    crate::notify::hide(hwnd);
                    if IsIconic(hwnd).as_bool() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(hwnd);
                }
                return LRESULT(0);
            }
            WM_TRANSLATE => {
                for (w, turn, a) in crate::translate::finish() {
                    post_tab(w.0, Ev::TranslateDone(w, turn, a));
                }
                return LRESULT(0);
            }
            WM_HYPER => {
                crate::hyper::finish();
                return LRESULT(0);
            }
            WM_SHUT => {
                let asked = with(hwnd, |a| {
                    let ids = std::mem::take(&mut a.shut);
                    (a.cut_by_closing(&ids), ids)
                });
                if let Some((files, ids)) = asked
                    && !ids.is_empty()
                    && stop_downloads(hwnd, files, tr!("Closing the tab now stops the download.", "今タブを閉じると、ダウンロードは途中で止まります。", "现在关闭标签页，下载将会中断。"))
                {
                    post(Ev::Shut(ids));
                }
                return LRESULT(0);
            }
            WM_UPDATE => {
                post_to(hwnd, Ev::Tick);
                return LRESULT(0);
            }
            WM_ICON => {
                post(Ev::IconsReady);
                return LRESULT(0);
            }
            WM_STORE => {
                if let Some(r) = webstore::DONE.lock().ok().and_then(|mut d| d.take()) {
                    confirm_store(hwnd, r);
                }
                return LRESULT(0);
            }
            WM_AD_BLOCK => {
                if let Some(r) = webstore::DONE.lock().ok().and_then(|mut d| d.take()) {
                    post(Ev::AdBlockReady(r));
                }
                return LRESULT(0);
            }
            WM_REPORT => {
                if let Some(s) = REPORT.take() {
                    ask(hwnd, &s, None);
                }
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let done = with(hwnd, |a| a.draw()).is_some();
                if !done {
                    repaint_later(hwnd);
                }
                return LRESULT(0);
            }
            WM_SIZE => post(Ev::Resized),
            WM_MOVE | WM_MOVING => {
                post(Ev::Moved);
                if msg == WM_MOVING && DRAG.get() == hwnd {
                    post(Ev::Dragged);
                }
            }
            WM_DRAG => {
                if button() {
                    let p = cursor();
                    let began = Instant::now();
                    DRAG.set(hwnd);
                    DefWindowProcW(hwnd, WM_SYSCOMMAND, WPARAM((SC_MOVE | HTCAPTION) as usize), LPARAM(((p.y as isize) << 16) | (p.x as u16 as isize)));
                    if began.elapsed() < Duration::from_millis(100) && button() && IsWindowVisible(hwnd).as_bool() {
                        follow(hwnd);
                    }
                    DRAG.set(NO_WINDOW);
                }
                if with(hwnd, |a| a.save = true).is_none() {
                    let _ = DestroyWindow(hwnd);
                    post_to(DOCKED.replace(NO_WINDOW), Ev::Grip);
                } else {
                    post(Ev::Activated(true));
                }
                return LRESULT(0);
            }
            WM_ACTIVATE => {
                post(Ev::Activated((wp.0 & 0xFFFF) as u32 != WA_INACTIVE));
                return LRESULT(0);
            }
            WM_CTLCOLOREDIT => return crate::address::paint_edit(HDC(wp.0 as *mut _)),
            WM_SETFOCUS => post(Ev::Activated(true)),
            WM_TIMER if wp.0 == FOCUS_TIMER => post(Ev::Activated(true)),
            WM_TIMER if wp.0 == COVER_TIMER => post(Ev::Cover),
            WM_TIMER if wp.0 == TRANSLATE_TIMER => post(Ev::TranslateMore),
            WM_TIMER if wp.0 == DOWNLOAD_TIMER => post(Ev::DownloadTick),
            WM_TIMER if wp.0 == LOAD_TIMER => post(Ev::LoadTick),
            WM_TIMER => post(Ev::Tick),
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                post(Ev::Dpi((wp.0 & 0xFFFF) as u32));
                return LRESULT(0);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                if let Some(a) = KEYS.with_borrow(|k| k.get((web::mods(), wp.0 as u16))) {
                    post(Ev::Act(a));
                    return LRESULT(0);
                }
                if wp.0 == 0x0D && web::mods() == crate::keys::CTRL {
                    post(Ev::CtrlEnter);
                    return LRESULT(0);
                }
                if wp.0 == 0x0D && web::mods() == 0 {
                    post(Ev::Enter);
                    return LRESULT(0);
                }
            }
            WM_IME_STARTCOMPOSITION => place_ime(hwnd),
            WM_CHAR if wp.0 >= 0x20 && wp.0 != 0x7F => {
                post(Ev::Typed(wp.0 as u16));
                return LRESULT(0);
            }
            WM_SYSCHAR if wp.0 != 0x20 => return LRESULT(0),
            WM_SYSCOMMAND if (wp.0 & 0xFFF0) as u32 == SC_KEYMENU && lp.0 != 0x20 => return LRESULT(0),
            WM_NCPAINT | WM_NCACTIVATE if IsZoomed(hwnd).as_bool() => {
                let r = DefWindowProcW(hwnd, msg, wp, lp);
                paint_edges(hwnd);
                return r;
            }
            WM_NCCALCSIZE if wp.0 != 0 => {
                let r = &raw mut (*(lp.0 as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let top = (*r).top;
                DefWindowProcW(hwnd, msg, wp, lp);
                (*r).top = top;
                if IsZoomed(hwnd).as_bool() {
                    let d = GetDpiForWindow(hwnd);
                    (*r).top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d);
                    let [left, top, right, bottom] = hidden_taskbar(&*r).map(|on| if on { 2 } else { 0 });
                    (*r).left += left;
                    (*r).top += top;
                    (*r).right -= right;
                    (*r).bottom -= bottom;
                }
                return LRESULT(0);
            }
            WM_SETTINGCHANGE if wp.0 as u32 == SPI_SETWORKAREA.0 && IsZoomed(hwnd).as_bool() => {
                let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            }
            WM_NCHITTEST => {
                let r = DefWindowProcW(hwnd, msg, wp, lp);
                if r.0 == HTCLIENT as isize
                    && let Some(h) = title_hit(hwnd, lp)
                {
                    return LRESULT(h as isize);
                }
                return r;
            }
            WM_NCMOUSEMOVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK | WM_NCLBUTTONUP => {
                let mut p = POINT { x, y };
                let _ = ScreenToClient(hwnd, &mut p);
                let button = matches!(wp.0 as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE);
                match msg {
                    WM_NCMOUSEMOVE => {
                        track_leave(hwnd, true);
                        post(Ev::Mouse(p.x, p.y, false));
                    }
                    WM_NCLBUTTONUP if button => {
                        post(Ev::Release(p.x, p.y));
                        return LRESULT(0);
                    }
                    _ if button => {
                        post(Ev::Click(p.x, p.y));
                        return LRESULT(0);
                    }
                    _ => {}
                }
            }
            WM_MOUSEMOVE => {
                track_leave(hwnd, false);
                post(Ev::Mouse(x, y, wp.0 & 1 != 0));
            }
            WM_MOUSELEAVE | WM_NCMOUSELEAVE => post(Ev::MouseLeave),
            WM_LBUTTONDOWN => post(if alt_down() { Ev::AltClick(x, y) } else { Ev::Click(x, y) }),
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                post(Ev::Release(x, y));
            }
            WM_MBUTTONUP => post(Ev::MiddleUp(x, y)),
            WM_RBUTTONUP => post(Ev::RightUp(x, y)),
            WM_MOUSEWHEEL => post(Ev::Wheel((wp.0 >> 16) as i16 as i32)),
            WM_COPYDATA => {
                let cd = &*(lp.0 as *const COPYDATASTRUCT);
                if cd.dwData == 0x4B41 && cd.cbData < 65536 {
                    let mut s = String::new();
                    if cd.cbData >= 2 && !cd.lpData.is_null() {
                        let b = std::slice::from_raw_parts(cd.lpData as *const u8, cd.cbData as usize);
                        let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                        s = search::as_url(&String::from_utf16_lossy(&u)).unwrap_or_default();
                    }
                    post(Ev::OpenExternal(s));
                    return LRESULT(1);
                }
            }
            WM_CLOSE => {
                if may_close(hwnd) {
                    post(Ev::Quit);
                }
                return LRESULT(0);
            }
            WM_ENDSESSION if wp.0 != 0 => {
                with(hwnd, |a| a.save_session());
                return LRESULT(0);
            }
            WM_DESTROY => {
                crate::notify::hide(hwnd);
                taskbar::release(hwnd);
                WINDOWS.set(WINDOWS.get().saturating_sub(1));
                if WINDOWS.get() == 0 {
                    PostQuitMessage(0);
                }
                return LRESULT(0);
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_is_in_the_middle() {
        assert_eq!(middle(0, 1200, 50, 1000, 240), (400, 400));
        assert_eq!(middle(0, 1200, 50, 700, 240), (300, 400));
        assert_eq!(middle(0, 400, 50, 250, 240), (50, 200));
        assert_eq!(middle(0, 200, 150, 50, 240).1, 0);
    }

    #[test]
    fn both_ways_of_counting_memory_agree() {
        let pid = std::process::id();
        let near = || {
            let (a, b) = (private_bytes(pid).unwrap() as f64, private_from_list(pid).unwrap() as f64);
            std::thread::sleep(Duration::from_millis(5));
            (a - b).abs() < a * 0.25 + 2e6
        };
        assert!((0..50).any(|_| near()));
        assert!(private_from_list(u32::MAX).is_none());
    }
}
