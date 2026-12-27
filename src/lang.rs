use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

pub type Text = [&'static str; 3];

pub const CHOICES: [(&str, &str); 3] = [("en", "English"), ("ja", "日本語"), ("zh", "简体中文")];

static NOW: AtomicU8 = AtomicU8::new(0);

pub fn now() -> usize {
    NOW.load(Relaxed) as usize
}

pub fn set(i: usize) {
    NOW.store(i.min(CHOICES.len() - 1) as u8, Relaxed);
}

pub fn choose(id: &str) {
    set(find(id));
}

fn find(id: &str) -> usize {
    CHOICES.iter().position(|c| c.0 == id).unwrap_or_else(of_windows)
}

pub fn font(id: &str) -> &'static str {
    ["Segoe UI", "Yu Gothic UI", "Microsoft YaHei UI"][find(id)]
}

pub fn pick(t: Text) -> &'static str {
    t[now()]
}

#[cfg(windows)]
fn of_windows() -> usize {
    from_windows(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() })
}

#[cfg(not(windows))]
fn of_windows() -> usize {
    0
}

fn from_windows(id: u16) -> usize {
    match id & 0x3FF {
        0x11 => 1,
        0x04 => 2,
        _ => 0,
    }
}

macro_rules! tr {
    ($en:literal, $ja:literal, $zh:literal) => {
        $crate::lang::pick([$en, $ja, $zh])
    };
}

macro_rules! trf {
    ($en:literal, $ja:literal, $zh:literal $(, $a:expr)* $(,)?) => {
        match $crate::lang::now() {
            1 => format!($ja $(, $a)*),
            2 => format!($zh $(, $a)*),
            _ => format!($en $(, $a)*),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_windows() {
        assert_eq!([0x0409, 0x0411, 0x0804, 0x0404, 0x040C].map(from_windows), [0, 1, 2, 2, 0]);
    }
}
