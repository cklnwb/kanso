use crate::app::{Ev, color_frame, post_from};
use crate::layout::Rc4;
use crate::store::parse_color;
use crate::theme::{self, Own};
use crate::ui::{Colors, Font, Painter, cref, paint, text_width, wide};
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::Controls::EM_SETLIMITTEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const CLASS: PCWSTR = w!("KansoMaker");
const NAME_MAX: usize = 24;

#[derive(Clone, Copy, PartialEq)]
enum Spot {
    Color(usize),
    Save,
    Cancel,
    Delete,
}

struct Maker {
    hwnd: HWND,
    old: Option<String>,
    edits: [HWND; 4],
    shown: [[u8; 3]; 3],
    colors: Colors,
    font: Font,
    brush: HBRUSH,
    error: &'static str,
    sure: bool,
    hot: Option<Spot>,
}

impl Drop for Maker {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.brush.into());
        }
    }
}

thread_local! {
    static S: RefCell<Option<Maker>> = const { RefCell::new(None) };
    static MINE: RefCell<[COLORREF; 16]> = const { RefCell::new([COLORREF(0xFFFFFF); 16]) };
    static WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

struct Places {
    labels: [Rc4; 4],
    fields: [Rc4; 4],
    preview: Rc4,
    note: Rc4,
    spots: Vec<(Spot, Rc4)>,
    height: i32,
}

fn places(f: &Font, width: i32, delete: bool) -> Places {
    let (cw, lh) = (f.cw, f.lh);
    let (x, right) = (3 * cw, width - 3 * cw);
    let (h, step) = (lh * 7 / 4, lh * 9 / 4);
    let at = |i: i32| lh * 3 / 2 + i * step;
    let left = x + 18 * cw;
    let mut spots = vec![];
    let labels = [0, 1, 2, 3].map(|i| Rc4 { x, y: at(i), w: 17 * cw, h });
    let fields = [0, 1, 2, 3].map(|i| {
        let skip = if i == 0 { 0 } else { 9 * cw };
        if i > 0 {
            spots.push((Spot::Color(i as usize - 1), Rc4 { x: left, y: at(i), w: 8 * cw, h }));
        }
        Rc4 { x: left + skip, y: at(i), w: right - left - skip, h }
    });
    let preview = Rc4 { x, y: at(4) + lh / 2, w: right - x, h: lh * 6 };
    let note = Rc4 { x, y: preview.y + preview.h + lh / 2, w: right - x, h: lh * 3 / 2 };
    let y = note.y + note.h + lh / 2;
    let w = 14 * cw;
    let button = |n: i32| Rc4 { x: right - w * n - cw * (n - 1), y, w, h: lh * 2 };
    spots.push((Spot::Save, button(1)));
    spots.push((Spot::Cancel, button(2)));
    if delete {
        spots.push((Spot::Delete, Rc4 { x, y, w: 22 * cw, h: lh * 2 }));
    }
    Places { labels, fields, preview, note, spots, height: y + lh * 3 }
}

fn text_of(h: HWND) -> String {
    let mut b = vec![0u16; unsafe { GetWindowTextLengthW(h) } as usize + 1];
    let n = unsafe { GetWindowTextW(h, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n]).trim().into()
}

fn color_of(s: &str) -> Option<[u8; 3]> {
    parse_color(&format!("#{}", s.trim().trim_start_matches('#')))
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn width(hwnd: HWND) -> i32 {
    let mut r = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut r);
    }
    r.right
}

impl Maker {
    fn at(&self, lp: LPARAM) -> Option<Spot> {
        let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
        places(&self.font, width(self.hwnd), self.old.is_some()).spots.into_iter().find(|s| s.1.contains(x, y)).map(|s| s.0)
    }

    fn read(&mut self) {
        for (i, c) in self.shown.iter_mut().enumerate() {
            if let Some(v) = color_of(&text_of(self.edits[i + 1])) {
                *c = v;
            }
        }
        self.error = "";
        self.sure = false;
    }

    fn draw(&self, p: &Painter, all: Rc4) {
        let (c, cw, lh) = (self.colors, self.font.cw, self.font.lh);
        let on = |c: [u8; 3]| if c.iter().map(|v| *v as u32).sum::<u32>() > 420 { [0x10; 3] } else { [0xFF; 3] };
        let a = places(&self.font, all.w, self.old.is_some());
        let names = [tr!("Name", "名前", "名称"), tr!("Background", "背景", "背景"), tr!("Text", "文字", "文字"), tr!("Accent", "差し色", "强调色")];
        for (n, r) in names.iter().zip(a.labels) {
            p.text(r, n, c.text);
        }
        for r in a.fields {
            p.well(r, c.well);
        }
        let v = Colors::new(self.shown[0], self.shown[1], self.shown[2]);
        let b = a.preview;
        p.round(b, lh / 2, c.line);
        let b = Rc4 { x: b.x + 1, y: b.y + 1, w: b.w - 2, h: b.h - 2 };
        p.round(b, lh / 2, v.bg);
        let tab = Rc4 { x: b.x + cw, y: b.y + lh / 2, w: 16 * cw, h: lh * 3 / 2 };
        p.pill(tab, v.tab);
        p.text_center(tab, tr!("Open tab", "開いているタブ", "当前标签页"), v.text);
        p.text(Rc4 { x: tab.x + tab.w + 2 * cw, w: b.w - tab.w - 4 * cw, ..tab }, tr!("Other tab", "ほかのタブ", "其他标签页"), v.dim);
        let line = Rc4 { x: b.x + 2 * cw, y: b.y + lh * 5 / 2, w: b.w - 4 * cw, h: lh };
        p.text(line, tr!("Text looks like this", "文字はこのように見えます", "文字显示效果"), v.text);
        p.text(Rc4 { y: line.y + lh * 5 / 4, ..line }, tr!("Notes look like this", "説明はこのように見えます", "说明文字显示效果"), v.dim);
        let go = Rc4 { x: b.x + b.w - 17 * cw, y: b.y + b.h - lh * 5 / 2, w: 15 * cw, h: lh * 7 / 4 };
        p.pill(go, v.accent);
        p.text_center(go, tr!("Selected", "選択中", "已选择"), on(v.accent));
        let hard = theme::contrast(self.shown[0], self.shown[1]) < 4.5;
        if !self.error.is_empty() {
            p.text(a.note, self.error, c.accent);
        } else if hard {
            p.text(a.note, tr!("This text color may be hard to read on this background", "この背景では、文字が読みにくいかもしれません", "在此背景上文字可能不易阅读"), c.dim);
        }
        for (s, r) in a.spots {
            let hot = self.hot == Some(s);
            let plain = if hot { c.line } else { c.sel };
            match s {
                Spot::Color(i) => {
                    p.pill(r, if hot { c.text } else { c.line });
                    p.pill(Rc4 { x: r.x + 2, y: r.y + 2, w: r.w - 4, h: r.h - 4 }, self.shown[i]);
                }
                Spot::Save => {
                    p.pill(r, c.accent);
                    p.text_center(r, tr!("Save", "保存", "保存"), on(c.accent));
                }
                Spot::Cancel => {
                    p.pill(r, plain);
                    p.text_center(r, tr!("Cancel", "やめる", "取消"), c.text);
                }
                Spot::Delete => {
                    p.pill(r, plain);
                    let t = if self.sure { tr!("Click again to delete", "もう一度押すと消えます", "再次点击即删除") } else { tr!("Delete theme", "このテーマを消す", "删除主题") };
                    p.text_center(r, t, if self.sure { c.accent } else { c.text });
                }
            }
        }
    }

    fn save(&mut self) -> Option<Ev> {
        let name = text_of(self.edits[0]);
        let got: Vec<_> = self.edits[1..].iter().filter_map(|e| color_of(&text_of(*e))).collect();
        self.error = if name.is_empty() {
            tr!("Enter a name", "名前を入れてください", "请输入名称")
        } else if theme::taken(&name, self.old.as_deref()) {
            tr!("This name is already used", "この名前はもう使われています", "此名称已被使用")
        } else if got.len() != 3 {
            tr!("Write colors as # and six digits, for example #1F1F1F", "色は #1F1F1F のように、# と6桁で書いてください", "颜色请写成 # 加六位，例如 #1F1F1F")
        } else {
            let own = Own { name: name.clone(), background: hex(got[0]), text: hex(got[1]), accent: hex(got[2]) };
            if theme::put(self.old.as_deref(), Some(own)) {
                return Some(Ev::ThemeMade(Some(name)));
            }
            tr!("Could not save the theme", "テーマを保存できませんでした", "无法保存主题")
        };
        None
    }

    fn delete(&mut self) -> Option<Ev> {
        let old = self.old.clone()?;
        if !std::mem::replace(&mut self.sure, true) {
            return None;
        }
        if theme::put(Some(&old), None) {
            return Some(Ev::ThemeMade(None));
        }
        self.error = tr!("Could not delete", "消せませんでした", "无法删除");
        None
    }
}

pub fn open(owner: HWND, old: Option<String>, start: Colors, look: Colors, dark: bool, font: Font) {
    close();
    unsafe {
        let Ok(inst) = GetModuleHandleW(None) else { return };
        let inst: HINSTANCE = inst.into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: inst,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let title = if old.is_some() { tr!("Change theme", "テーマを変える", "更改主题") } else { tr!("New theme", "新しいテーマ", "新主题") };
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut o = RECT::default();
        let _ = GetWindowRect(owner, &mut o);
        let Ok(hwnd) = CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &HSTRING::from(title), style, o.left, o.top, 10, 10, Some(owner), None, Some(inst), None) else { return };
        let cw = font.cw;
        let w = (70 * cw).max(text_width(&font, tr!("Write colors as # and six digits, for example #1F1F1F", "色は #1F1F1F のように、# と6桁で書いてください", "颜色请写成 # 加六位，例如 #1F1F1F")) + 8 * cw);
        let a = places(&font, w, old.is_some());
        let mut r = RECT { left: 0, top: 0, right: w, bottom: a.height };
        let _ = windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE(0), windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd).max(96));
        let (fw, fh) = (r.right - r.left, r.bottom - r.top);
        let _ = SetWindowPos(hwnd, None, (o.left + o.right - fw) / 2, (o.top + o.bottom - fh) / 2, fw, fh, SWP_NOZORDER | SWP_NOACTIVATE);
        let texts = [old.clone().unwrap_or_default(), hex(start.bg), hex(start.text), hex(start.accent)];
        let mut edits = [HWND::default(); 4];
        for (i, (r, t)) in a.fields.iter().zip(&texts).enumerate() {
            let t = wide(t);
            let e = CreateWindowExW(
                WINDOW_EX_STYLE(0), w!("EDIT"), PCWSTR(t.as_ptr()), WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                r.x + cw, r.y + (r.h - font.th) / 2, r.w - 2 * cw, font.th, Some(hwnd), None, Some(inst), None,
            );
            let Ok(e) = e else {
                let _ = DestroyWindow(hwnd);
                return;
            };
            SendMessageW(e, WM_SETFONT, Some(WPARAM(font.h.0 as usize)), None);
            SendMessageW(e, EM_SETLIMITTEXT, Some(WPARAM(if i == 0 { NAME_MAX } else { 7 })), None);
            edits[i] = e;
        }
        color_frame(hwnd, look, dark);
        S.set(Some(Maker {
            hwnd, old, edits, shown: [start.bg, start.text, start.accent], colors: look, font, brush: CreateSolidBrush(cref(look.well)), error: "", sure: false, hot: None,
        }));
        WINDOW.set(hwnd);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetFocus(Some(edits[0]));
    }
}

pub fn close() {
    let h = WINDOW.replace(HWND::default());
    if !h.is_invalid() {
        unsafe {
            let _ = DestroyWindow(h);
        }
    }
}

pub fn key(m: &MSG) -> bool {
    let top = WINDOW.get();
    if m.message != WM_KEYDOWN || top.is_invalid() || (m.hwnd != top && unsafe { GetParent(m.hwnd) }.ok() != Some(top)) {
        return false;
    }
    match VIRTUAL_KEY(m.wParam.0 as u16) {
        VK_ESCAPE => close(),
        VK_RETURN => press(Spot::Save),
        VK_TAB => {
            let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            let next = S.with_borrow(|s| {
                let e = s.as_ref()?.edits;
                let i = e.iter().position(|e| *e == m.hwnd).unwrap_or(3);
                Some(e[(i + if back { 3 } else { 1 }) % 4])
            });
            if let Some(e) = next {
                unsafe {
                    let _ = SetFocus(Some(e));
                    SendMessageW(e, 0x00B1, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
            }
        }
        _ => return false,
    }
    true
}

fn press(s: Spot) {
    let hwnd = WINDOW.get();
    let done = match s {
        Spot::Cancel => return close(),
        Spot::Color(i) => return choose_color(hwnd, i),
        Spot::Save => S.with_borrow_mut(|m| m.as_mut().and_then(|m| m.save())),
        Spot::Delete => S.with_borrow_mut(|m| m.as_mut().and_then(|m| m.delete())),
    };
    if let Some(e) = done {
        post_from(hwnd, e);
        close();
    } else {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

fn choose_color(hwnd: HWND, i: usize) {
    let Some((edit, now)) = S.with_borrow(|s| s.as_ref().map(|s| (s.edits[i + 1], s.shown[i]))) else { return };
    let mut mine = MINE.with_borrow(|m| *m);
    let mut c = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd,
        rgbResult: cref(now),
        lpCustColors: mine.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..Default::default()
    };
    let ok = unsafe { ChooseColorW(&mut c) }.as_bool();
    MINE.set(mine);
    if ok && WINDOW.get() == hwnd {
        let v = c.rgbResult.0;
        let t = wide(&hex([v as u8, (v >> 8) as u8, (v >> 16) as u8]));
        unsafe {
            let _ = SetWindowTextW(edit, PCWSTR(t.as_ptr()));
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let mut hit = None;
        let r = S.with(|c| {
            let mut c = c.try_borrow_mut().ok()?;
            let s = c.as_mut().filter(|s| s.hwnd == hwnd)?;
            match m {
                WM_PAINT => {
                    paint(hwnd, &s.font, s.colors, |p, all| s.draw(p, all));
                    return Some(LRESULT(0));
                }
                WM_ERASEBKGND => return Some(LRESULT(1)),
                WM_CTLCOLOREDIT => {
                    let dc = HDC(wp.0 as *mut _);
                    SetTextColor(dc, cref(s.colors.text));
                    SetBkColor(dc, cref(s.colors.well));
                    return Some(LRESULT(s.brush.0 as isize));
                }
                WM_COMMAND if (wp.0 >> 16) as u32 == EN_CHANGE => s.read(),
                WM_MOUSEMOVE => {
                    let hot = s.at(lp);
                    if std::mem::replace(&mut s.hot, hot) == hot {
                        return Some(LRESULT(0));
                    }
                }
                WM_LBUTTONUP => {
                    hit = s.at(lp);
                    return Some(LRESULT(0));
                }
                _ => return None,
            }
            let _ = InvalidateRect(Some(hwnd), None, false);
            Some(LRESULT(0))
        });
        if let Some(s) = hit {
            press(s);
        }
        match m {
            WM_CLOSE => {
                close();
                return LRESULT(0);
            }
            WM_DESTROY => {
                if WINDOW.get() == hwnd {
                    WINDOW.set(HWND::default());
                }
                let _old = S.with(|c| c.try_borrow_mut().ok().and_then(|mut c| c.take_if(|s| s.hwnd == hwnd)));
            }
            _ => {}
        }
        r.unwrap_or_else(|| DefWindowProcW(hwnd, m, wp, lp))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_read() {
        assert_eq!([color_of("#1f1F1F"), color_of("BF5A45"), color_of("#12"), color_of("あいう")], [Some([0x1F; 3]), Some([0xBF, 0x5A, 0x45]), None, None]);
        assert_eq!(hex([0xBF, 0x5A, 5]), "#BF5A05");
    }

    #[test]
    fn nothing_overlaps() {
        let f = Font::new(&crate::store::Theme::default(), 96);
        let a = places(&f, 70 * f.cw, true);
        let all: Vec<_> = a.spots.iter().map(|s| s.1).chain(a.fields).chain([a.preview, a.note]).collect();
        for (i, x) in all.iter().enumerate() {
            for y in &all[i + 1..] {
                assert!(x.x + x.w <= y.x || y.x + y.w <= x.x || x.y + x.h <= y.y || y.y + y.h <= x.y, "{x:?} {y:?}");
            }
        }
    }
}
