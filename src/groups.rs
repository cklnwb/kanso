use crate::lang::Text;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Group {
    pub id: u32,
    pub name: String,
    pub color: usize,
    #[serde(default)]
    pub shut: bool,
    #[serde(default)]
    pub stay: bool,
}

pub const COLORS: [([u8; 3], Text); 8] = [
    ([0x8A, 0xB4, 0xF8], ["Blue", "青", "蓝色"]),
    ([0xF2, 0x8B, 0x82], ["Red", "赤", "红色"]),
    ([0xFD, 0xD6, 0x63], ["Yellow", "黄", "黄色"]),
    ([0x81, 0xC9, 0x95], ["Green", "緑", "绿色"]),
    ([0xFF, 0x8B, 0xCB], ["Pink", "ピンク", "粉色"]),
    ([0xC5, 0x8A, 0xF9], ["Purple", "紫", "紫色"]),
    ([0x78, 0xD9, 0xEC], ["Cyan", "水色", "青色"]),
    ([0xFC, 0xAD, 0x70], ["Orange", "オレンジ", "橙色"]),
];

pub const INK: [u8; 3] = [0x20, 0x21, 0x24];

impl Group {
    pub fn rgb(&self) -> [u8; 3] {
        COLORS[self.color % COLORS.len()].0
    }

    pub fn label(&self) -> &str {
        if self.name.is_empty() { tr!("Unnamed group", "名前のないグループ", "未命名分组") } else { &self.name }
    }
}

pub fn fresh(list: &[Group]) -> Group {
    let id = list.iter().map(|g| g.id).max().unwrap_or(0) + 1;
    let used = |c: usize| list.iter().filter(|g| g.color % COLORS.len() == c).count();
    let color = (0..COLORS.len()).min_by_key(|c| used(*c)).unwrap_or(0);
    Group { id, name: String::new(), color, shut: false, stay: false }
}

pub fn order(tabs: &[(bool, u32)]) -> Vec<usize> {
    let mut out: Vec<usize> = (0..tabs.len()).filter(|i| tabs[*i].0).collect();
    let mut done = vec![0];
    for (i, &(pinned, g)) in tabs.iter().enumerate() {
        if pinned || (g != 0 && done.contains(&g)) {
            continue;
        }
        if g == 0 {
            out.push(i);
        } else {
            done.push(g);
            out.extend((i..tabs.len()).filter(|j| tabs[*j] == (false, g)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_first_and_groups_together() {
        assert_eq!(order(&[(false, 0), (false, 2), (true, 0), (false, 0), (false, 2), (false, 1), (true, 0)]), [2, 6, 0, 1, 4, 3, 5]);
        assert_eq!(order(&[]), Vec::<usize>::new());
    }

    #[test]
    fn new_groups_differ() {
        let mut v = vec![];
        for _ in 0..COLORS.len() {
            v.push(fresh(&v));
        }
        for (i, a) in v.iter().enumerate() {
            assert!(v[..i].iter().all(|b| b.id != a.id && b.color != a.color));
        }
        assert_eq!(fresh(&v).color, 0);
    }
}
