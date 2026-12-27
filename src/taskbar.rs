use crate::app::profile_color;
use crate::store::Profile;
use crate::ui::wide;
use std::ptr::null_mut;
use std::result::Result::Ok;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PSCoerceToCanonicalValue, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

pub fn separate(hwnd: HWND, p: &Profile) -> Result<()> {
    if p.id.is_empty() {
        return Ok(());
    }
    let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
    unsafe {
        let s: IPropertyStore = SHGetPropertyStoreForWindow(hwnd)?;
        for (k, v) in [
            (PKEY_AppUserModel_RelaunchCommand, format!("\"{exe}\" --profile {}", p.id)),
            (PKEY_AppUserModel_RelaunchDisplayNameResource, trf!("Kanso ({})", "Kanso（{}）", "Kanso（{}）", p.name)),
            (PKEY_AppUserModel_RelaunchIconResource, format!("{exe},0")),
            (PKEY_AppUserModel_ID, format!("Kanso.{}", p.id)),
        ] {
            let mut v = PROPVARIANT::from(v.as_str());
            PSCoerceToCanonicalValue(&k, &mut v)?;
            s.SetValue(&k, &v)?;
        }
        s.Commit()
    }
}

pub fn release(hwnd: HWND) {
    unsafe {
        let Ok(s) = SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd) else { return };
        for k in [
            PKEY_AppUserModel_RelaunchCommand, PKEY_AppUserModel_RelaunchDisplayNameResource,
            PKEY_AppUserModel_RelaunchIconResource, PKEY_AppUserModel_ID,
        ] {
            let _ = s.SetValue(&k, &PROPVARIANT::default());
        }
    }
}

pub fn mark(hwnd: HWND, p: &Profile) -> Result<()> {
    unsafe {
        let t: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        t.HrInit()?;
        let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd).max(96));
        let Some(i) = badge(&short(&p.name), profile_color(p), size) else { return Ok(()) };
        let about = wide(&trf!("Profile {}", "プロファイル {}", "用户配置 {}", p.name));
        let r = t.SetOverlayIcon(hwnd, i, PCWSTR(about.as_ptr()));
        let _ = DestroyIcon(i);
        r
    }
}

fn short(name: &str) -> String {
    let n = if name.is_ascii() && name.len() <= 2 { 2 } else { 1 };
    name.chars().take(n).collect()
}

fn badge(text: &str, c: [u8; 3], size: i32) -> Option<HICON> {
    const ARGB: i32 = 0x26200A;
    let s = size as f32;
    let (mut b, mut g, mut path, mut family) = (null_mut(), null_mut(), null_mut(), null_mut());
    let (mut fill, mut white, mut fit) = (null_mut(), null_mut(), null_mut());
    let mut icon = HICON::default();
    unsafe {
        if GdipCreateBitmapFromScan0(size, size, 0, ARGB, None, &mut b) != Status(0) {
            return None;
        }
        GdipGetImageGraphicsContext(b as *mut GpImage, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipCreateSolidFill(0xFF00_0000 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32, &mut fill);
        GdipFillEllipse(g, fill as *mut GpBrush, 0.0, 0.0, s - 0.5, s - 0.5);
        GdipDeleteBrush(fill as *mut GpBrush);
        if GdipCreateFontFamilyFromName(w!("Yu Gothic UI"), null_mut(), &mut family) == Status(0) {
            GdipCreatePath(FillModeWinding, &mut path);
            let (t, at) = (wide(text), RectF::default());
            GdipAddPathString(path, PCWSTR(t.as_ptr()), -1, family, FontStyleBold.0, 100.0, &at, std::ptr::null());
            let mut r = RectF::default();
            GdipGetPathWorldBounds(path, &mut r, std::ptr::null(), std::ptr::null());
            if r.Width > 0.0 && r.Height > 0.0 {
                let k = (s * 0.62 / r.Height).min(s * 0.74 / r.Width);
                let mid = (s - 0.5) / 2.0;
                GdipCreateMatrix2(k, 0.0, 0.0, k, mid - k * (r.X + r.Width / 2.0), mid - k * (r.Y + r.Height / 2.0), &mut fit);
                GdipTransformPath(path, fit);
                GdipDeleteMatrix(fit);
                GdipCreateSolidFill(0xFFFF_FFFF, &mut white);
                GdipFillPath(g, white as *mut GpBrush, path);
                GdipDeleteBrush(white as *mut GpBrush);
            }
            GdipDeletePath(path);
            GdipDeleteFontFamily(family);
        }
        GdipDeleteGraphics(g);
        let ok = GdipCreateHICONFromBitmap(b, &mut icon) == Status(0);
        GdipDisposeImage(b as *mut GpImage);
        ok.then_some(icon)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_names() {
        assert_eq!(["1", "10", "100", "仕事", "ab", ""].map(short), ["1", "10", "1", "仕", "ab", ""]);
    }

    #[test]
    fn badge_is_made() {
        crate::ui::start_gdiplus();
        for t in ["1", "10", "仕", ""] {
            let i = badge(t, [0x4F, 0x7F, 0xA8], 16).unwrap();
            unsafe { DestroyIcon(i).unwrap() };
        }
    }
}
