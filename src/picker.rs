use crate::app::{class_name, color_frame, profile_color};
use crate::layout::Rc4;
use crate::store::{Config, Profile, Store, Theme};
use crate::ui::{Colors, Font, Painter, paint, text_width, wide};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const CLASS: PCWSTR = w!("KansoPicker");
const COLS: i32 = 4;
fn ask_label() -> &'static str {
    tr!("Show this at every startup", "起動のたびにこの画面を出す", "每次启动时显示此画面")
}

struct Picker {
    profiles: Vec<Profile>,
    running: Vec<bool>,
    next: String,
    colors: Colors,
    font: Font,
    big: Font,
    sel: usize,
    ask: bool,
    mouse: Option<LPARAM>,
    done: Option<usize>,
}

thread_local! {
    static P: RefCell<Option<Picker>> = const { RefCell::new(None) };
}

pub fn focus_existing() -> bool {
    focus_window(CLASS)
}

pub fn focus_window(class: PCWSTR) -> bool {
    unsafe {
        let Ok(h) = FindWindowW(class, None) else { return false };
        let _ = ShowWindow(h, SW_RESTORE);
        let _ = SetForegroundWindow(h);
        true
    }
}

fn size(n: usize, lh: i32) -> (i32, i32) {
    let n = n as i32;
    let (cols, rows) = (n.clamp(3, COLS), (n + COLS - 1) / COLS);
    (cols * 9 * lh + 3 * lh, rows * 9 * lh + 10 * lh)
}

impl Picker {
    fn cards(&self, area: Rc4) -> Vec<Rc4> {
        let lh = self.font.lh;
        let n = self.profiles.len() as i32 + 1;
        (0..n)
            .map(|i| {
                let inrow = (n - i / COLS * COLS).min(COLS);
                let x = area.x + (area.w - inrow * 9 * lh) / 2 + i % COLS * 9 * lh;
                Rc4 { x: x + lh / 2, y: area.y + 4 * lh + i / COLS * 9 * lh, w: 8 * lh, h: 8 * lh }
            })
            .collect()
    }

    fn check(&self, area: Rc4) -> Rc4 {
        let lh = self.font.lh;
        let w = text_width(&self.font, ask_label()) + lh * 3;
        Rc4 { x: area.x + (area.w - w) / 2, y: area.y + area.h - lh * 11 / 2, w, h: lh * 7 / 4 }
    }

    fn at(&self, hwnd: HWND, lp: LPARAM) -> Option<usize> {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(hwnd, &mut r) };
        let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
        let all = Rc4 { x: 0, y: 0, w: r.right, h: r.bottom };
        self.cards(all).into_iter().chain([self.check(all)]).position(|c| c.contains(x, y))
    }

    fn draw(&self, p: &Painter, all: Rc4) {
        let (c, lh) = (self.colors, self.font.lh);
        let line = |y: i32| Rc4 { x: all.x, y, w: all.w, h: lh };
        p.text_center(line(lh * 3 / 2), tr!("Which profile do you want to open?", "どのプロファイルで開きますか？", "要用哪个用户配置打开？"), c.text);
        for (i, r) in self.cards(all).into_iter().enumerate() {
            if i == self.sel {
                p.round(r, lh, c.bar);
            }
            let d = 4 * lh;
            let dot = Rc4 { x: r.x + (r.w - d) / 2, y: r.y + lh * 2 / 3, w: d, h: d };
            let name = Rc4 { x: r.x + lh / 2, y: r.y + lh * 5, w: r.w - lh, h: lh };
            let sub = Rc4 { y: name.y + lh * 5 / 4, ..name };
            match self.profiles.get(i) {
                Some(f) => {
                    p.round(dot, d, profile_color(f));
                    let first: String = f.name.chars().take(1).collect();
                    p.with_font(&self.big, |p| {
                        p.text_center(Rc4 { y: dot.y + (d - self.big.lh) / 2, h: self.big.lh, ..dot }, &first, [0xFF; 3]);
                    });
                    p.text_center(name, &f.name, c.text);
                    if self.running[i] {
                        p.text_center(sub, tr!("Open now", "開いています", "已打开"), c.dim);
                    }
                }
                None => {
                    p.round(dot, d, c.sel);
                    p.glyph(dot, "\u{E710}", c.text, false);
                    p.text_center(name, tr!("Create new", "新しく作る", "新建"), c.text);
                    p.text_center(sub, &trf!("“{}”", "「{}」", "“{}”", self.next), c.dim);
                }
            }
        }
        let r = self.check(all);
        if self.sel == self.profiles.len() + 1 {
            p.round(r, lh / 2, c.bar);
        }
        let s = lh;
        let b = Rc4 { x: r.x + lh * 2 / 3, y: r.y + (r.h - s) / 2, w: s, h: s };
        p.round(b, lh / 3, if self.ask { c.accent } else { c.dim });
        if self.ask {
            let on = if c.accent.iter().map(|v| *v as u32).sum::<u32>() > 420 { [0x10; 3] } else { [0xFF; 3] };
            p.glyph(b, "\u{E73E}", on, false);
        } else {
            let g = (lh / 12).max(1);
            p.round(Rc4 { x: b.x + g, y: b.y + g, w: s - 2 * g, h: s - 2 * g }, lh / 3, c.bg);
        }
        p.text(Rc4 { x: b.x + s + lh / 2, w: r.x + r.w - b.x - s - lh / 2, ..r }, ask_label(), c.text);
        if !self.ask {
            p.text_center(line(r.y + r.h + lh / 4), tr!("To turn it back on, open “…” at the top right, then Settings", "戻すときは、右上の「…」の「設定」から選びます", "要恢复，请从右上角“…”的“设置”中选择"), c.dim);
        }
        p.text_center(line(all.h - lh * 2), tr!("← → then Enter   Number keys also work   Esc close", "← → で選んで Enter   数字キーでも開けます   Esc 閉じる", "← → 选择后按 Enter   也可用数字键   Esc 关闭"), c.dim);
    }
}

type Proc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

pub unsafe fn window(class: PCWSTR, proc: Proc, theme: &Theme, size: impl Fn(&Font) -> (i32, i32)) -> Option<(HWND, Font, u32)> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hIcon: LoadIconW(Some(inst), PCWSTR(1 as _)).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut mi);
        let m = mi.rcWork;
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let title = wide("Kanso");
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0), class, PCWSTR(title.as_ptr()), style, m.left, m.top, 100, 100, None, None, Some(inst), None,
        )
        .ok()?;
        let dpi = GetDpiForWindow(hwnd).max(96);
        let font = Font::new(theme, dpi);
        let (w, h) = size(&font);
        let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
        let _ = AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE(0), dpi);
        let (w, h) = ((r.right - r.left).min(m.right - m.left), (r.bottom - r.top).min(m.bottom - m.top));
        let _ = SetWindowPos(
            hwnd, None, (m.left + m.right - w) / 2, (m.top + m.bottom - h) / 2, w, h, SWP_NOZORDER | SWP_NOACTIVATE,
        );
        Some((hwnd, font, dpi))
    }
}

pub unsafe fn run(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        while IsWindow(Some(hwnd)).as_bool() && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn choose(store: &Store, cfg: &Config) -> Option<Profile> {
    unsafe {
        let profiles = store.all_profiles();
        let theme = crate::theme::load(&store.dir, &cfg.theme);
        let (colors, dark) = crate::theme::colors(&theme, &cfg.theme);
        let (hwnd, font, dpi) = window(CLASS, wndproc, &cfg.theme, |f| size(profiles.len() + 1, f.lh))?;
        color_frame(hwnd, colors, dark);
        let mut big = cfg.theme.clone();
        big.font_size *= 2.2;
        let running = profiles.iter().map(|p| FindWindowW(&class_name(p), None).is_ok()).collect();
        let next = Store::next_name(&profiles);
        P.set(Some(Picker { profiles, running, next, colors, font, big: Font::new(&big, dpi), sel: 0, ask: store.ask_profile(), mouse: None, done: None }));
        run(hwnd);
        let p = P.take()?;
        if p.ask != store.ask_profile() && !store.set_ask_profile(p.ask) {
            MessageBoxW(None, &HSTRING::from(tr!("Could not save the startup screen setting.", "起動時の画面の設定を保存できませんでした。", "无法保存启动画面的设置。")), w!("Kanso"), MB_ICONWARNING);
        }
        let i = p.done?;
        match p.profiles.get(i) {
            Some(f) => Some(f.clone()),
            None => match store.add_profile(&p.next) {
                Ok(f) => Some(f),
                Err(_) => {
                    MessageBoxW(None, &HSTRING::from(tr!("Could not create the profile.", "プロファイルを作れませんでした。", "无法创建用户配置。")), w!("Kanso"), MB_ICONERROR);
                    None
                }
            },
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let mut finish = false;
        let known = P.with(|c| {
            let Ok(mut c) = c.try_borrow_mut() else { return false };
            let Some(p) = c.as_mut() else { return false };
            let n = p.profiles.len() + 1;
            let before = (p.sel, p.ask);
            match m {
                WM_PAINT => {
                    paint(hwnd, &p.font, p.colors, |g, all| p.draw(g, all));
                    return true;
                }
                WM_ERASEBKGND => return true,
                WM_MOUSEMOVE => {
                    let moved = p.mouse.replace(lp).is_some_and(|o| o != lp);
                    if moved {
                        p.sel = p.at(hwnd, lp).unwrap_or(p.sel);
                    }
                }
                WM_LBUTTONUP => {
                    if let Some(i) = p.at(hwnd, lp) {
                        if i == n {
                            p.ask = !p.ask;
                            let _ = InvalidateRect(Some(hwnd), None, false);
                            return true;
                        }
                        p.done = Some(i);
                        finish = true;
                    }
                }
                WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                    VK_LEFT => p.sel = (p.sel + n) % (n + 1),
                    VK_RIGHT | VK_TAB => p.sel = (p.sel + 1) % (n + 1),
                    VK_UP if p.sel == n => p.sel = n - 1,
                    VK_UP => p.sel = p.sel.checked_sub(COLS as usize).unwrap_or(p.sel),
                    VK_DOWN if p.sel + (COLS as usize) < n => p.sel += COLS as usize,
                    VK_DOWN => p.sel = n,
                    VK_RETURN | VK_SPACE if p.sel == n => p.ask = !p.ask,
                    VK_RETURN | VK_SPACE => {
                        p.done = Some(p.sel);
                        finish = true;
                    }
                    VK_ESCAPE => finish = true,
                    VIRTUAL_KEY(k) => {
                        let d = match k {
                            0x30..=0x39 => k - 0x30,
                            0x60..=0x69 => k - 0x60,
                            _ => return false,
                        };
                        if let Some(i) = p.profiles.iter().position(|f| f.name == d.to_string()) {
                            p.done = Some(i);
                            finish = true;
                        }
                    }
                },
                _ => return false,
            }
            if (p.sel, p.ask) != before {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            true
        });
        if finish {
            let _ = DestroyWindow(hwnd);
        }
        if known { LRESULT((m == WM_ERASEBKGND) as isize) } else { DefWindowProcW(hwnd, m, wp, lp) }
    }
}
