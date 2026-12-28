use crate::layout::Rc4;
use crate::store::{Theme, mix};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::System::Com::IStream;
use windows::core::PCWSTR;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn rect(r: Rc4) -> RECT {
    RECT { left: r.x, top: r.y, right: r.x + r.w, bottom: r.y + r.h }
}

type Rgb = [u8; 3];

pub fn cref(c: Rgb) -> COLORREF {
    COLORREF(c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16)
}

#[derive(Clone, Copy)]
pub struct Colors {
    pub bg: Rgb,
    pub text: Rgb,
    pub accent: Rgb,
    pub dim: Rgb,
    pub line: Rgb,
    pub sel: Rgb,
    pub panel: Rgb,
    pub bar: Rgb,
    pub well: Rgb,
    pub tab: Rgb,
}

impl Colors {
    pub fn new(bg: Rgb, text: Rgb, accent: Rgb) -> Self {
        let sum = |c: Rgb| c.iter().map(|v| *v as u32).sum::<u32>();
        let well = if sum(bg) < sum(text) { mix(bg, text, 0.06) } else { mix(bg, [0; 3], 0.05) };
        Colors { well, bg, text, accent, dim: mix(bg, text, 0.63), line: mix(bg, text, 0.25), sel: mix(bg, text, 0.13), panel: mix(bg, text, 0.06), bar: mix(bg, text, 0.12), tab: mix(bg, accent, 0.25) }
    }
}

pub fn font_names() -> Vec<String> {
    unsafe extern "system" fn each(lf: *const LOGFONTW, _: *const TEXTMETRICW, _: u32, out: LPARAM) -> i32 {
        unsafe {
            let (lf, out) = (&*lf, &mut *(out.0 as *mut Vec<String>));
            let n = lf.lfFaceName.iter().position(|c| *c == 0).unwrap_or(lf.lfFaceName.len());
            let name = String::from_utf16_lossy(&lf.lfFaceName[..n]);
            if !name.starts_with('@') && lf.lfCharSet != SYMBOL_CHARSET {
                out.push(name);
            }
        }
        1
    }
    let list = |set| {
        let mut v: Vec<String> = vec![];
        let lf = LOGFONTW { lfCharSet: set, ..Default::default() };
        unsafe {
            let dc = GetDC(None);
            EnumFontFamiliesExW(dc, &lf, Some(each), LPARAM(&raw mut v as isize), 0);
            ReleaseDC(None, dc);
        }
        v.sort();
        v.dedup();
        v
    };
    let mut all = list(SHIFTJIS_CHARSET);
    let rest: Vec<String> = list(DEFAULT_CHARSET).into_iter().filter(|n| !all.contains(n)).collect();
    all.extend(rest);
    all
}

pub struct Font {
    pub h: HFONT,
    pub cw: i32,
    pub lh: i32,
    pub th: i32,
    icon: HFONT,
    icon_small: HFONT,
}

impl Font {
    pub fn new(t: &Theme, dpi: u32) -> Self {
        let size = if t.font_size.is_finite() { t.font_size.clamp(6.0, 40.0) } else { 10.0 };
        let px = (size * dpi as f32 / 72.0).round() as i32;
        let gap = (px / 2).max(3);
        unsafe {
            let dc = GetDC(None);
            let mut made = None;
            for name in [t.font.as_str(), "Yu Gothic UI", "Meiryo UI"] {
                let w = wide(name);
                let h = CreateFontW(
                    -px, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, DEFAULT_PITCH.0 as u32, PCWSTR(w.as_ptr()),
                );
                let old = SelectObject(dc, h.into());
                let mut face = [0u16; 64];
                let n = GetTextFaceW(dc, Some(&mut face)) as usize;
                let real = String::from_utf16_lossy(&face[..n.min(64)]);
                let same = real.trim_end_matches('\0').eq_ignore_ascii_case(name);
                let mut tm = TEXTMETRICW::default();
                let _ = GetTextMetricsW(dc, &mut tm);
                let mut sz = SIZE::default();
                let _ = GetTextExtentPoint32W(dc, &[b'0' as u16], &mut sz);
                SelectObject(dc, old);
                let f = Font { h, cw: sz.cx.max(1), lh: tm.tmHeight + gap, th: tm.tmHeight, icon: HFONT::default(), icon_small: HFONT::default() };
                if same || name == "Meiryo UI" {
                    made = Some(f);
                    break;
                }
                let _ = DeleteObject(h.into());
            }
            let mut f = made.unwrap();
            f.icon = icon_font(dc, px * 6 / 5);
            f.icon_small = icon_font(dc, px * 4 / 5);
            ReleaseDC(None, dc);
            f
        }
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            for h in [self.h, self.icon, self.icon_small] {
                let _ = DeleteObject(h.into());
            }
        }
    }
}

unsafe fn icon_font(dc: HDC, px: i32) -> HFONT {
    unsafe {
        let make = |name: &str| {
            let w = wide(name);
            CreateFontW(
                -px, 0, 0, 0, FW_NORMAL.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY, DEFAULT_PITCH.0 as u32, PCWSTR(w.as_ptr()),
            )
        };
        let h = make("Segoe Fluent Icons");
        let old = SelectObject(dc, h.into());
        let mut face = [0u16; 64];
        let n = GetTextFaceW(dc, Some(&mut face)) as usize;
        SelectObject(dc, old);
        if String::from_utf16_lossy(&face[..n.min(64)]).starts_with("Segoe Fluent") {
            return h;
        }
        let _ = DeleteObject(h.into());
        make("Segoe MDL2 Assets")
    }
}

pub fn start_gdiplus() {
    let mut token = 0usize;
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    unsafe {
        GdiplusStartup(&mut token, &input, std::ptr::null_mut());
    }
}

pub struct Icon(*mut GpBitmap, Option<u32>);

impl Icon {
    fn load(s: &IStream) -> Option<Icon> {
        let mut b = std::ptr::null_mut();
        let ok = unsafe { GdipCreateBitmapFromStream(s, &mut b) } == Status(0);
        (ok && !b.is_null()).then(|| Icon(b, unsafe { shade(b) }))
    }

    pub fn bitmap(&self, s: i32) -> Option<HBITMAP> {
        const ARGB: i32 = 0x26200A;
        unsafe {
            let (mut b, mut g, mut h) = (std::ptr::null_mut(), std::ptr::null_mut(), HBITMAP::default());
            if GdipCreateBitmapFromScan0(s, s, 0, ARGB, None, &mut b) != Status(0) {
                return None;
            }
            GdipGetImageGraphicsContext(b as *mut GpImage, &mut g);
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            GdipDrawImageRectI(g, self.0 as *mut GpImage, 0, 0, s, s);
            GdipDeleteGraphics(g);
            let ok = GdipCreateHBITMAPFromBitmap(b, &mut h, 0) == Status(0);
            GdipDisposeImage(b as *mut GpImage);
            ok.then_some(h)
        }
    }

    pub fn from_bytes(b: &[u8]) -> Option<Icon> {
        if b.is_empty() {
            return None;
        }
        Self::load(&unsafe { windows::Win32::UI::Shell::SHCreateMemStream(Some(b)) }?)
    }
}

unsafe fn shade(b: *mut GpBitmap) -> Option<u32> {
    let (mut w, mut h) = (0, 0);
    unsafe {
        GdipGetImageWidth(b as *mut GpImage, &mut w);
        GdipGetImageHeight(b as *mut GpImage, &mut h);
    }
    let (mut sum, mut seen) = (0, 0);
    const N: u32 = 24;
    for i in 0..N * N {
        let mut c = 0u32;
        unsafe { GdipBitmapGetPixel(b, ((i % N) * w / N) as i32, ((i / N) * h / N) as i32, &mut c) };
        if c >> 24 > 128 {
            sum += luma([(c >> 16) as u8, (c >> 8) as u8, c as u8]);
            seen += 1;
        }
    }
    (seen > 0 && seen < N * N * 9 / 10).then(|| sum / seen)
}

fn luma(c: Rgb) -> u32 {
    (c[0] as u32 * 299 + c[1] as u32 * 587 + c[2] as u32 * 114) / 1000
}

impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            GdipDisposeImage(self.0 as *mut GpImage);
        }
    }
}

pub struct Painter<'a> {
    pub dc: HDC,
    pub f: &'a Font,
    pub c: Colors,
}

pub fn text_width(f: &Font, s: &str) -> i32 {
    let w: Vec<u16> = s.encode_utf16().collect();
    let mut sz = SIZE::default();
    unsafe {
        let dc = GetDC(None);
        let old = SelectObject(dc, f.h.into());
        let _ = GetTextExtentPoint32W(dc, &w, &mut sz);
        SelectObject(dc, old);
        ReleaseDC(None, dc);
    }
    sz.cx
}

impl Painter<'_> {
    pub fn fill(&self, r: Rc4, c: Rgb) {
        unsafe {
            SetBkColor(self.dc, cref(c));
            let _ = ExtTextOutW(self.dc, 0, 0, ETO_OPAQUE, Some(&rect(r)), PCWSTR::null(), 0, None);
        }
    }

    pub fn width(&self, s: &str) -> i32 {
        let w: Vec<u16> = s.encode_utf16().collect();
        let mut sz = SIZE::default();
        unsafe {
            let _ = GetTextExtentPoint32W(self.dc, &w, &mut sz);
        }
        sz.cx
    }

    pub fn text(&self, r: Rc4, s: &str, c: Rgb) -> i32 {
        if r.w <= 0 || s.is_empty() {
            return 0;
        }
        let s: String = s.chars().take(400).map(|c| if c.is_control() { ' ' } else { c }).collect();
        let mut w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            SetTextColor(self.dc, cref(c));
            let fmt = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_END_ELLIPSIS;
            DrawTextW(self.dc, &mut w, &mut rect(r), fmt);
        }
        self.width(&s).min(r.w)
    }

    pub fn text_cut(&self, r: Rc4, s: &str, c: Rgb) -> i32 {
        if r.w <= 0 || s.is_empty() {
            return 0;
        }
        let s: String = s.chars().take(400).map(|c| if c.is_control() { ' ' } else { c }).collect();
        let mut w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            SetTextColor(self.dc, cref(c));
            let fmt = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER;
            DrawTextW(self.dc, &mut w, &mut rect(r), fmt);
        }
        self.width(&s).min(r.w)
    }

    pub fn text_right(&self, r: Rc4, s: &str, c: Rgb) -> i32 {
        let w = self.width(s);
        if w > r.w {
            return self.text(r, s, c);
        }
        self.text_cut(Rc4 { x: r.x + r.w - w, w: w + self.f.cw, ..r }, s, c)
    }

    pub fn round(&self, r: Rc4, d: i32, c: Rgb) {
        let d = d.min(r.w).min(r.h);
        if d <= 0 {
            return;
        }
        unsafe {
            let (mut g, mut path, mut b) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            GdipCreateFromHDC(self.dc, &mut g);
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipCreatePath(FillModeAlternate, &mut path);
            let (x1, y1) = (r.x + r.w - d, r.y + r.h - d);
            for (x, y, a) in [(r.x, r.y, 180.0), (x1, r.y, 270.0), (x1, y1, 0.0), (r.x, y1, 90.0)] {
                GdipAddPathArcI(path, x, y, d, d, a, 90.0);
            }
            GdipClosePathFigure(path);
            GdipCreateSolidFill(0xFF00_0000 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32, &mut b);
            GdipFillPath(g, b as *mut GpBrush, path);
            GdipDeleteBrush(b as *mut GpBrush);
            GdipDeletePath(path);
            GdipDeleteGraphics(g);
        }
    }

    pub fn well(&self, r: Rc4, c: Rgb) {
        self.fill(r, c);
        let n = (self.f.lh / 4).max(3);
        for (n, deep, top) in [(n / 2, 0.25, false), (n, 0.5, true)] {
            for i in (0..n).rev() {
                let k = 1.0 - i as f32 / n as f32;
                let s = mix(c, [0; 3], deep * k * k * if c[0] > 128 { 0.4 } else { 1.0 });
                if top {
                    self.fill(Rc4 { y: r.y + i, h: 1, ..r }, s);
                } else {
                    self.fill(Rc4 { x: r.x + i, w: 1, ..r }, s);
                    self.fill(Rc4 { x: r.x + r.w - 1 - i, w: 1, ..r }, s);
                }
            }
        }
    }

    pub fn pill(&self, r: Rc4, c: Rgb) {
        self.round(r, self.f.lh / 2, c);
    }

    pub fn tick(&self, r: Rc4, on: bool, hot: bool, under: Rgb) {
        let c = self.c;
        let d = r.h / 2;
        self.round(r, d, if on { c.accent } else if hot { c.text } else { c.dim });
        if !on {
            let g = (r.h / 10).max(1);
            self.round(Rc4 { x: r.x + g, y: r.y + g, w: r.w - 2 * g, h: r.h - 2 * g }, d - g, under);
        }
    }

    pub fn with_font(&self, f: &Font, draw: impl FnOnce(&Painter)) {
        unsafe {
            let old = SelectObject(self.dc, f.h.into());
            draw(&Painter { dc: self.dc, f, c: self.c });
            SelectObject(self.dc, old);
        }
    }

    pub fn text_center(&self, r: Rc4, s: &str, c: Rgb) {
        let w = self.width(s);
        if w > r.w {
            self.text(r, s, c);
        } else {
            self.text_cut(Rc4 { x: r.x + (r.w - w) / 2, w: w + self.f.cw, ..r }, s, c);
        }
    }

    pub fn glyph(&self, r: Rc4, s: &str, c: Rgb, small: bool) {
        unsafe {
            let old = SelectObject(self.dc, if small { self.f.icon_small } else { self.f.icon }.into());
            SetTextColor(self.dc, cref(c));
            let mut w: Vec<u16> = s.encode_utf16().collect();
            DrawTextW(self.dc, &mut w, &mut rect(r), DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_CENTER | DT_NOCLIP);
            SelectObject(self.dc, old);
        }
    }

    pub fn icon(&self, r: Rc4, i: &Icon) {
        let r = match i.1 {
            Some(l) if l.abs_diff(luma(self.c.bg)) < 45 => {
                self.round(r, r.w, if l < 128 { [0xE6; 3] } else { [0x30; 3] });
                let d = r.w / 8;
                Rc4 { x: r.x + d, y: r.y + d, w: r.w - 2 * d, h: r.h - 2 * d }
            }
            _ => r,
        };
        unsafe {
            let mut g = std::ptr::null_mut();
            GdipCreateFromHDC(self.dc, &mut g);
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            GdipDrawImageRectI(g, i.0 as *mut GpImage, r.x, r.y, r.w, r.h);
            GdipDeleteGraphics(g);
        }
    }
}

pub fn paint(hwnd: HWND, f: &Font, c: Colors, draw: impl FnOnce(&Painter, Rc4)) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut r = RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut r);
        if r.right > 0 && r.bottom > 0 {
            let mem = CreateCompatibleDC(Some(dc));
            let bmp = CreateCompatibleBitmap(dc, r.right, r.bottom);
            let ob = SelectObject(mem, bmp.into());
            let of = SelectObject(mem, f.h.into());
            let p = Painter { dc: mem, f, c };
            let all = Rc4 { x: 0, y: 0, w: r.right, h: r.bottom };
            p.fill(all, c.bg);
            SetBkMode(mem, TRANSPARENT);
            draw(&p, all);
            let _ = BitBlt(dc, 0, 0, r.right, r.bottom, Some(mem), 0, 0, SRCCOPY);
            SelectObject(mem, of);
            SelectObject(mem, ob);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
        }
        let _ = EndPaint(hwnd, &ps);
    }
}
