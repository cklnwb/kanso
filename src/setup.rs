use crate::app::color_frame;
use crate::browser;
use crate::lang;
use crate::layout::Rc4;
use crate::picker;
use crate::search;
use crate::store::{Config, Startup, Store};
use crate::theme;
use crate::ui::{Colors, Font, Painter, paint, text_width};
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const CLASS: PCWSTR = w!("KansoSetup");

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Language,
    Browser,
    Theme,
    Search,
    Address,
    Marks,
    Startup,
    AskProfile,
    AdBlock,
}

struct Row {
    kind: Kind,
    label: &'static str,
    options: Vec<String>,
    now: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Option(usize, usize),
    Go,
}

#[derive(Clone, Copy, PartialEq)]
enum End {
    Save,
    Skip,
}

struct Setup {
    rows: Vec<Row>,
    others: [Option<Vec<Row>>; 3],
    cfg: Config,
    colors: Colors,
    font: Font,
    sel: usize,
    hot: Option<Spot>,
    done: Option<End>,
}

thread_local! {
    static S: RefCell<Option<Setup>> = const { RefCell::new(None) };
    static BROWSER: Cell<bool> = const { Cell::new(false) };
}

fn row(kind: Kind, label: &'static str, options: &[&str], now: usize) -> Row {
    Row { kind, label, options: options.iter().map(|s| s.to_string()).collect(), now }
}

fn rows(store: &Store, cfg: &Config, default: bool) -> Vec<Row> {
    let themes = theme::names(&cfg.theme);
    let theme = theme::load(&store.dir, &cfg.theme);
    let g = &cfg.general;
    let engines = search::engines(&g.own_search);
    let startup = store.startup(g.restore);
    let names: Vec<_> = themes.iter().map(|n| theme::label(n)).collect();
    let mut v = vec![
        row(Kind::Language, tr!("Language", "言語（Language）", "语言（Language）"), &lang::CHOICES.map(|c| c.1), lang::now()),
        row(Kind::Theme, tr!("Theme", "テーマ", "主题"), &names, themes.iter().position(|n| *n == theme).unwrap_or(0)),
        row(
            Kind::Search, tr!("Search engine", "検索エンジン", "搜索引擎"), &engines.iter().map(|e| e.0).collect::<Vec<_>>(),
            engines.iter().position(|e| e.1 == g.search).unwrap_or(0),
        ),
        row(Kind::Address, tr!("Address bar", "アドレスバー", "地址栏"), &[tr!("Beside the tabs", "タブの横", "标签页旁边"), tr!("Below the tabs", "タブの下", "标签页下方")], store.two_rows() as usize),
        row(Kind::Marks, tr!("Bookmarks bar", "ブックマークバー", "书签栏"), &[tr!("Hide", "非表示", "隐藏"), tr!("Show below the address bar", "アドレスバーの下に表示", "显示在地址栏下方")], store.session().marks as usize),
        row(
            Kind::Startup, tr!("On startup", "起動時に開くページ", "启动时打开的页面"), &[tr!("Home", "ホーム", "主页"), tr!("Last tabs and home", "前回のタブとホーム", "上次的标签页和主页"), tr!("Last tabs", "前回のタブ", "上次的标签页")],
            Startup::ALL.iter().position(|s| s.0 == startup).unwrap_or(0),
        ),
        row(Kind::AskProfile, tr!("Profile picker", "プロファイルの選択画面", "用户配置选择画面"), &[tr!("At every startup", "起動時に表示", "每次启动时显示"), tr!("Don't show", "表示しない", "不显示")], !store.ask_profile() as usize),
    ];
    if !default {
        let yes = tr!("Yes (opens the Windows settings)", "する（Windows の設定が開きます）", "是（将打开 Windows 设置）");
        v.insert(1, row(Kind::Browser, tr!("Make Kanso the default?", "既定のブラウザにしますか？", "设为默认浏览器？"), &[yes, tr!("No", "しない", "否")], 1));
    }
    if store.ad_block().is_none() {
        v.push(row(Kind::AdBlock, tr!("Ad blocker", "広告ブロック", "广告拦截"), &[tr!("Use", "使う", "使用"), tr!("Don't use", "使わない", "不使用")], 0));
    }
    v
}

fn save(store: &Store, cfg: &Config, rows: &[Row]) -> bool {
    let mut ok = true;
    for r in rows {
        ok &= match r.kind {
            Kind::Language => store.set_config("general", "language", &format!("\"{}\"", lang::CHOICES[r.now].0)),
            Kind::Browser => {
                BROWSER.set(r.now == 0);
                true
            }
            Kind::Theme => theme::save(&store.dir, &theme::names(&cfg.theme)[r.now]),
            Kind::Search => {
                let own = &cfg.general.own_search;
                let url = search::engines(own)[r.now].1;
                store.set_search(Some(url).filter(|u| u != own))
            }
            Kind::Address => store.set_two_rows(r.now == 1),
            Kind::Marks => {
                let mut s = store.session();
                if s.marks != (r.now == 1) {
                    s.marks = r.now == 1;
                    store.save_session(&s);
                }
                store.session().marks == (r.now == 1)
            }
            Kind::Startup => store.set_startup(Startup::ALL[r.now].0),
            Kind::AskProfile => store.set_ask_profile(r.now == 0),
            Kind::AdBlock => {
                if r.now == 1 {
                    store.set_ad_block(None);
                }
                (r.now == 1) == (store.ad_block() == Some(None))
            }
        };
    }
    ok
}

fn places(f: &Font, rows: &[Row], width: i32) -> (Vec<Rc4>, Vec<(Spot, Rc4)>, i32) {
    let (cw, lh) = (f.cw, f.lh);
    let (left, right) = (3 * cw + 24 * cw, width - 3 * cw);
    let (h, step) = (lh * 7 / 4, lh * 2);
    let (mut labels, mut spots) = (vec![], vec![]);
    let mut y = lh * 5;
    for (i, r) in rows.iter().enumerate() {
        labels.push(Rc4 { x: 3 * cw, y, w: 23 * cw, h });
        let mut x = left;
        for (j, o) in r.options.iter().enumerate() {
            let w = text_width(f, o) + 3 * cw;
            if x > left && x + w > right {
                x = left;
                y += step;
            }
            spots.push((Spot::Option(i, j), Rc4 { x, y, w, h }));
            x += w + cw;
        }
        y += step + lh * 2 / 3;
    }
    let w = 30 * cw;
    y += lh / 2;
    spots.push((Spot::Go, Rc4 { x: (width - w) / 2, y, w, h: lh * 2 }));
    (labels, spots, y + lh * 5)
}

impl Setup {
    fn draw(&self, p: &Painter, all: Rc4) {
        let (c, lh) = (self.colors, self.font.lh);
        let on = if c.accent.iter().map(|v| *v as u32).sum::<u32>() > 420 { [0x10; 3] } else { [0xFF; 3] };
        let line = |y: i32| Rc4 { x: all.x, y, w: all.w, h: lh };
        p.text_center(line(lh * 3 / 2), tr!("Welcome to Kanso", "Kanso へようこそ", "欢迎使用 Kanso"), c.text);
        p.text_center(line(lh * 3), tr!("Choose what you like. You can change it later under “…” > Settings at the top right", "好みに合わせて選んでください。あとから右上の「…」の「設定」でいつでも変えられます", "请按喜好选择。之后可随时在右上角“…”的“设置”中更改"), c.dim);
        let (labels, spots, _) = places(&self.font, &self.rows, all.w);
        for (i, (r, l)) in self.rows.iter().zip(labels).enumerate() {
            p.text(l, r.label, if i == self.sel { c.accent } else { c.text });
        }
        for (s, r) in spots {
            let hot = self.hot == Some(s);
            match s {
                Spot::Option(i, j) => {
                    let row = &self.rows[i];
                    let now = row.now == j;
                    p.pill(r, if now { c.accent } else if hot { c.line } else { c.sel });
                    p.text_center(r, &row.options[j], if now { on } else { c.text });
                }
                Spot::Go => {
                    if self.sel == self.rows.len() {
                        let g = lh / 6;
                        p.pill(Rc4 { x: r.x - g, y: r.y - g, w: r.w + 2 * g, h: r.h + 2 * g }, c.text);
                    }
                    p.pill(r, c.accent);
                    p.text_center(r, tr!("Start with these settings (Enter)", "この設定で始める（Enter）", "以此设置开始（Enter）"), on);
                }
            }
        }
        p.text_center(line(all.h - lh * 2), tr!("↑ ↓ item   ← → choose   Esc start without changes", "↑ ↓ で項目   ← → で選ぶ   Esc 何も変えずに始める", "↑ ↓ 项目   ← → 选择   Esc 不更改直接开始"), c.dim);
    }

    fn pick(&mut self, i: usize, j: usize) {
        self.sel = i;
        if self.rows[i].kind == Kind::Language {
            if let Some(mut v) = self.others[j].take() {
                for (a, b) in v.iter_mut().zip(&self.rows) {
                    a.now = b.now;
                }
                self.others[lang::now()] = Some(std::mem::replace(&mut self.rows, v));
                lang::set(j);
            }
        }
        self.rows[i].now = j;
        if self.rows[i].kind == Kind::Theme {
            self.colors = theme::colors(&theme::names(&self.cfg.theme)[j], &self.cfg.theme).0;
        }
    }

    fn at(&self, hwnd: HWND, lp: LPARAM) -> Option<Spot> {
        let mut r = RECT::default();
        let _ = unsafe { GetClientRect(hwnd, &mut r) };
        let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
        places(&self.font, &self.rows, r.right).1.into_iter().find(|s| s.1.contains(x, y)).map(|s| s.0)
    }
}

pub fn wants_default() -> bool {
    BROWSER.take()
}

pub fn focus_existing() -> bool {
    picker::focus_window(CLASS)
}

pub fn ask(store: &Store) -> bool {
    store.set_setup(true);
    let cfg = store.config().0;
    let first = lang::now();
    let default = browser::is_default();
    let mut others = [0, 1, 2].map(|i| {
        lang::set(i);
        Some(rows(store, &cfg, default))
    });
    lang::set(first);
    let rows = others[first].take().unwrap_or_default();
    let (colors, dark) = theme::colors(&theme::load(&store.dir, &cfg.theme), &cfg.theme);
    let size = |f: &Font| {
        let w = 116 * f.cw;
        (w, others.iter().flatten().chain([&rows]).map(|r| places(f, r, w).2).max().unwrap_or(0))
    };
    let Some((hwnd, font, _)) = (unsafe { picker::window(CLASS, wndproc, &cfg.theme, size) }) else { return true };
    color_frame(hwnd, colors, dark);
    S.set(Some(Setup { rows, others, cfg, colors, font, sel: 0, hot: None, done: None }));
    unsafe { picker::run(hwnd) };
    let Some(s) = S.take() else { return true };
    match s.done {
        None => return false,
        Some(End::Skip) => lang::set(first),
        Some(End::Save) => {
            if !save(store, &s.cfg, &s.rows) {
                unsafe {
                    MessageBoxW(None, &HSTRING::from(tr!("Some settings could not be saved. Choose them again under “…” > Settings at the top right.", "一部の設定を保存できませんでした。右上の「…」の「設定」からあらためて選んでください。", "部分设置无法保存。请在右上角“…”的“设置”中重新选择。")), w!("Kanso"), MB_ICONWARNING);
                }
            }
        }
    }
    store.set_setup(false);
    true
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let mut finish = false;
        let mut frame = None;
        let known = S.with(|c| {
            let Ok(mut c) = c.try_borrow_mut() else { return false };
            let Some(s) = c.as_mut() else { return false };
            let n = s.rows.len();
            let before = s.hot;
            match m {
                WM_PAINT => {
                    paint(hwnd, &s.font, s.colors, |g, all| s.draw(g, all));
                    return true;
                }
                WM_ERASEBKGND => return true,
                WM_MOUSEMOVE => {
                    s.hot = s.at(hwnd, lp);
                    if s.hot == before {
                        return true;
                    }
                }
                WM_LBUTTONUP => match s.at(hwnd, lp) {
                    Some(Spot::Option(i, j)) => s.pick(i, j),
                    Some(Spot::Go) => s.done = Some(End::Save),
                    None => {}
                },
                WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                    VK_UP => s.sel = s.sel.saturating_sub(1),
                    VK_DOWN => s.sel = (s.sel + 1).min(n),
                    VK_TAB => s.sel = (s.sel + if GetKeyState(VK_SHIFT.0 as i32) < 0 { n } else { 1 }) % (n + 1),
                    k @ (VK_LEFT | VK_RIGHT) if s.sel < n => {
                        let r = &s.rows[s.sel];
                        let len = r.options.len();
                        s.pick(s.sel, (r.now + if k == VK_LEFT { len - 1 } else { 1 }) % len);
                    }
                    VK_RETURN => s.done = Some(End::Save),
                    VK_ESCAPE => s.done = Some(End::Skip),
                    _ => return false,
                },
                _ => return false,
            }
            finish = s.done.is_some();
            if let Some(r) = s.rows.iter().find(|r| r.kind == Kind::Theme) {
                frame = Some(theme::colors(&theme::names(&s.cfg.theme)[r.now], &s.cfg.theme));
            }
            true
        });
        if finish {
            let _ = DestroyWindow(hwnd);
        } else if let Some((c, dark)) = frame {
            color_frame(hwnd, c, dark);
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
        if known { LRESULT((m == WM_ERASEBKGND) as isize) } else { DefWindowProcW(hwnd, m, wp, lp) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_are_saved() {
        let d = std::env::temp_dir().join(format!("kanso-test-setup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        assert!(Store::first_time(&d));
        let s = Store::open(d.clone(), "");
        let cfg = s.config().0;
        s.set_setup(true);
        assert!(Store::first_time(&d));
        let mut v = rows(&s, &cfg, false);
        assert_eq!(v.len(), 9);
        assert!(v[1].kind == Kind::Browser && v[1].now == 1);
        v[1].now = 0;
        assert!(save(&s, &cfg, &v[1..2]) && wants_default() && !wants_default());
        for r in &mut v {
            r.now = 1;
        }
        assert!(save(&s, &cfg, &v) && !wants_default());
        s.set_setup(false);
        assert!(!Store::first_time(&d));
        let c = s.config().0;
        assert_eq!(c.general.language, "ja");
        assert_eq!(c.general.search, search::ENGINES[1].1);
        assert_eq!(theme::load(&s.dir, &c.theme), theme::names(&c.theme)[1]);
        assert!(s.two_rows() && s.session().marks && !s.ask_profile());
        assert!(s.startup(c.general.restore) == Startup::ALL[1].0);
        assert_eq!(s.ad_block(), Some(None));
        let v = rows(&s, &c, true);
        assert_eq!(v.len(), 7);
        assert!(v.iter().filter(|r| r.kind != Kind::Language).all(|r| r.now == 1));
        let _ = std::fs::remove_dir_all(&d);
    }
}
