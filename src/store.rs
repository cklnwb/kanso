use crate::layout::{Node, TabId};
use crate::books::{self, Bookmark};
use crate::search;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_CONFIG: &str = r##"# Kanso settings. Save this file and reopen Kanso to apply changes.

[general]
# Language of the Kanso window: "en", "ja", "zh", or "auto" to follow Windows
language = "auto"
# Search engine. %s is replaced with what you type. An engine chosen in Settings takes priority
search = "https://www.google.com/search?q=%s"
# Tell sites that you prefer dark colors
dark = true
# Offer to save passwords
save_passwords = false
# Warn before opening unencrypted (http) sites
warn_http = true
# Reopen the tabs from last time (they load when you first view them)
restore = true
# Install new versions of Kanso automatically
auto_update = true
# Sites on the new tab page: "none", "history" (often visited) or "bookmarks"
new_tab = "none"
# List keyboard shortcuts on the new tab page
shortcuts = true
# When there are many tabs: "shrink", "scroll" (keep them easy to click), "list" (the rest in a menu) or "float" (show the name under a tab)
tabs = "shrink"

[memory]
# Above this total (MB), unload hidden pages early and ask the visible page to drop what it does not need (0 = never)
limit_mb = 300
# Above this total (MB), return memory that has not been used for a while to Windows while you are idle (0 = never)
target_mb = 100
# Seconds before a hidden tab is suspended (0 = never)
suspend_after_sec = 30
# Minutes before a hidden tab is unloaded (0 = never)
discard_after_min = 15
# Sites that are never suspended or unloaded
keep = ["discord.com", "music.youtube.com", "open.spotify.com"]
# Startup options passed to WebView2
browser_args = "--process-per-site"

[theme]
background = "#121212"
text = "#E4E4E4"
accent = "#8AB4F8"
font = "Yu Gothic UI"
font_size = 10
# Size of menus, lists and the settings window: "large", "medium" or "small"
size = "medium"

# Change keyboard shortcuts. Use "" to remove one.
# The command names are listed in README.md.
[keys]
# two_rows = "Ctrl+B"
"##;

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: String,
    pub search: String,
    #[serde(skip)]
    pub own_search: String,
    pub dark: bool,
    pub save_passwords: bool,
    pub warn_http: bool,
    pub restore: bool,
    pub auto_update: bool,
    pub new_tab: String,
    pub shortcuts: bool,
    pub tabs: String,
}
impl General {
    pub const TABS: [&str; 4] = ["shrink", "scroll", "list", "float"];

    pub fn tabs(&self) -> usize {
        Self::TABS.iter().position(|s| *s == self.tabs).unwrap_or(0)
    }

    pub const NEW_TAB: [&str; 3] = ["none", "history", "bookmarks"];

    pub fn new_tab(&self) -> usize {
        Self::NEW_TAB.iter().position(|s| *s == self.new_tab).unwrap_or(0)
    }
}
impl Default for General {
    fn default() -> Self {
        General {
            language: "auto".into(),
            search: "https://www.google.com/search?q=%s".into(),
            own_search: String::new(),
            dark: true,
            save_passwords: false,
            warn_http: true,
            restore: true,
            auto_update: true,
            new_tab: "none".into(),
            shortcuts: true,
            tabs: "shrink".into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub limit_mb: u64,
    pub target_mb: u64,
    pub suspend_after_sec: u64,
    pub discard_after_min: u64,
    pub keep: Vec<String>,
    pub browser_args: String,
}
impl Default for Memory {
    fn default() -> Self {
        Memory {
            limit_mb: 300,
            target_mb: 100,
            suspend_after_sec: 30,
            discard_after_min: 15,
            keep: ["discord.com", "music.youtube.com", "open.spotify.com"].map(String::from).to_vec(),
            browser_args: "--process-per-site".into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub background: String,
    pub text: String,
    pub accent: String,
    pub font: String,
    pub font_size: f32,
    pub size: String,
}

impl Theme {
    pub const SIZES: [&str; 3] = ["large", "medium", "small"];

    pub fn size(&self) -> usize {
        Self::SIZES.iter().position(|s| *s == self.size).unwrap_or(1)
    }
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            background: "#121212".into(),
            text: "#E4E4E4".into(),
            accent: "#8AB4F8".into(),
            font: "Yu Gothic UI".into(),
            font_size: 10.0,
            size: "medium".into(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub memory: Memory,
    pub theme: Theme,
    pub keys: BTreeMap<String, String>,
}

pub fn parse_color(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

pub fn site_in(list: &[String], url: &str) -> bool {
    let h = search::host(url).split(':').next().unwrap_or("");
    !h.is_empty() && list.iter().any(|s| h == s || h.strip_suffix(s.as_str()).is_some_and(|p| p.ends_with('.')))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Visit {
    pub title: String,
    pub count: u32,
    pub last: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedTab {
    pub id: TabId,
    pub url: String,
    pub title: String,
    #[serde(default)]
    pub at: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Session {
    pub tabs: Vec<SavedTab>,
    pub layout: Option<Node>,
    pub focus: TabId,
    pub window: Option<[i32; 4]>,
    pub maximized: bool,
    #[serde(default)]
    pub marks: bool,
    #[serde(default)]
    pub books: bool,
    #[serde(default)]
    pub books_w: Option<f32>,
    #[serde(default)]
    pub keep: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<Session>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
}

impl Profile {
    pub fn main() -> Self {
        Profile { id: String::new(), name: "1".into() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Startup {
    Start,
    Both,
    Tabs,
}

impl Startup {
    pub const ALL: [(Startup, &str, crate::lang::Text); 3] = [
        (Startup::Start, "start", ["Open the start page only", "スタートだけを開く", "仅打开起始页"]),
        (Startup::Both, "both", ["Open the last tabs and the start page", "前に開いていたタブとスタートを開く", "打开上次的标签页和起始页"]),
        (Startup::Tabs, "tabs", ["Open the last tabs only", "前に開いていたタブだけを開く", "仅打开上次的标签页"]),
    ];
}

pub struct Store {
    root: PathBuf,
    pub dir: PathBuf,
    pub bookmarks: Vec<Bookmark>,
    pub history: HashMap<String, Visit>,
    pub rev: std::cell::Cell<u32>,
}

const HISTORY_MAX: usize = 10_000;

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn one_line(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

pub fn write_safely(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}

pub fn read_json<T: Default + serde::de::DeserializeOwned>(path: &Path) -> T {
    let Ok(s) = fs::read_to_string(path) else { return T::default() };
    serde_json::from_str(&s).unwrap_or_else(|_| {
        let _ = fs::copy(path, path.with_extension("broken"));
        T::default()
    })
}

fn set_line(text: &str, section: &str, key: &str, value: &str) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    let line = format!("{key} = {value}");
    let clean = |l: &str| l.trim_start_matches('\u{feff}').trim().to_string();
    let Some(head) = lines.iter().position(|l| clean(l).split('#').next().unwrap_or("").trim() == format!("[{section}]")) else {
        let gap = if text.is_empty() || text.ends_with('\n') { "" } else { nl };
        return format!("{text}{gap}[{section}]{nl}{line}{nl}");
    };
    let end = lines.iter().skip(head + 1).position(|l| clean(l).starts_with('[')).map_or(lines.len(), |n| head + 1 + n);
    let at = (head + 1..end).find(|i| clean(&lines[*i]).split_once('=').is_some_and(|(k, _)| k.trim() == key));
    match at {
        Some(i) => {
            let end = if lines[i].ends_with('\r') { "\r" } else { "" };
            lines[i] = line + end;
        }
        None => {
            if head + 1 == lines.len() {
                lines[head] += nl.trim_end_matches('\n');
            }
            lines.insert(head + 1, line + nl.trim_end_matches('\n'));
        }
    }
    lines.join("\n")
}

impl Store {
    pub fn open(root: PathBuf, profile: &str) -> Self {
        let dir = if profile.is_empty() { root.clone() } else { root.join("profiles").join(profile) };
        let _ = fs::create_dir_all(&dir);
        #[cfg(windows)]
        crate::theme::read_own(&root);
        let mut s = Store { bookmarks: read_json(&dir.join("bookmarks.json")), history: HashMap::new(), rev: Default::default(), root, dir };
        s.load_history();
        s
    }

    pub fn blank(&self) -> Self {
        Store { root: self.root.clone(), dir: self.dir.clone(), bookmarks: vec![], history: HashMap::new(), rev: Default::default() }
    }

    pub fn config_path(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    pub fn profiles(root: &Path) -> Vec<Profile> {
        let mut v = vec![Profile::main()];
        let saved: Vec<Profile> = read_json(&root.join("profiles.json"));
        v.extend(saved.into_iter().filter(|p| !p.id.is_empty() && p.id.bytes().all(|b| b.is_ascii_alphanumeric())));
        v
    }

    pub fn first_time(root: &Path) -> bool {
        match fs::read_to_string(root.join("setup.txt")) {
            Ok(s) => s.trim() == "1",
            Err(_) => !root.join("config.toml").exists(),
        }
    }

    pub fn set_setup(&self, again: bool) -> bool {
        write_safely(&self.root.join("setup.txt"), if again { b"1" } else { b"0" }).is_ok()
    }

    pub fn ask_profile(&self) -> bool {
        !fs::read_to_string(self.root.join("ask-profile.txt")).is_ok_and(|s| s.trim() == "0")
    }

    pub fn set_ask_profile(&self, on: bool) -> bool {
        write_safely(&self.root.join("ask-profile.txt"), if on { b"1" } else { b"0" }).is_ok()
    }

    pub fn last_profile(&self) -> Profile {
        let id = fs::read_to_string(self.root.join("last-profile.txt")).unwrap_or_default();
        self.all_profiles().into_iter().find(|p| p.id == id.trim()).unwrap_or_else(Profile::main)
    }

    pub fn set_last_profile(&self, p: &Profile) {
        let _ = write_safely(&self.root.join("last-profile.txt"), p.id.as_bytes());
    }

    pub fn seen_version(&self) -> Option<String> {
        fs::read_to_string(self.root.join("version.txt")).ok().map(|s| s.trim().to_string())
    }

    pub fn set_seen_version(&self, v: &str) {
        let _ = write_safely(&self.root.join("version.txt"), v.as_bytes());
    }

    pub fn all_profiles(&self) -> Vec<Profile> {
        Self::profiles(&self.root)
    }

    pub fn next_name(v: &[Profile]) -> String {
        (2..).map(|n: u32| n.to_string()).find(|n| !v.iter().any(|p| p.name == *n)).unwrap_or_default()
    }

    pub fn add_profile(&self, name: &str) -> std::io::Result<Profile> {
        let mut v = self.all_profiles();
        let n = (1..).find(|n| {
            let id = format!("p{n}");
            !v.iter().any(|p| p.id == id) && !self.root.join("profiles").join(&id).exists()
        });
        let id = format!("p{}", n.unwrap_or(0));
        fs::create_dir_all(self.root.join("profiles").join(&id))?;
        let p = Profile { id, name: one_line(name).trim().chars().take(30).collect() };
        v.push(p.clone());
        write_safely(&self.root.join("profiles.json"), &serde_json::to_vec_pretty(&v[1..])?)?;
        Ok(p)
    }

    pub fn config(&self) -> (Config, Option<String>) {
        let (mut c, e) = self.config_file();
        if let Ok(f) = fs::read_to_string(self.root.join("font.txt"))
            && !f.trim().is_empty()
        {
            c.theme.font = f.trim().into();
        } else if c.theme.font == Theme::default().font {
            c.theme.font = crate::lang::font(&c.general.language).into();
        }
        c.general.own_search = c.general.search.clone();
        if let Ok(s) = fs::read_to_string(self.root.join("search.txt"))
            && s.contains("%s")
        {
            c.general.search = s.trim().into();
        }
        (c, e)
    }

    pub fn set_search(&self, url: Option<&str>) -> bool {
        write_safely(&self.root.join("search.txt"), url.unwrap_or_default().as_bytes()).is_ok()
    }

    pub fn two_rows(&self) -> bool {
        fs::read_to_string(self.root.join("rows.txt")).is_ok_and(|s| s.trim() == "2")
    }

    pub fn set_two_rows(&self, on: bool) -> bool {
        write_safely(&self.root.join("rows.txt"), if on { b"2" } else { b"1" }).is_ok()
    }

    pub fn set_font(&self, name: &str) -> bool {
        write_safely(&self.root.join("font.txt"), name.as_bytes()).is_ok()
    }

    pub fn set_config(&self, section: &str, key: &str, value: &str) -> bool {
        let p = self.config_path();
        let Ok(old) = fs::read_to_string(&p) else { return false };
        let new = set_line(&old, section, key, value);
        let read = |s: &str| s.trim_start_matches('\u{feff}').parse::<toml::Table>().ok();
        let want = format!("v = {value}").parse::<toml::Table>().ok().and_then(|t| t.get("v").cloned());
        let got = read(&new).and_then(|t| t.get(section)?.get(key).cloned());
        read(&old).is_some() && want.is_some() && got == want && write_safely(&p, new.as_bytes()).is_ok()
    }

    fn config_file(&self) -> (Config, Option<String>) {
        let p = self.config_path();
        match fs::read_to_string(&p) {
            Ok(s) => match toml::from_str(s.trim_start_matches('\u{feff}')) {
                Ok(c) => (c, None),
                Err(e) => (Config::default(), Some(trf!("Could not read config.toml: {}", "config.toml を読めません: {}", "无法读取 config.toml：{}", one_line(e.message())))),
            },
            Err(_) => {
                let _ = fs::write(&p, DEFAULT_CONFIG);
                (Config::default(), None)
            }
        }
    }

    pub fn session(&self) -> Session {
        read_json(&self.dir.join("session.json"))
    }

    pub fn save_session(&self, s: &Session) {
        if let Ok(v) = serde_json::to_vec(s) {
            let _ = write_safely(&self.dir.join("session.json"), &v);
        }
    }

    pub fn bookmarked(&self, url: &str) -> bool {
        books::pages(&self.bookmarks).iter().any(|b| b.url == url)
    }

    pub fn startup(&self, restore: bool) -> Startup {
        let saved = fs::read_to_string(self.dir.join("startup.txt")).unwrap_or_default();
        let first = if restore { Startup::Tabs } else { Startup::Start };
        Startup::ALL.iter().find(|s| s.1 == saved.trim()).map_or(first, |s| s.0)
    }

    pub fn ad_block(&self) -> Option<Option<u64>> {
        let s = fs::read_to_string(self.dir.join("adblock.txt")).ok()?;
        Some(s.trim().parse().ok())
    }

    pub fn set_ad_block(&self, at: Option<u64>) {
        let s = at.map_or("off".into(), |t| t.to_string());
        let _ = write_safely(&self.dir.join("adblock.txt"), s.as_bytes());
    }

    pub fn set_startup(&self, v: Startup) -> bool {
        let Some(s) = Startup::ALL.iter().find(|s| s.0 == v) else { return false };
        write_safely(&self.dir.join("startup.txt"), s.1.as_bytes()).is_ok()
    }

    pub fn toggle_bookmark(&mut self, url: &str, title: &str) -> bool {
        let had = self.bookmarked(url);
        if had {
            books::remove_url(&mut self.bookmarks, url);
        } else {
            self.bookmarks.push(Bookmark::page(&one_line(title), url));
        }
        let _ = self.save_bookmarks();
        !had
    }

    pub fn save_bookmarks(&self) -> std::io::Result<()> {
        self.rev.set(self.rev.get() + 1);
        let p = self.dir.join("bookmarks.json");
        let old = self.dir.join("bookmarks-flat.json");
        if self.bookmarks.iter().any(|b| b.children.is_some())
            && !old.exists()
            && fs::read_to_string(&p).is_ok_and(|s| !s.contains("\"children\""))
        {
            let _ = fs::copy(&p, &old);
        }
        write_safely(&p, &serde_json::to_vec_pretty(&self.bookmarks)?)
    }

    pub fn add_bookmarks(&mut self, v: Vec<Bookmark>) -> std::io::Result<(usize, usize)> {
        let n = books::merge(&mut self.bookmarks, v);
        self.save_bookmarks()?;
        Ok(n)
    }

    fn history_path(&self) -> PathBuf {
        self.dir.join("history.tsv")
    }

    fn load_history(&mut self) {
        let Ok(raw) = fs::read(self.history_path()) else { return };
        let text = String::from_utf8_lossy(&raw);
        let mut lines = 0;
        for l in text.lines() {
            lines += 1;
            let mut f = l.splitn(4, '\t');
            let (Some(t), Some(n), Some(u), Some(title)) = (f.next(), f.next(), f.next(), f.next()) else { continue };
            let (Ok(t), Ok(n)) = (t.parse::<u64>(), n.parse::<u32>()) else { continue };
            let v = self.history.entry(u.into()).or_insert(Visit { title: String::new(), count: 0, last: 0 });
            v.count = v.count.saturating_add(n);
            v.last = v.last.max(t);
            if !title.is_empty() {
                v.title = title.into();
            }
        }
        if self.history.len() > HISTORY_MAX {
            let mut times: Vec<u64> = self.history.values().map(|v| v.last).collect();
            times.sort_unstable_by(|a, b| b.cmp(a));
            let limit = times[HISTORY_MAX - 1];
            self.history.retain(|_, v| v.last >= limit);
        }
        if lines > HISTORY_MAX * 2 {
            self.rewrite_history();
        }
    }

    fn rewrite_history(&self) {
        let mut out = String::new();
        for (u, v) in &self.history {
            out.push_str(&format!("{}\t{}\t{}\t{}\n", v.last, v.count, u, v.title));
        }
        let _ = write_safely(&self.history_path(), out.as_bytes());
    }

    pub fn visit(&mut self, url: &str, title: &str) {
        if !(url.starts_with("http://") || url.starts_with("https://") || url.starts_with("file://")) || url.len() > 2000 {
            return;
        }
        let (url, title, t) = (one_line(url), one_line(title), now());
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(self.history_path()) {
            let _ = f.write_all(format!("{t}\t1\t{url}\t{title}\n").as_bytes());
        }
        let v = self.history.entry(url).or_insert(Visit { title: String::new(), count: 0, last: 0 });
        v.count += 1;
        v.last = t;
        if !title.is_empty() {
            v.title = title;
        }
    }

    pub fn frequent(&self, n: usize) -> Vec<(String, String)> {
        let mut sites: HashMap<String, (u32, u64, String)> = HashMap::new();
        for (u, v) in self.history.iter().filter(|(u, _)| u.starts_with("http")) {
            let (Some((scheme, _)), host) = (u.split_once("://"), search::host(u)) else { continue };
            let root = format!("{scheme}://{host}/");
            let s = sites.entry(host.to_string()).or_insert((0, 0, String::new()));
            (s.0, s.1) = (s.0.saturating_add(v.count), s.1.max(v.last));
            if s.2.is_empty() || scheme == "https" {
                s.2 = root;
            }
        }
        let mut list: Vec<_> = sites.into_iter().filter(|s| !s.0.is_empty()).collect();
        list.sort_by(|a, b| (b.1.0, b.1.1, &a.0).cmp(&(a.1.0, a.1.1, &b.0)));
        list.truncate(n);
        list.into_iter().map(|(h, s)| (s.2, h.strip_prefix("www.").unwrap_or(&h).to_string())).collect()
    }

    pub fn forget(&mut self, url: &str) {
        if self.history.remove(url).is_some() {
            self.rewrite_history();
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.rewrite_history();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kanso-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn one_setting_is_rewritten() {
        let s = set_line(DEFAULT_CONFIG, "memory", "limit_mb", "500");
        let c: Config = toml::from_str(&s).unwrap();
        assert_eq!((c.memory.limit_mb, c.memory.target_mb), (500, 100));
        assert_eq!(s.lines().count(), DEFAULT_CONFIG.lines().count());
        assert_eq!(s.lines().zip(DEFAULT_CONFIG.lines()).filter(|(a, b)| a != b).count(), 1);
        assert_eq!(set_line("[a]\r\nx = 1\r\n[b]\r\ny = 2\r\n", "b", "x", "3"), "[a]\r\nx = 1\r\n[b]\r\nx = 3\r\ny = 2\r\n");
        assert_eq!(set_line("[b]\nz = 1\r\n", "b", "x", "3"), "[b]\nx = 3\r\nz = 1\r\n");
        assert_eq!(set_line("[b]", "b", "x", "3"), "[b]\nx = 3");
        assert_eq!(set_line("x = 1", "b", "y", "true"), "x = 1\n[b]\ny = true\n");
    }

    #[test]
    fn broken_config_is_left_alone() {
        let d = std::env::temp_dir().join(format!("kanso-test-setconf-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let s = Store::open(d.clone(), "");
        for (text, ok) in [("[memory]\nlimit_mb = 1\n", true), ("[memory\nlimit_mb = 1\n", false), ("memory = { limit_mb = 1 }\n", false), ("", true)] {
            fs::write(s.config_path(), text).unwrap();
            assert_eq!(s.set_config("memory", "limit_mb", "9"), ok, "{text}");
            assert_eq!(s.config().0.memory.limit_mb == 9, ok, "{text}");
            assert!(ok || fs::read_to_string(s.config_path()).unwrap() == text);
        }
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn default_config_matches_code() {
        let c: Config = toml::from_str(DEFAULT_CONFIG).unwrap();
        assert_eq!(format!("{c:?}"), format!("{:?}", Config::default()));
    }

    #[test]
    fn chosen_engine_and_profile_are_kept() {
        let d = tmp("pick");
        let s = Store::open(d.clone(), "");
        let own = s.config().0.general.search;
        assert!(s.set_search(Some("https://a.test/?q=%s")));
        let g = s.config().0.general;
        assert_eq!((g.search.as_str(), &g.own_search), ("https://a.test/?q=%s", &own));
        assert!(s.set_search(None));
        assert_eq!(s.config().0.general.search, own);

        assert!(s.ask_profile());
        assert!(s.set_ask_profile(false) && !s.ask_profile());
        assert_eq!(s.last_profile().id, "");
        let p = s.add_profile("2").unwrap();
        s.set_last_profile(&p);
        assert_eq!(s.last_profile().id, p.id);
        fs::write(d.join("profiles.json"), "[]").unwrap();
        assert_eq!(s.last_profile().id, "");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn broken_config_falls_back() {
        let d = tmp("cfg");
        let s = Store::open(d.clone(), "");
        assert!(s.config().1.is_none());
        fs::write(d.join("config.toml"), "[general\nx").unwrap();
        assert!(s.config().1.is_some());
        fs::write(d.join("config.toml"), "\u{feff}[theme]\nfont_size = 14\n").unwrap();
        let (c, e) = s.config();
        assert!(e.is_none(), "{e:?}");
        assert_eq!((c.theme.font_size, c.general.dark), (14.0, true));
        assert_eq!(c.theme.font, "Yu Gothic UI");
        assert!(s.set_font("UDEV Gothic"));
        let c = s.config().0;
        assert_eq!((c.theme.font.as_str(), c.theme.font_size), ("UDEV Gothic", 14.0));
    }

    #[test]
    fn frequent_sites_are_grouped() {
        let d = std::env::temp_dir().join(format!("kanso-freq-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let mut s = Store::open(d.clone(), "");
        for u in ["https://b.com/1", "https://www.a.com/x", "http://www.a.com/y", "https://www.a.com/z", "https://b.com/2", "file:///c"] {
            s.visit(u, "t");
        }
        let v = s.frequent(9);
        assert_eq!(v, [("https://www.a.com/".to_string(), "a.com".to_string()), ("https://b.com/".to_string(), "b.com".to_string())]);
        assert_eq!(s.frequent(1).len(), 1);
        s.clear_history();
        assert!(s.frequent(9).is_empty());
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn history_survives_restart() {
        let d = tmp("hist");
        let mut s = Store::open(d.clone(), "");
        s.visit("https://a.com/", "A\tタブ\n");
        s.visit("https://a.com/", "");
        s.visit("https://b.com/", "B");
        s.visit("about:blank", "x");
        let mut s = Store::open(d.clone(), "");
        assert_eq!(s.history.len(), 2);
        assert_eq!(s.history["https://a.com/"].count, 2);
        assert_eq!(s.history["https://a.com/"].title, "A タブ ");
        s.forget("https://a.com/");
        assert_eq!(Store::open(d.clone(), "").history.len(), 1);
        s.clear_history();
        assert_eq!(Store::open(d, "").history.len(), 0);
    }

    #[test]
    fn profiles_do_not_mix() {
        let d = tmp("prof");
        let mut main = Store::open(d.clone(), "");
        main.visit("https://a.com/", "A");
        let p = main.add_profile(" サブ\n").unwrap();
        assert_eq!((p.id.as_str(), p.name.as_str()), ("p1", "サブ"));
        let mut sub = Store::open(d.clone(), &p.id);
        assert!(sub.history.is_empty());
        sub.visit("https://b.com/", "B");
        sub.toggle_bookmark("https://b.com/", "B");
        assert_eq!(sub.config_path(), main.config_path());
        let main = Store::open(d.clone(), "");
        assert_eq!(main.history.keys().collect::<Vec<_>>(), ["https://a.com/"]);
        assert!(main.bookmarks.is_empty());
        fs::remove_file(d.join("profiles.json")).unwrap();
        assert_eq!(main.add_profile("別").unwrap().id, "p2");
        assert_eq!(main.all_profiles().len(), 2);
    }

    #[test]
    fn bookmarks_and_broken_files() {
        let d = tmp("bm");
        let mut s = Store::open(d.clone(), "");
        assert_eq!((s.startup(true), s.startup(false)), (Startup::Tabs, Startup::Start));
        for v in Startup::ALL {
            assert!(s.set_startup(v.0) && s.startup(true) == v.0 && s.startup(false) == v.0);
        }
        assert!(s.toggle_bookmark("https://a.com/", "A"));
        assert!(Store::open(d.clone(), "").bookmarked("https://a.com/"));
        assert!(!s.toggle_bookmark("https://a.com/", "A"));
        fs::write(d.join("bookmarks.json"), "{oops").unwrap();
        assert!(Store::open(d.clone(), "").bookmarks.is_empty());
        assert!(d.join("bookmarks.broken").exists());
    }

    #[test]
    fn sites_and_colors() {
        let l = vec!["youtube.com".to_string()];
        assert!(site_in(&l, "https://music.youtube.com/x"));
        assert!(site_in(&l, "https://youtube.com:443/"));
        assert!(!site_in(&l, "https://notyoutube.com/"));
        assert!(!site_in(&l, "about:blank"));
        assert_eq!(parse_color("#BF5A45"), Some([0xBF, 0x5A, 0x45]));
        assert_eq!(parse_color("BF5A45"), None);
        assert_eq!(mix([0, 0, 0], [200, 100, 50], 0.5), [100, 50, 25]);
    }
}
