use crate::search::host;
use crate::ui::Icon;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::Urlmon::URLDownloadToFileW;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::HSTRING;

const RETRY: Duration = Duration::from_secs(7 * 24 * 3600);

static DONE: Mutex<Vec<String>> = Mutex::new(vec![]);

fn key(url: &str) -> Option<String> {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return None;
    }
    let h = host(url).to_ascii_lowercase().replace(':', "_");
    (!h.is_empty() && !h.starts_with('.') && h.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))).then_some(h)
}

pub struct Icons {
    dir: PathBuf,
    map: HashMap<String, Option<Rc<Icon>>>,
}

impl Icons {
    pub fn new(dir: PathBuf) -> Self {
        Icons { dir, map: HashMap::new() }
    }

    pub fn get(&self, url: &str) -> Option<&Icon> {
        self.map.get(&key(url)?)?.as_deref()
    }

    pub fn shared<'a>(&self, urls: impl Iterator<Item = &'a str>) -> HashMap<String, Rc<Icon>> {
        urls.filter_map(|u| Some((u.to_string(), self.map.get(&key(u)?)?.clone()?))).collect()
    }

    fn file(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{key}.img"))
    }

    pub fn want<'a>(&mut self, urls: impl Iterator<Item = &'a str>, hwnd: HWND, msg: u32) {
        let mut list = VecDeque::new();
        for u in urls {
            let Some(k) = key(u).filter(|k| !self.map.contains_key(k)) else { continue };
            let f = self.file(&k);
            let icon = std::fs::read(&f).ok().and_then(|b| Icon::from_bytes(&b)).map(Rc::new);
            let tried = std::fs::metadata(&f).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < RETRY));
            if icon.is_none() && !tried {
                let scheme = u.split(':').next().unwrap_or("https");
                list.push_back((k.clone(), format!("{scheme}://{}/", host(u)), f));
            }
            self.map.insert(k, icon);
        }
        if list.is_empty() || std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        let (n, list, h) = (list.len().min(4), Arc::new(Mutex::new(list)), hwnd.0 as usize);
        for _ in 0..n {
            let list = list.clone();
            std::thread::spawn(move || {
                while let Some((k, base, file)) = list.lock().ok().and_then(|mut l| l.pop_front()) {
                    let _ = std::fs::write(&file, fetch(&base, &file).unwrap_or_default());
                    if let Ok(mut d) = DONE.lock() {
                        d.push(k);
                    }
                    unsafe {
                        let _ = PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0));
                    }
                }
            });
        }
    }

    pub fn collect(&mut self) {
        for k in DONE.lock().map(|mut d| std::mem::take(&mut *d)).unwrap_or_default() {
            if self.map.get(&k).is_none_or(|i| i.is_none()) {
                let icon = std::fs::read(self.file(&k)).ok().and_then(|b| Icon::from_bytes(&b)).map(Rc::new);
                self.map.insert(k, icon);
            }
        }
    }

    pub fn put(&mut self, url: &str, png: &[u8]) {
        let (Some(k), Some(icon)) = (key(url), Icon::from_bytes(png)) else { return };
        let f = self.file(&k);
        if std::fs::read(&f).ok().as_deref() != Some(png) {
            let _ = std::fs::create_dir_all(&self.dir);
            let _ = std::fs::write(&f, png);
        }
        self.map.insert(k, Some(Rc::new(icon)));
    }
}

fn download(url: &str, to: &Path) -> Option<Vec<u8>> {
    let r = unsafe { URLDownloadToFileW(None, &HSTRING::from(url), &HSTRING::from(to), 0, None) };
    let small = std::fs::metadata(to).is_ok_and(|m| m.len() < 4 << 20);
    let b = if r.is_ok() && small { std::fs::read(to).ok() } else { None };
    let _ = std::fs::remove_file(to);
    b.filter(|b| !b.is_empty())
}

fn fetch(base: &str, file: &Path) -> Option<Vec<u8>> {
    let tmp = file.with_extension("tmp");
    let page = download(base, &tmp).unwrap_or_default();
    let mut list = links(&String::from_utf8_lossy(&page), base);
    list.push(format!("{base}favicon.ico"));
    list.iter().take(5).filter_map(|u| download(u, &tmp)).map(best).find(|b| Icon::from_bytes(b).is_some())
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let i = low.match_indices(name).map(|m| m.0).find(|&i| {
        low[..i].ends_with(|c: char| c.is_ascii_whitespace() || c == '"' || c == '\'') && low[i + name.len()..].trim_start().starts_with('=')
    })?;
    let v = tag[i + name.len()..].trim_start().strip_prefix('=')?.trim_start();
    let v = match v.chars().next()? {
        q @ ('"' | '\'') => v[1..].split(q).next()?,
        _ => v.split(|c: char| c.is_ascii_whitespace() || c == '>').next()?,
    };
    Some(crate::books::unescape(v.trim()))
}

fn links(html: &str, base: &str) -> Vec<String> {
    let low = html.to_ascii_lowercase();
    let mut v: Vec<(i32, String)> = vec![];
    for (i, _) in low.match_indices("<link") {
        let Some(end) = low[i..].find('>') else { break };
        let tag = &html[i..i + end];
        let rel = attr(tag, "rel").unwrap_or_default().to_ascii_lowercase();
        let touch = rel.starts_with("apple-touch-icon");
        let Some(href) = attr(tag, "href").filter(|_| touch || rel.split_ascii_whitespace().any(|r| r == "icon")) else { continue };
        if attr(tag, "type").is_some_and(|t| t.contains("svg")) || href.split(['?', '#']).next().is_some_and(|p| p.ends_with(".svg")) {
            continue;
        }
        let url = if href.starts_with("https://") || href.starts_with("http://") {
            href
        } else if let Some(r) = href.strip_prefix("//") {
            format!("{}://{r}", base.split(':').next().unwrap_or("https"))
        } else if href.split('/').next().is_some_and(|p| p.contains(':')) {
            continue;
        } else {
            format!("{base}{}", href.trim_start_matches("./").trim_start_matches('/'))
        };
        let size = attr(tag, "sizes").and_then(|s| s.split(['x', 'X', ' ']).next()?.parse().ok());
        let size: i32 = size.unwrap_or(if touch { 180 } else { 32 });
        v.push((if size < 32 { 1000 - size } else { size.min(900) }, url));
    }
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

fn best(b: Vec<u8>) -> Vec<u8> {
    if !b.starts_with(&[0, 0, 1, 0]) || b.len() < 6 {
        return b;
    }
    let n = u16::from_le_bytes([b[4], b[5]]) as usize;
    let num = |e: &[u8], i: usize| u32::from_le_bytes([e[i], e[i + 1], e[i + 2], e[i + 3]]) as usize;
    let pick = b[6..].chunks_exact(16).take(n).min_by_key(|e| {
        let w = if e[0] == 0 { 256 } else { e[0] as i32 };
        (if w < 32 { 1000 - w } else { w }, u16::MAX - u16::from_le_bytes([e[6], e[7]]))
    });
    let Some((e, data)) = pick.and_then(|e| Some((e, b.get(num(e, 12)..num(e, 12).checked_add(num(e, 8))?)?))) else { return b };
    if data.starts_with(b"\x89PNG") {
        return data.to_vec();
    }
    [&[0, 0, 1, 0, 1, 0], &e[..12], &22u32.to_le_bytes(), data].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_icon_links() {
        let h = r#"<head><LINK REL="shortcut icon" href='/f.ico' sizes="16x16"><link rel=icon type="image/svg+xml" href="/a.svg">
            <link data-href="x" href="//cdn.test/i.png?a=1&amp;b=2" sizes="48x48" rel="icon"><link rel="apple-touch-icon" href="./t.png">
            <link rel="mask-icon" href="/m.png"><link rel="icon" href="data:image/png;base64,AA"><link rel="stylesheet" href="/s.css">
            <link rel=icon href=file:///c:/x.png><link rel="icon" href="q.png"><link rel="icon" href="/途中"#;
        let want = ["https://a.test/q.png", "https://cdn.test/i.png?a=1&b=2", "https://a.test/t.png", "https://a.test/f.ico"];
        assert_eq!(links(h, "https://a.test/"), want);
    }

    #[test]
    fn names_and_ico() {
        assert_eq!(key("https://A.test:80/x"), Some("a.test_80".into()));
        assert!(key("chrome-extension://abc/").is_none() && key("https://../x").is_none() && key("https://a\\b/").is_none());
        let e = |w: u8, len: u8, at: u8| [w, w, 0, 0, 1, 0, 32, 0, len, 0, 0, 0, at, 0, 0, 0];
        let ico = [&[0, 0, 1, 0, 2, 0][..], &e(16, 2, 38), &e(48, 6, 40), b"xx", b"\x89PNG12"].concat();
        assert_eq!(best(ico), b"\x89PNG12");
        let ico = [&[0, 0, 1, 0, 2, 0][..], &e(32, 2, 38), &e(48, 6, 40), b"xx", b"\x89PNG12"].concat();
        assert_eq!(best(ico), [&[0, 0, 1, 0, 1, 0][..], &e(32, 2, 22), b"xx"].concat());
        let broken = [&[0, 0, 1, 0, 9, 0][..], &e(32, 200, 250)].concat();
        assert_eq!(best(broken.clone()), broken);
    }
}
