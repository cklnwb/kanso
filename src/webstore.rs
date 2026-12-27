use serde_json::Value;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use webview2_com::Microsoft::Web::WebView2::Win32::GetAvailableCoreWebView2BrowserVersionString;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Security::Cryptography::{
    BCRYPT_SHA256_ALG_HANDLE, BCryptHash, CRYPT_STRING, CRYPT_STRING_BASE64, CRYPT_STRING_NOCRLF, CryptBinaryToStringA,
};
use windows::Win32::System::Com::Urlmon::URLDownloadToFileW;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{HSTRING, PCWSTR, PSTR};

pub const HOME: &str = "https://chromewebstore.google.com/";
pub const AD_BLOCK: &str = "ddkjiahejlhfcafbddmgiahcphecmpfh";
const AD_BLOCK_EDGE: &str = "cimighlppcgcoapaliogpjjdehbnofhn";
const MAX: u64 = 500 << 20;

pub fn is_ad_block(id: &str) -> bool {
    [AD_BLOCK, AD_BLOCK_EDGE].contains(&id)
}

pub struct Fetched {
    pub dir: PathBuf,
    pub name: String,
    pub can: Vec<String>,
}

pub static DONE: Mutex<Option<Result<Fetched, String>>> = Mutex::new(None);

pub fn id_of(url: &str) -> Option<&str> {
    let path = url.strip_prefix(HOME)?.split(['?', '#']).next()?;
    let mut p = path.trim_end_matches('/').split('/');
    if p.next() != Some("detail") {
        return None;
    }
    p.next_back().filter(|s| crate::ext::is_id(s))
}

pub fn fetch(id: String, root: PathBuf, key: String, hwnd: HWND, msg: u32) {
    let h = hwnd.0 as usize;
    std::thread::spawn(move || {
        let r = get(&id, &root, &key);
        if let Ok(mut d) = DONE.lock() {
            *d = Some(r);
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0));
        }
    });
}

fn get(id: &str, root: &Path, key: &str) -> Result<Fetched, String> {
    let ver = crate::web::take(|p| unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), p) });
    let ver = ver.split(' ').next().filter(|v| !v.is_empty()).unwrap_or("140.0.0.0");
    let url = format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion={ver}&acceptformat=crx3&x=id%3D{id}%26installsource%3Dondemand%26uc"
    );
    std::fs::create_dir_all(root).map_err(|_| tr!("Could not create the folder", "保存先を作れません", "无法创建保存位置"))?;
    let file = root.join(format!("{key}.crx"));
    let got = unsafe { URLDownloadToFileW(None, &HSTRING::from(url), &HSTRING::from(file.as_path()), 0, None) };
    let data = std::fs::read(&file);
    let _ = std::fs::remove_file(&file);
    let data = got.ok().and(data.ok()).filter(|d| !d.is_empty()).ok_or(tr!("Could not download it. It may no longer be available, or there is no connection", "ダウンロードできませんでした。配布が終わっているか、通信できていません", "无法获取。可能已停止提供，或网络无法连接"))?;
    let dir = root.join(key);
    unpack(&data, id, &dir).inspect_err(|_| crate::ext::delete_copy(&dir, root))
}

pub fn sha256(b: &[u8]) -> [u8; 32] {
    let mut out = [0; 32];
    let _ = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut out) };
    out
}

fn base64(b: &[u8]) -> String {
    let mut buf = vec![0u8; b.len() * 4 / 3 + 8];
    let mut n = buf.len() as u32;
    let ok = unsafe { CryptBinaryToStringA(b, CRYPT_STRING(CRYPT_STRING_BASE64.0 | CRYPT_STRING_NOCRLF), Some(PSTR(buf.as_mut_ptr())), &mut n) };
    if !ok.as_bool() {
        return String::new();
    }
    buf.truncate(n as usize);
    String::from_utf8(buf).unwrap_or_default()
}

fn key_id(key: &[u8]) -> String {
    sha256(key)[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect()
}

fn fields(mut b: &[u8]) -> Vec<(u64, &[u8])> {
    fn num(b: &mut &[u8]) -> Option<u64> {
        let mut v = 0u64;
        for i in 0..10 {
            let (&x, rest) = b.split_first()?;
            *b = rest;
            v |= ((x & 0x7F) as u64) << (7 * i).min(63);
            if x < 0x80 {
                return Some(v);
            }
        }
        None
    }
    let mut out = vec![];
    while let Some(tag) = num(&mut b) {
        match tag & 7 {
            0 => {
                if num(&mut b).is_none() {
                    break;
                }
            }
            2 => {
                let Some((v, rest)) = num(&mut b).and_then(|n| b.split_at_checked(usize::try_from(n).ok()?)) else { break };
                out.push((tag >> 3, v));
                b = rest;
            }
            _ => break,
        }
    }
    out
}

fn split<'a>(crx: &'a [u8], id: &str) -> Option<(&'a [u8], &'a [u8])> {
    let b = crx.strip_prefix(b"Cr24")?;
    let (ver, b) = b.split_at_checked(4)?;
    let (len, b) = b.split_at_checked(4)?;
    let (head, zip) = b.split_at_checked(u32::from_le_bytes(len.try_into().ok()?) as usize)?;
    if ver != [3, 0, 0, 0] {
        return None;
    }
    let keys = fields(head).into_iter().filter(|f| matches!(f.0, 2 | 3));
    let key = keys.filter_map(|f| fields(f.1).into_iter().find(|k| k.0 == 1)).map(|k| k.1).find(|k| key_id(k) == id)?;
    Some((key, zip))
}

fn unpack(crx: &[u8], id: &str, dir: &Path) -> Result<Fetched, String> {
    let (key, data) = split(crx, id).ok_or(tr!("The downloaded file is not valid", "届いたファイルが正しくありません", "收到的文件不正确"))?;
    let bad = |_| tr!("Could not unpack the file", "ファイルを広げられませんでした", "无法解压文件").to_string();
    let mut z = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| tr!("The file is damaged", "ファイルが壊れています", "文件已损坏"))?;
    let mut left = MAX;
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|_| tr!("The file is damaged", "ファイルが壊れています", "文件已损坏"))?;
        let name = f.enclosed_name().ok_or(tr!("The contents of the file are not valid", "ファイルの中身が正しくありません", "文件内容不正确"))?;
        if name.starts_with("_metadata") {
            continue;
        }
        let to = dir.join(name);
        if f.is_dir() {
            std::fs::create_dir_all(&to).map_err(bad)?;
            continue;
        }
        if let Some(p) = to.parent() {
            std::fs::create_dir_all(p).map_err(bad)?;
        }
        let mut out = std::fs::File::create(&to).map_err(bad)?;
        let n = std::io::copy(&mut (&mut f).take(left + 1), &mut out).map_err(bad)?;
        left = left.checked_sub(n).ok_or(tr!("Too large to add", "大きすぎるため追加できません", "文件过大，无法添加"))?;
    }
    let mut m = crate::ext::manifest(dir).ok_or(tr!("Could not read manifest.json", "manifest.json を読めません", "无法读取 manifest.json"))?;
    if !m["theme"].is_null() {
        return Err(tr!("Chrome themes are not supported. Choose colors from the Kanso themes", "Chrome 用のテーマには対応していません。色は Kanso のテーマから選べます", "不支持 Chrome 主题。颜色请从 Kanso 的主题中选择").into());
    }
    if !m["app"].is_null() {
        return Err(tr!("Old-style Chrome apps are not supported", "昔の形式のアプリには対応していません", "不支持旧式应用").into());
    }
    m["key"] = base64(key).into();
    let s = serde_json::to_vec_pretty(&m).map_err(|_| tr!("Could not write manifest.json", "manifest.json を書けません", "无法写入 manifest.json"))?;
    std::fs::write(dir.join("manifest.json"), s).map_err(bad)?;
    let name = crate::ext::name(dir, &m);
    Ok(Fetched { dir: dir.into(), name, can: abilities(&m) })
}

fn abilities(m: &Value) -> Vec<String> {
    let list = |v: &Value| -> Vec<String> {
        v.as_array().into_iter().flatten().filter_map(|s| s.as_str()).map(String::from).collect()
    };
    let perms = list(&m["permissions"]);
    let mut hosts: Vec<String> = [list(&m["host_permissions"]), perms.clone()].concat();
    for c in m["content_scripts"].as_array().into_iter().flatten() {
        hosts.extend(list(&c["matches"]));
    }
    hosts.retain(|h| h == "<all_urls>" || h.contains("://"));
    let mut names: Vec<&str> = hosts
        .iter()
        .map(|h| h.split_once("://").map_or("*", |x| x.1.split('/').next().unwrap_or("*")).trim_start_matches("*."))
        .collect();
    names.sort_unstable();
    names.dedup();
    let mut v = vec![];
    if names.contains(&"*") {
        v.push(tr!("Read and change your data on all sites", "すべてのサイトの内容を読み取り、変更する", "读取和更改所有网站的内容").to_string());
    } else if !names.is_empty() {
        let more = if names.len() > 5 { trf!(" and {} more", " ほか {} 件", " 等另外 {} 个", names.len() - 5) } else { String::new() };
        v.push(trf!("Read and change your data on: {}{more}", "次のサイトの内容を読み取り、変更する: {}{more}", "读取和更改以下网站的内容：{}{more}", names[..names.len().min(5)].join(tr!(", ", "、", "、"))));
    }
    for (keys, s) in [
        (&["tabs", "webNavigation", "history", "topSites", "sessions"][..], tr!("Read your browsing history and open pages", "閲覧履歴や、開いているページを読み取る", "读取浏览记录和已打开的页面")),
        (&["cookies"], tr!("Read and change cookies, which keep you signed in", "ログイン状態などを保つ Cookie を読み取り、変更する", "读取和更改用于保持登录等的 Cookie")),
        (&["bookmarks"], tr!("Read and change your bookmarks", "ブックマークを読み取り、変更する", "读取和更改书签")),
        (&["downloads"], tr!("Manage your downloads", "ダウンロードを管理する", "管理下载内容")),
        (&["clipboardRead"], tr!("Read what you copy", "コピーした内容を読み取る", "读取复制的内容")),
        (&["proxy", "debugger"], tr!("Control network requests and pages in detail", "通信やページの動作を細かく制御する", "精细控制网络请求和页面行为")),
        (&["management"], tr!("Manage your other extensions", "ほかの拡張機能を管理する", "管理其他扩展程序")),
        (&["nativeMessaging"], tr!("Communicate with other apps on this PC (does not work in Kanso)", "パソコンのほかのアプリとやり取りする（Kanso では動きません）", "与电脑上的其他应用通信（在 Kanso 中无效）")),
    ] {
        if perms.iter().any(|p| keys.contains(&p.as_str())) {
            v.push(s.into());
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn store_pages() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        for u in [format!("{HOME}detail/x-y/{id}"), format!("{HOME}detail/{id}?hl=ja"), format!("{HOME}detail/x/{id}/#a")] {
            assert_eq!(id_of(&u), Some(id));
        }
        for u in [format!("{HOME}category/{id}"), format!("https://evil.test/detail/{id}"), format!("{HOME}detail/x")] {
            assert_eq!(id_of(&u), None);
        }
    }

    fn crx(key: &[u8], files: &[(&str, &str)]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
        for (n, s) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(s.as_bytes()).unwrap();
        }
        let zip = z.finish().unwrap().into_inner();
        let proof = [&[0x0A, key.len() as u8], key].concat();
        let head = [&[0x12, proof.len() as u8][..], &proof].concat();
        [b"Cr24", &[3, 0, 0, 0][..], &(head.len() as u32).to_le_bytes(), &head, &zip].concat()
    }

    #[test]
    fn unpacks_only_what_was_asked() {
        let d = std::env::temp_dir().join(format!("kanso-test-crx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let id = key_id(b"abc");
        assert_eq!(id, "lkhibglpipabmpokebebeanofnkocccd");
        let m = r#"{"manifest_version":3,"name":"試験","permissions":["cookies"],"content_scripts":[{"matches":["https://*.a.test/*"]}]}"#;
        let ok = crx(b"abc", &[("manifest.json", m), ("js/a.js", "1"), ("_metadata/v.json", "{}")]);
        let f = unpack(&ok, &id, &d.join("a")).unwrap();
        assert_eq!((f.name.as_str(), f.can.len()), ("試験", 2));
        assert!(f.can[0].ends_with(": a.test"));
        assert!(d.join("a/js/a.js").exists() && !d.join("a/_metadata").exists());
        assert_eq!(crate::ext::manifest(&d.join("a")).unwrap()["key"], "YWJj");
        assert!(unpack(&ok, &key_id(b"other"), &d.join("b")).is_err());
        assert!(unpack(&crx(b"abc", &[("../out.js", "1"), ("manifest.json", m)]), &id, &d.join("c")).is_err());
        assert!(!d.join("out.js").exists());
        assert!(unpack(&ok[..40], &id, &d.join("e")).is_err() && unpack(b"", &id, &d.join("f")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
