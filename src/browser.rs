use crate::ui::wide;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

const NAME: &str = "Kanso";
const DOC: &str = "KansoHTML";
const PAGE: &str = "ms-settings:defaultapps?registeredAppUser=";

fn read(path: &str) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = size_of_val(&b) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(path), PCWSTR::null(), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut _), Some(&mut n)) };
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&b[..n as usize / 2]).trim_end_matches('\0').into())
}

fn write(path: &str, name: &str, value: &str) -> bool {
    let v = wide(value);
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(path), &HSTRING::from(name), REG_SZ.0, Some(v.as_ptr() as *const _), v.len() as u32 * 2) == ERROR_SUCCESS }
}

fn open_command() -> String {
    format!("Software\\Classes\\{DOC}\\shell\\open\\command")
}

fn values(exe: &str) -> Vec<(String, &'static str, String)> {
    let doc = format!("Software\\Classes\\{DOC}");
    let app = format!("Software\\Clients\\StartMenuInternet\\{NAME}");
    let cap = format!("{app}\\Capabilities");
    let icon = format!("{exe},0");
    let mut v = vec![
        (doc.clone(), "", format!("{NAME} Document")),
        (doc.clone(), "URL Protocol", String::new()),
        (format!("{doc}\\DefaultIcon"), "", icon.clone()),
        (app.clone(), "", NAME.into()),
        (format!("{app}\\DefaultIcon"), "", icon.clone()),
        (format!("{app}\\shell\\open\\command"), "", format!("\"{exe}\"")),
        (cap.clone(), "ApplicationName", NAME.into()),
        (cap.clone(), "ApplicationDescription", "A small, keyboard-friendly browser".into()),
        (cap.clone(), "ApplicationIcon", icon),
        ("Software\\RegisteredApplications".into(), NAME, cap.clone()),
    ];
    for s in ["http", "https"] {
        v.push((format!("{cap}\\URLAssociations"), s, DOC.into()));
    }
    for s in [".htm", ".html"] {
        v.push((format!("{cap}\\FileAssociations"), s, DOC.into()));
    }
    v.push((open_command(), "", format!("\"{exe}\" \"%1\"")));
    v
}

fn register() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let ok = values(&exe.to_string_lossy()).iter().all(|(p, n, v)| write(p, n, v));
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    ok
}

pub fn follow_exe() {
    let Ok(exe) = std::env::current_exe() else { return };
    if read(&open_command()).is_some_and(|c| c != format!("\"{}\" \"%1\"", exe.display())) {
        register();
    }
}

pub fn is_default() -> bool {
    ["http", "https"].iter().all(|s| {
        let mut b = [0u16; 256];
        let mut n = b.len() as u32;
        let r = unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_PROGID, &HSTRING::from(*s), PCWSTR::null(), Some(PWSTR(b.as_mut_ptr())), &mut n) };
        r.is_ok() && String::from_utf16_lossy(&b[..(n as usize).min(b.len())]).trim_end_matches('\0') == DOC
    })
}

pub fn choose() -> bool {
    if !register() {
        return false;
    }
    let page = HSTRING::from(format!("{PAGE}{NAME}"));
    unsafe { ShellExecuteW(None, w!("open"), &page, None, None, SW_SHOWNORMAL).0 as isize > 32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_links_with_this_program() {
        let v = values(r"C:\My apps\kanso.exe");
        let open = v.iter().find(|x| x.0 == open_command()).unwrap();
        assert_eq!(open.2, r#""C:\My apps\kanso.exe" "%1""#);
        assert!(["http", "https", ".htm", ".html"].iter().all(|s| v.iter().any(|x| x.1 == *s && x.2 == DOC)));
        assert!(v.iter().all(|x| x.0.starts_with("Software\\")));
    }
}
