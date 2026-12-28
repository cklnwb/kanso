use crate::layout::{Rc4, TabId};
use crate::popup::{self, client, wrap};
use crate::ui::{Colors, Font, Painter, paint, text_width};
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::sync::Mutex;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("KansoTranslate");
const SERVICE: &str = "https://translate.googleapis.com/translate_a/t?client=gtx";
const LONGEST: usize = 5000;
const BATCH: usize = 4000;
const ANSWER: usize = 4 << 20;

pub type Wid = (TabId, u32);
type Answer = Result<String, &'static str>;

struct Words {
    text: String,
    from: String,
    to: &'static str,
}

enum Done {
    Page(Wid, u32, Answer),
    Words(u32, Result<Words, &'static str>),
}

static DONE: Mutex<Vec<Done>> = Mutex::new(vec![]);

thread_local! {
    static ON: RefCell<HashSet<TabId>> = RefCell::new(HashSet::new());
    static S: RefCell<Option<Card>> = const { RefCell::new(None) };
    static WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static TURN: Cell<u32> = const { Cell::new(0) };
}

pub fn next_turn() -> u32 {
    TURN.set(TURN.get() + 1);
    TURN.get()
}

pub fn is_on(id: TabId) -> bool {
    ON.with_borrow(|s| s.contains(&id))
}

pub fn set_on(id: TabId, on: bool) {
    ON.with_borrow_mut(|s| if on { s.insert(id) } else { s.remove(&id) });
}

pub fn target() -> &'static str {
    ["en", "ja", "zh-CN"][crate::lang::now()]
}

pub fn collect_script() -> String {
    include_str!("translate.js").replace("$TARGET$", target())
}

pub const BACK_SCRIPT: &str = include_str!("translate-back.js");

#[derive(Deserialize)]
struct Group {
    i: u32,
    t: Vec<String>,
}

#[derive(Deserialize)]
pub struct Found {
    k: String,
    g: Vec<Group>,
}

impl Found {
    pub fn is_empty(&self) -> bool {
        self.g.is_empty()
    }
}

pub fn found(json: &str) -> Option<Found> {
    serde_json::from_str(json).ok()?
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let c = rest.find(';').filter(|e| *e < 10).and_then(|e| {
            let c = match &rest[1..e] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                n => {
                    let n = n.strip_prefix('#')?;
                    let n = n.strip_prefix(['x', 'X']).map_or_else(|| n.parse(), |h| u32::from_str_radix(h, 16)).ok()?;
                    char::from_u32(n)?
                }
            };
            Some((c, e + 1))
        });
        let (c, n) = c.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[n..];
    }
    out + rest
}

fn pack(t: &[String]) -> String {
    if let [one] = t {
        return escape(one.trim());
    }
    let mut out = String::new();
    for (i, s) in t.iter().enumerate() {
        if s.starts_with(' ') && !out.ends_with(' ') && !out.is_empty() {
            out.push(' ');
        }
        out += &format!("<a i={i}>{}</a>", escape(s.trim()));
        if s.ends_with(' ') {
            out.push(' ');
        }
    }
    out
}

fn unpack(s: &str, n: usize) -> Vec<(usize, String)> {
    if n == 1 {
        return vec![(0, unescape(s.trim()))];
    }
    let mut out: Vec<(usize, String)> = vec![];
    let mut early = String::new();
    let mut rest = s.trim();
    loop {
        let (text, tag) = rest.split_once('<').map_or((rest, None), |(a, b)| (a, Some(b)));
        let text = unescape(text);
        match out.last_mut() {
            Some((_, t)) if !(text.starts_with(' ') && t.ends_with(' ')) => t.push_str(&text),
            Some((_, t)) => t.push_str(text.trim_start()),
            None => early += &text,
        }
        let Some((tag, after)) = tag.and_then(|t| t.split_once('>')) else { break };
        let id = tag.strip_prefix("a i=").and_then(|v| v.trim_matches(['"', '\'', ' ']).parse::<usize>().ok()).filter(|i| *i < n);
        if let Some(i) = id.filter(|i| out.iter().all(|o| o.0 != *i)) {
            out.push((i, std::mem::take(&mut early)));
        }
        rest = after;
    }
    if !early.is_empty() {
        out.push((0, early));
    }
    out
}

fn form(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { out.push(b as char) } else { out += &format!("%{b:02X}") }
    }
    out
}

fn read(json: &[u8], n: usize) -> Option<Vec<(String, String)>> {
    let v: Vec<serde_json::Value> = serde_json::from_slice(json).ok()?;
    let v: Option<Vec<_>> = v
        .iter()
        .map(|x| match x {
            serde_json::Value::String(s) => Some((s.clone(), String::new())),
            x => Some((x.get(0)?.as_str()?.to_string(), x.get(1).and_then(|l| l.as_str()).unwrap_or("").to_string())),
        })
        .collect();
    v.filter(|v| v.len() == n)
}

fn ask(texts: &[String], to: &str, format: &str) -> Result<Vec<(String, String)>, &'static str> {
    let body: Vec<String> = texts.iter().map(|t| format!("q={}", form(t))).collect();
    let url = format!("{SERVICE}&sl=auto&tl={to}&format={format}");
    match unsafe { crate::update::send(&url, Some(body.join("&").as_bytes()), ANSWER) }? {
        (200, b) => read(&b, texts.len()).ok_or(tr!("Google Translate sent an answer Kanso cannot read", "Google 翻訳の答えを読み取れませんでした", "无法读取 Google 翻译的结果")),
        (429, _) => Err(tr!("Google Translate is refusing requests for now. Try again later", "Google 翻訳に一時的に断られました。時間をおいて試してください", "Google 翻译暂时拒绝了请求，请稍后再试")),
        _ => Err(tr!("Google Translate could not translate this", "Google 翻訳で訳せませんでした", "Google 翻译未能完成翻译")),
    }
}

fn batches(sizes: &[usize]) -> Vec<std::ops::Range<usize>> {
    let (mut out, mut from, mut sum) = (vec![], 0, 0);
    for (i, n) in sizes.iter().enumerate() {
        if i > from && (sum + n > BATCH || i - from >= 60) {
            out.push(from..i);
            (from, sum) = (i, 0);
        }
        sum += n;
    }
    if from < sizes.len() {
        out.push(from..sizes.len());
    }
    out
}

fn put_script(f: &Found, to: &str) -> Answer {
    let texts: Vec<String> = f.g.iter().map(|g| pack(&g.t)).collect();
    let sizes: Vec<usize> = texts.iter().map(|t| t.chars().count()).collect();
    let mut all = vec![];
    for r in batches(&sizes) {
        for (g, (t, _)) in f.g[r.clone()].iter().zip(ask(&texts[r], to, "html")?) {
            all.push((g.i, unpack(&t, g.t.len())));
        }
    }
    let (k, all) = (serde_json::to_string(&f.k).unwrap_or_default(), serde_json::to_string(&all).unwrap_or_default());
    Ok(format!("{}({k},{all})", include_str!("translate-put.js").trim_end()))
}

fn work(hwnd: HWND, msg: u32, job: impl FnOnce() -> Done + Send + 'static) {
    let h = hwnd.0 as usize;
    std::thread::spawn(move || {
        let d = job();
        if let Ok(mut l) = DONE.lock() {
            l.push(d);
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0));
        }
    });
}

pub fn page(w: Wid, turn: u32, f: Found, hwnd: HWND, msg: u32) {
    let to = target();
    work(hwnd, msg, move || Done::Page(w, turn, put_script(&f, to)));
}

fn same(a: &str, b: &str) -> bool {
    let head = |s: &str| s.split('-').next().unwrap_or("").to_ascii_lowercase();
    head(a) == head(b)
}

fn words(text: String, to: &'static str) -> Result<Words, &'static str> {
    let q = [text];
    let one = |to| ask(&q, to, "text").map(|mut v| v.remove(0));
    let (text, from) = one(to)?;
    if to != "en" && same(&from, to) {
        let (text, _) = one("en")?;
        return Ok(Words { text, from, to: "en" });
    }
    Ok(Words { text, from, to })
}

pub fn finish() -> Vec<(Wid, u32, Answer)> {
    let list = DONE.lock().map(|mut l| std::mem::take(&mut *l)).unwrap_or_default();
    let mut pages = vec![];
    for d in list {
        match d {
            Done::Page(w, turn, a) => pages.push((w, turn, a)),
            Done::Words(turn, a) => got(turn, a),
        }
    }
    pages
}

struct Line {
    text: String,
    y: i32,
    dim: bool,
}

struct Card {
    hwnd: HWND,
    owner: HWND,
    turn: u32,
    source: String,
    cut: bool,
    answer: Option<Result<Words, &'static str>>,
    lines: Vec<Line>,
    full: i32,
    scroll: i32,
    colors: Colors,
    font: Font,
    hot: Option<bool>,
    copied: bool,
}

fn head(f: &Font) -> i32 {
    f.lh * 3
}

fn foot(f: &Font) -> i32 {
    f.lh * 4
}

impl Card {
    fn layout(&mut self) {
        let f = &self.font;
        let m = popup::screen(self.owner);
        let w = (80 * f.cw).min((m.right - m.left) * 9 / 10);
        let room = w - 7 * f.cw;
        let step = f.lh * 5 / 4;
        let (mut y, mut lines) = (0, vec![]);
        let mut add = |text: &str, dim: bool, y: &mut i32| {
            for p in text.lines() {
                for t in wrap(p.trim(), |s| text_width(f, s) <= room) {
                    lines.push(Line { text: t, y: *y, dim });
                    *y += step;
                }
            }
        };
        match &self.answer {
            None => add(tr!("Translating…", "翻訳中…", "正在翻译…"), true, &mut y),
            Some(Err(e)) => add(e, false, &mut y),
            Some(Ok(a)) => add(&a.text, false, &mut y),
        }
        if self.cut {
            add(tr!("Only the first 5,000 characters were translated", "長いため、先頭の5000文字だけを訳しました", "内容过长，仅翻译了前 5000 个字符"), true, &mut y);
        }
        y += f.lh * 2 / 3;
        add(&self.source, true, &mut y);
        self.lines = lines;
        self.full = y;
        self.scroll = 0;
        let h = (head(f) + y + foot(f)).min((m.bottom - m.top) * 7 / 10);
        popup::place(self.hwnd, self.owner, w, h);
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    fn text(&self) -> Option<&str> {
        self.answer.as_ref()?.as_ref().ok().map(|a| a.text.as_str())
    }

    fn body(&self, all: Rc4) -> Rc4 {
        let f = &self.font;
        Rc4 { x: 3 * f.cw, y: head(f), w: all.w - 7 * f.cw, h: (all.h - head(f) - foot(f)).max(f.lh) }
    }

    fn scroll_by(&mut self, d: i32) {
        let b = self.body(client(self.hwnd));
        self.scroll = (self.scroll + d).min(self.full - b.h).max(0);
    }

    fn buttons(&self, all: Rc4) -> [(bool, Rc4); 2] {
        let f = &self.font;
        let (w, h, y) = (24 * f.cw, f.lh * 2, all.h - f.lh * 3);
        let x = all.w - 3 * f.cw - w;
        [(false, Rc4 { x, y, w, h }), (true, Rc4 { x: x - w - f.cw, y, w, h })]
    }

    fn at(&self, lp: LPARAM) -> Option<bool> {
        let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
        self.buttons(client(self.hwnd)).into_iter().filter(|b| !b.0 || self.text().is_some()).find(|b| b.1.contains(x, y)).map(|b| b.0)
    }

    fn copy(&mut self) {
        if let Some(t) = self.text() {
            self.copied = crate::app::copy(self.hwnd, &t.replace("\r\n", "\n").replace('\n', "\r\n"));
        }
    }

    fn draw(&self, p: &Painter, all: Rc4) {
        let (c, f) = (self.colors, &self.font);
        p.fill(all, c.panel);
        let title = match &self.answer {
            Some(Ok(a)) if !a.from.is_empty() => format!("{}  {} → {}", tr!("Google Translate", "Google 翻訳", "Google 翻译"), a.from, a.to),
            _ => tr!("Google Translate", "Google 翻訳", "Google 翻译").to_string(),
        };
        p.text(Rc4 { x: 3 * f.cw, y: f.lh, w: all.w - 5 * f.cw, h: f.lh }, &title, c.accent);
        let b = self.body(all);
        for l in &self.lines {
            let y = l.y - self.scroll;
            if y >= 0 && y + f.lh <= b.h {
                p.text(Rc4 { y: b.y + y, h: f.lh, ..b }, &l.text, if l.dim { c.dim } else { c.text });
            }
        }
        if self.full > b.h {
            let h = (b.h * b.h / self.full).max(f.lh);
            let y = b.y + (b.h - h) * self.scroll / (self.full - b.h);
            p.pill(Rc4 { x: all.w - 2 * f.cw, y, w: (f.cw / 2).max(3), h }, c.line);
        }
        for (copy, r) in self.buttons(all) {
            if copy && self.text().is_none() {
                continue;
            }
            p.pill(r, if !copy { c.accent } else if self.hot == Some(true) { c.line } else { c.sel });
            let t = match (copy, self.copied) {
                (false, _) => tr!("Close (Esc)", "閉じる（Esc）", "关闭（Esc）"),
                (true, true) => tr!("Copied", "コピーしました", "已复制"),
                (true, false) => tr!("Copy (Ctrl+C)", "コピー（Ctrl+C）", "复制（Ctrl+C）"),
            };
            p.text_center(r, t, if copy { c.text } else { popup::on(c.accent) });
        }
    }
}

fn got(turn: u32, a: Result<Words, &'static str>) {
    S.with(|c| {
        if let Some(s) = c.borrow_mut().as_mut().filter(|s| s.turn == turn) {
            s.answer = Some(a);
            s.layout();
        }
    });
}

pub fn open(owner: HWND, text: &str, colors: Colors, font: Font, msg: u32) {
    close();
    let text = text.trim();
    let source: String = text.chars().take(LONGEST).collect();
    if source.is_empty() {
        return;
    }
    let Some(hwnd) = popup::make(owner, CLASS, wndproc, tr!("Google Translate", "Google 翻訳", "Google 翻译")) else { return };
    let turn = next_turn();
    popup::border(hwnd, colors);
    let mut card = Card {
        hwnd, owner, turn, cut: source.len() < text.len(), source: source.clone(), answer: None, lines: vec![],
        full: 0, scroll: 0, colors, font, hot: None, copied: false,
    };
    card.layout();
    S.set(Some(card));
    WINDOW.set(hwnd);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    let to = target();
    work(owner, msg, move || Done::Words(turn, words(source, to)));
}

pub fn close() {
    let h = WINDOW.replace(HWND::default());
    if !h.is_invalid() {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let mut done = m == WM_CLOSE || m == WM_KEYDOWN && VIRTUAL_KEY(wp.0 as u16) == VK_ESCAPE;
        let r = S.with(|c| {
            let mut c = c.try_borrow_mut().ok()?;
            let s = c.as_mut().filter(|s| s.hwnd == hwnd)?;
            let step = s.font.lh * 5 / 4;
            match m {
                WM_PAINT => {
                    paint(hwnd, &s.font, s.colors, |p, all| s.draw(p, all));
                    return Some(LRESULT(0));
                }
                WM_ERASEBKGND => return Some(LRESULT(1)),
                WM_MOUSEMOVE => {
                    let hot = s.at(lp);
                    if s.hot == hot {
                        return Some(LRESULT(0));
                    }
                    s.hot = hot;
                }
                WM_LBUTTONUP => match s.at(lp) {
                    Some(true) => s.copy(),
                    Some(false) => done = true,
                    None => {}
                },
                WM_MOUSEWHEEL => s.scroll_by(-((wp.0 >> 16) as i16 as i32) * step * 3 / 120),
                WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                    VK_UP => s.scroll_by(-step),
                    VK_DOWN => s.scroll_by(step),
                    VK_PRIOR => s.scroll_by(-step * 10),
                    VK_NEXT | VK_SPACE => s.scroll_by(step * 10),
                    VK_C if GetKeyState(VK_CONTROL.0 as i32) < 0 => s.copy(),
                    _ => return None,
                },
                _ => return None,
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            Some(LRESULT(0))
        });
        if done {
            close();
            return LRESULT(0);
        }
        if m == WM_DESTROY {
            if WINDOW.get() == hwnd {
                WINDOW.set(HWND::default());
            }
            let _old = S.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.take_if(|s| s.hwnd == hwnd)));
        }
        r.unwrap_or_else(|| DefWindowProcW(hwnd, m, wp, lp))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_survive_the_trip() {
        let t = ["Good ".to_string(), "<b> & c".into(), " end".into()];
        assert_eq!(pack(&t), "<a i=0>Good</a> <a i=1>&lt;b&gt; &amp; c</a> <a i=2>end</a>");
        assert_eq!(pack(&[" a & b ".into()]), "a &amp; b");
        let s = |v: &[(usize, &str)]| v.iter().map(|t| (t.0, t.1.to_string())).collect::<Vec<_>>();
        assert_eq!(unpack("<a i=1>緑&#39;</a>の<a i=0>色</a>", 2), s(&[(1, "緑'の"), (0, "色")]));
        assert_eq!(unpack("前<a i=0>色</a><a i=0>と</a>", 2), s(&[(0, "前色と")]));
        assert_eq!(unpack("x &lt; <a i=9>y</a>", 2), s(&[(0, "x < y")]));
        assert_eq!(unpack("5 &lt; 6 &amp;amp; &", 1), s(&[(0, "5 < 6 &amp; &")]));
        assert_eq!(unpack("<a i=0>We </a> <a i=1>go</a> <a i=0>now</a>.", 2), s(&[(0, "We "), (1, "go now.")]));
        assert_eq!(unescape("&#x3042;&zz;&"), "あ&zz;&");
    }

    #[test]
    fn answers_are_checked() {
        assert_eq!(read(r#"[["あ","en"],"い"]"#.as_bytes(), 2).unwrap()[0], ("あ".into(), "en".into()));
        assert!(read(br#"[["a","en"]]"#, 2).is_none() && read(b"<html>", 1).is_none());
        assert_eq!(form("a b&あ"), "a%20b%26%E3%81%82");
        assert!(same("zh-TW", "zh-CN") && !same("en", "ja") && !same("", "ja"));
    }

    #[test]
    fn long_pages_are_split() {
        assert_eq!(batches(&[3000, 1500, 9000, 10]), vec![0..1, 1..2, 2..3, 3..4]);
        assert_eq!(batches(&[1; 130]), vec![0..60, 60..120, 120..130]);
        assert!(batches(&[]).is_empty());
    }

    #[test]
    fn scripts_are_whole() {
        assert!(!collect_script().contains("$TARGET$"));
        assert!(found("null").is_none() && found(r#"{"k":"a","g":[]}"#).unwrap().is_empty());
    }
}
