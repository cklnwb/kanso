use crate::store::{Theme, parse_color, write_safely};
use crate::ui::Colors;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::path::{Path, PathBuf};

type Rgb = [u8; 3];

const LIST: [(&str, Rgb, Rgb, Rgb); 5] = [
    ("ink", [0x12, 0x12, 0x12], [0xE4, 0xE4, 0xE4], [0x8A, 0xB4, 0xF8]),
    ("indigo", [0x1A, 0x21, 0x30], [0xCB, 0xD5, 0xE6], [0x7F, 0xA6, 0xE0]),
    ("forest", [0x1B, 0x24, 0x20], [0xCC, 0xD8, 0xCC], [0x7D, 0xB0, 0x8A]),
    ("sakura", [0xF7, 0xEC, 0xEE], [0x3F, 0x2F, 0x34], [0xB0, 0x48, 0x66]),
    ("white", [0xFF, 0xFF, 0xFF], [0x20, 0x21, 0x24], [0x1A, 0x6A, 0xD8]),
];
const CUSTOM: &str = "custom";

const OLD: [(&str, &str); 6] = [
    ("墨", "ink"),
    ("藍", "indigo"),
    ("森", "forest"),
    ("桜", "sakura"),
    ("白", "white"),
    ("設定ファイルの色", CUSTOM),
];

fn custom(t: &Theme) -> Option<[Rgb; 3]> {
    let z = LIST[0];
    let c = [
        parse_color(&t.background).unwrap_or(z.1),
        parse_color(&t.text).unwrap_or(z.2),
        parse_color(&t.accent).unwrap_or(z.3),
    ];
    (c != [z.1, z.2, z.3]).then_some(c)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Own {
    pub name: String,
    pub background: String,
    pub text: String,
    pub accent: String,
}

impl Own {
    fn rgb(&self) -> Option<[Rgb; 3]> {
        Some([parse_color(&self.background)?, parse_color(&self.text)?, parse_color(&self.accent)?])
    }
}

thread_local! {
    static OWN: RefCell<(PathBuf, Vec<Own>)> = const { RefCell::new((PathBuf::new(), vec![])) };
}

fn read(file: &Path) -> Option<Vec<Own>> {
    match std::fs::read(file) {
        Ok(b) => serde_json::from_slice(&b).ok(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(vec![]),
        Err(_) => None,
    }
}

pub fn read_own(root: &Path) {
    let file = root.join("themes.json");
    let mut list = read(&file).unwrap_or_default();
    list.retain(|o| o.rgb().is_some());
    OWN.set((file, list));
}

pub fn put(old: Option<&str>, new: Option<Own>) -> bool {
    let file = OWN.with_borrow(|o| o.0.clone());
    let Some(mut list) = read(&file) else { return false };
    match (old.and_then(|n| list.iter().position(|o| o.name == n)), new) {
        (Some(i), Some(n)) => list[i] = n,
        (Some(i), None) => {
            list.remove(i);
        }
        (None, Some(n)) => list.push(n),
        (None, None) => {}
    }
    let ok = serde_json::to_vec_pretty(&list).is_ok_and(|b| write_safely(&file, &b).is_ok());
    if ok {
        OWN.set((file, list));
    }
    ok
}

pub fn is_own(name: &str) -> bool {
    OWN.with_borrow(|o| o.1.iter().any(|o| o.name == name))
}

pub fn taken(name: &str, except: Option<&str>) -> bool {
    let same = |s: &str| s.to_lowercase() == name.to_lowercase();
    let fixed = LIST.iter().map(|l| l.0).chain([CUSTOM]);
    fixed.into_iter().any(|id| same(id) || same(label(id)))
        || OLD.iter().any(|o| same(o.0))
        || OWN.with_borrow(|o| o.1.iter().any(|o| same(&o.name) && Some(o.name.as_str()) != except))
}

fn twin(c: [Rgb; 3]) -> Option<String> {
    OWN.with_borrow(|o| o.1.iter().find(|o| o.rgb() == Some(c)).map(|o| o.name.clone()))
}

pub fn names(t: &Theme) -> Vec<String> {
    let mut v: Vec<String> = LIST.iter().map(|l| l.0.into()).collect();
    if custom(t).is_some_and(|c| twin(c).is_none()) {
        v.push(CUSTOM.into());
    }
    OWN.with_borrow(|o| v.extend(o.1.iter().map(|o| o.name.clone())));
    v
}

pub fn label(name: &str) -> &str {
    match name {
        "ink" => tr!("Ink", "墨", "墨"),
        "indigo" => tr!("Indigo", "藍", "蓝"),
        "forest" => tr!("Forest", "森", "森林"),
        "sakura" => tr!("Sakura", "桜", "樱花"),
        "white" => tr!("White", "白", "白"),
        CUSTOM => tr!("Colors from the settings file", "設定ファイルの色", "设置文件中的颜色"),
        _ => name,
    }
}

pub fn load(dir: &Path, t: &Theme) -> String {
    let saved = std::fs::read_to_string(dir.join("theme.txt")).unwrap_or_default();
    let saved = OLD.iter().find(|o| o.0 == saved.trim()).map_or(saved.trim(), |o| o.1);
    let all = names(t);
    let first = custom(t).map_or(LIST[0].0.into(), |c| twin(c).unwrap_or(CUSTOM.into()));
    all.into_iter().find(|n| *n == saved).unwrap_or(first)
}

pub fn save(dir: &Path, name: &str) -> bool {
    write_safely(&dir.join("theme.txt"), name.as_bytes()).is_ok()
}

pub fn colors(name: &str, t: &Theme) -> (Colors, bool) {
    let [bg, text, accent] = match LIST.iter().find(|l| l.0 == name) {
        Some(l) => [l.1, l.2, l.3],
        None => OWN
            .with_borrow(|o| o.1.iter().find(|o| o.name == name)?.rgb())
            .or_else(|| custom(t))
            .unwrap_or([LIST[0].1, LIST[0].2, LIST[0].3]),
    };
    (Colors::new(bg, text, accent), light(bg) < light(text))
}

pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (x, y) = (light(a), light(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn light(c: Rgb) -> f64 {
    let f = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable() {
        for l in LIST {
            let c = colors(l.0, &Theme::default()).0;
            for (what, v, min) in [
                ("文字", contrast(c.bg, c.text), 7.0),
                ("選択中の文字", contrast(c.bar, c.text), 7.0),
                ("選択中のタブの文字", contrast(c.tab, c.text), 4.5),
                ("アドレス欄の薄い文字", contrast(c.well, c.dim), 3.0),
                ("差し色", contrast(c.bg, c.accent), 3.0),
                ("控えめな文字", contrast(c.panel, c.dim), 3.0),
            ] {
                assert!(v >= min, "{} {what} {v:.2}", l.0);
            }
        }
    }

    #[test]
    fn saved_choice() {
        let d = std::env::temp_dir().join(format!("kanso-test-theme-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut t = Theme::default();
        assert_eq!(load(&d, &t), "ink");
        assert!(save(&d, "桜") && load(&d, &t) == "sakura" && !colors("sakura", &t).1);
        assert!(save(&d, "無い名前") && load(&d, &t) == "ink");
        read_own(&d);
        let own = |name: &str, bg: &str| Own { name: name.into(), background: bg.into(), text: "#D1CFC0".into(), accent: "#BF5A45".into() };
        assert!(put(None, Some(own("Mine", "#1F1F1F"))) && is_own("Mine") && colors("Mine", &t).0.bg == [0x1F; 3]);
        assert!(taken("mine", None) && !taken("Mine", Some("Mine")) && taken("INK", None) && taken("墨", None));
        assert!(put(Some("Mine"), Some(own("Yours", "#202020"))) && !is_own("Mine"));
        read_own(&d);
        assert!(save(&d, "Yours") && load(&d, &t) == "Yours");
        let own_colors = Theme { background: "#202020".into(), text: "#D1CFC0".into(), accent: "#BF5A45".into(), ..Theme::default() };
        assert!(save(&d, "") && load(&d, &own_colors) == "Yours" && !names(&own_colors).iter().any(|n| n == CUSTOM));
        assert!(put(Some("Yours"), None) && !is_own("Yours"));
        std::fs::write(d.join("themes.json"), "broken").unwrap();
        assert!(!put(None, Some(own("Lost", "#1F1F1F"))));
        t.background = "#000011".into();
        assert!(load(&d, &t) == CUSTOM && names(&t).len() == LIST.len() + 1);
        assert_eq!(colors(CUSTOM, &t).0.bg, [0, 0, 0x11]);
        let _ = std::fs::remove_dir_all(&d);
    }
}
