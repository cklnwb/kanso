use crate::store::write_safely;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::*;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Login {
    pub site: String,
    pub user: String,
    pub pass: String,
}

pub fn origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let port = match scheme.as_str() {
        "https" => ":443",
        "http" => ":80",
        _ => return None,
    };
    let host = rest.split(['/', '?', '#', '\\']).next()?.rsplit('@').next()?.to_ascii_lowercase();
    let host = host.strip_suffix(port).unwrap_or(&host);
    (!host.is_empty()).then(|| format!("{scheme}://{host}"))
}

pub fn site(url: &str) -> Option<String> {
    let o = origin(url)?;
    Some(o.replacen("://www.", "://", 1))
}

fn path(dir: &Path) -> PathBuf {
    dir.join("passwords.dat")
}

fn crypt(data: &[u8], lock: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let r = if lock {
            CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
        };
        r.ok()?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Some(v)
    }
}

pub fn load(dir: &Path) -> Option<Vec<Login>> {
    match std::fs::read(path(dir)) {
        Ok(b) => serde_json::from_slice(&crypt(&b, false)?).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(vec![]),
        Err(_) => None,
    }
}

pub fn save(dir: &Path, v: &[Login]) -> bool {
    serde_json::to_vec(v).ok().and_then(|b| crypt(&b, true)).is_some_and(|b| write_safely(&path(dir), &b).is_ok())
}

pub fn clear(dir: &Path) -> bool {
    match std::fs::remove_file(path(dir)) {
        Ok(()) => true,
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

pub fn merge(old: &mut Vec<Login>, new: Vec<Login>) -> (usize, usize) {
    let (mut added, mut updated) = (0, 0);
    for n in new {
        match old.iter_mut().find(|o| o.site == n.site && o.user == n.user) {
            Some(o) if o.pass == n.pass => {}
            Some(o) => {
                o.pass = n.pass;
                updated += 1;
            }
            None => {
                old.push(n);
                added += 1;
            }
        }
    }
    (added, updated)
}

fn csv(text: &str) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut it = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            _ if quoted => cell.push(c),
            ',' => row.push(std::mem::take(&mut cell)),
            '\r' if it.peek() == Some(&'\n') => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            _ => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

pub fn parse_csv(text: &str) -> Option<(Vec<Login>, usize)> {
    let rows = csv(text);
    let head: Vec<String> = rows.first()?.iter().map(|h| h.trim().to_lowercase()).collect();
    let find = |names: &[&str]| head.iter().position(|h| names.contains(&h.as_str()));
    let url = find(&["url", "login_uri", "website"])?;
    let user = find(&["username", "login_username"])?;
    let pass = find(&["password", "login_password"])?;
    let (mut v, mut skipped) = (vec![], 0);
    for r in rows[1..].iter().filter(|r| r.iter().any(|c| !c.is_empty())) {
        let get = |i: usize| r.get(i).cloned().unwrap_or_default();
        match (site(&get(url)), get(pass)) {
            (Some(site), pass) if !pass.is_empty() => v.push(Login { site, user: get(user), pass }),
            _ => skipped += 1,
        }
    }
    Some((v, skipped))
}

pub fn fill_script(origin: &str, l: &Login) -> String {
    let js = |s: &str| serde_json::to_string(s).unwrap_or_default();
    format!(
        "(()=>{{if(location.origin!=={o})return 0;\
const vis=e=>{{const r=e.getBoundingClientRect();return r.width>1&&r.height>1&&!e.disabled&&!e.readOnly&&(!e.checkVisibility||e.checkVisibility({{visibilityProperty:true}}))}};\
const set=(e,v)=>{{e.focus();Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,v);\
e.dispatchEvent(new Event('input',{{bubbles:true}}));e.dispatchEvent(new Event('change',{{bubbles:true}}))}};\
const a=[...document.querySelectorAll('input')].filter(vis),t=e=>/^(text|email|tel)$/.test(e.type);\
const p=a.find(e=>e.type==='password'&&e.autocomplete!=='new-password');\
const u=p?a.slice(0,a.indexOf(p)).reverse().find(e=>t(e)&&e.form===p.form)\
:a.find(e=>t(e)&&(e.type==='email'||/username|email/.test(e.autocomplete)||/user|login|mail|identifier/i.test(e.name+' '+e.id)));\
if(u&&{u})set(u,{u});if(p){{set(p,{p});return 2}}return u?1:0}})()",
        o = js(origin), u = js(&l.user), p = js(&l.pass)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_are_strict() {
        assert_eq!(site("https://www.Example.com:443/login?x=1").as_deref(), Some("https://example.com"));
        assert_ne!(site("http://example.com/"), site("https://example.com/"));
        assert_ne!(site("https://example.com.evil.test/"), site("https://example.com/"));
        assert_eq!(site("https://example.com@evil.test/").as_deref(), Some("https://evil.test"));
        assert_ne!(site("https://a.example.com/"), site("https://example.com/"));
        assert_eq!(site("android://x@com.app/"), None);
    }

    #[test]
    fn reads_exported_csv() {
        let t = "\u{feff}name,url,username,password,note\r\nA,https://a.test/login,me,\"p,\"\"1\"\"\nx\",\r\nB,android://k@app/,me,x,\r\nC,https://c.test/,,,\r\n";
        let (v, skipped) = parse_csv(t).unwrap();
        assert_eq!((v.len(), skipped), (1, 2));
        assert!(v[0].site == "https://a.test" && v[0].user == "me" && v[0].pass == "p,\"1\"\nx");
        let ff = "\"url\",\"username\",\"password\",\"httpRealm\"\n\"https://f.test\",\"u\",\"p\",\n";
        assert_eq!(parse_csv(ff).unwrap().0.len(), 1);
        assert!(parse_csv("a,b,c\n1,2,3\n").is_none());
        assert!(parse_csv("").is_none());
    }

    #[test]
    fn stored_encrypted_and_merged() {
        let d = std::env::temp_dir().join(format!("kanso-test-vault-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let l = |u: &str, p: &str| Login { site: "https://a.test".into(), user: u.into(), pass: p.into() };
        let mut v = load(&d).unwrap();
        assert_eq!(merge(&mut v, vec![l("a", "dummy-one"), l("b", "x")]), (2, 0));
        assert_eq!(merge(&mut v, vec![l("a", "dummy-two"), l("b", "x")]), (0, 1));
        assert!(save(&d, &v));
        let raw = std::fs::read(path(&d)).unwrap();
        assert!(!raw.windows(5).any(|w| w == b"dummy"));
        assert!(load(&d).unwrap() == v);
        std::fs::write(path(&d), b"broken").unwrap();
        assert!(load(&d).is_none());
        assert!(clear(&d) && load(&d).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
