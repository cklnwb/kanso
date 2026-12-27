use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Added {
    pub id: String,
    pub name: String,
    pub dir: PathBuf,
    #[serde(default)]
    pub pin: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub from: &'static str,
    pub dir: PathBuf,
    version: Vec<u32>,
}

fn json(p: &Path) -> Option<Value> {
    let s = std::fs::read_to_string(p).ok()?;
    serde_json::from_str(s.trim_start_matches('\u{feff}')).ok()
}

pub fn manifest(dir: &Path) -> Option<Value> {
    json(&dir.join("manifest.json")).filter(|m| m["manifest_version"].is_number())
}

pub fn name(dir: &Path, m: &Value) -> String {
    let raw = m["name"].as_str().unwrap_or(tr!("Unnamed extension", "名前のない拡張機能", "未命名的扩展程序"));
    let Some(key) = raw.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")) else { return raw.into() };
    [["en", "ja", "zh_CN"][crate::lang::now()], m["default_locale"].as_str().unwrap_or("en"), "en"]
        .iter()
        .filter_map(|l| json(&dir.join("_locales").join(l).join("messages.json")))
        .find_map(|j| j.as_object()?.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?.1["message"].as_str().map(String::from))
        .unwrap_or_else(|| key.into())
}

pub fn read_name(dir: &Path) -> Option<String> {
    manifest(dir).map(|m| name(dir, &m))
}

pub fn pages(dir: &Path) -> (Option<String>, Option<String>) {
    let Some(m) = manifest(dir) else { return (None, None) };
    let get = |v: &Value| v.as_str().map(|s| s.trim_start_matches('/').to_string()).filter(|s| !s.is_empty());
    let popup = get(&m["action"]["default_popup"]).or_else(|| get(&m["browser_action"]["default_popup"]));
    let options = get(&m["options_ui"]["page"]).or_else(|| get(&m["options_page"]));
    (popup, options)
}

pub fn icon(dir: &Path) -> Option<Vec<u8>> {
    let m = manifest(dir)?;
    let mut all: Vec<(u32, &str)> = vec![];
    for v in [&m["icons"], &m["action"]["default_icon"], &m["browser_action"]["default_icon"]] {
        match v {
            Value::String(s) => all.push((1, s)),
            Value::Object(o) => all.extend(o.iter().filter_map(|(k, v)| Some((k.parse().ok()?, v.as_str()?)))),
            _ => {}
        }
    }
    all.sort();
    let (_, f) = all.iter().find(|i| i.0 >= 32).or(all.last())?;
    let f = f.trim_start_matches('/');
    let inside = Path::new(f).components().all(|c| matches!(c, std::path::Component::Normal(_)));
    inside.then(|| std::fs::read(dir.join(f)).ok())?
}

fn dirs(p: &Path) -> Vec<PathBuf> {
    let list = std::fs::read_dir(p).into_iter().flatten().flatten();
    list.filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

pub fn is_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

pub fn discover(local: &Path) -> Vec<Found> {
    const HIDDEN: &str = "jmjflgjpcpepeafmmgdpfkogkghcpiha";
    let mut v: Vec<Found> = vec![];
    for (from, sub) in [("Chrome", "Google/Chrome/User Data"), ("Edge", "Microsoft/Edge/User Data")] {
        for e in dirs(&local.join(sub)).iter().flat_map(|p| dirs(&p.join("Extensions"))) {
            let id = e.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if !is_id(&id) || id == HIDDEN {
                continue;
            }
            for dir in dirs(&e) {
                let Some(m) = manifest(&dir).filter(|m| m["theme"].is_null() && m["app"].is_null()) else { continue };
                let version = m["version"].as_str().unwrap_or("").split('.').map(|n| n.parse().unwrap_or(0)).collect();
                let f = Found { id: id.clone(), name: name(&dir, &m), from, dir, version };
                match v.iter_mut().find(|o| o.id == id) {
                    Some(o) if o.version < f.version => *o = f,
                    Some(_) => {}
                    None => v.push(f),
                }
            }
        }
    }
    v.sort_by_key(|f| f.name.to_lowercase());
    v
}

pub fn copy_in(src: &Path, root: &Path, key: &str) -> std::io::Result<PathBuf> {
    let to = root.join(key);
    if to.exists() {
        std::fs::remove_dir_all(&to)?;
    }
    copy_dir(src, &to, true).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&to);
    })?;
    Ok(to)
}

fn copy_dir(src: &Path, to: &Path, top: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let t = e.file_type()?;
        if t.is_dir() {
            if !(top && e.file_name() == "_metadata") {
                copy_dir(&e.path(), &to.join(e.file_name()), false)?;
            }
        } else if t.is_file() {
            std::fs::copy(e.path(), to.join(e.file_name()))?;
        }
    }
    Ok(())
}

pub fn delete_copy(dir: &Path, root: &Path) {
    let plain = dir.file_name().is_some_and(|n| n.to_string_lossy().bytes().all(|b| b.is_ascii_alphanumeric()));
    if plain && dir.parent() == Some(root) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn finds_copies_and_deletes() {
        let d = std::env::temp_dir().join(format!("kanso-test-ext-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let id = "a".repeat(32);
        for v in ["1.9.0", "1.10.0"] {
            let e = d.join("Microsoft/Edge/User Data/Default/Extensions").join(&id).join(v);
            fs::create_dir_all(e.join("_locales/en")).unwrap();
            fs::create_dir_all(e.join("_metadata")).unwrap();
            fs::write(e.join("_metadata/x"), "x").unwrap();
            let m = format!(r#"{{"manifest_version":3,"name":"__MSG_appName__","version":"{v}","default_locale":"en","action":{{"default_popup":"/p.html"}}}}"#);
            fs::write(e.join("manifest.json"), m).unwrap();
            fs::write(e.join("_locales/en/messages.json"), r#"{"appname":{"message":"試験"}}"#).unwrap();
        }
        let f = discover(&d);
        assert_eq!((f.len(), f[0].name.as_str(), f[0].from), (1, "試験", "Edge"));
        assert!(f[0].dir.ends_with("1.10.0"));
        let root = d.join("root");
        let to = copy_in(&f[0].dir, &root, &id).unwrap();
        assert!(to.join("_locales/en/messages.json").exists() && !to.join("_metadata").exists());
        assert_eq!(pages(&to), (Some("p.html".into()), None));
        delete_copy(&f[0].dir, &root);
        delete_copy(&root.join(".."), &root);
        assert!(f[0].dir.exists() && root.exists());
        delete_copy(&to, &root);
        assert!(!to.exists());
        let _ = fs::remove_dir_all(&d);
    }
}
