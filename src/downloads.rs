use crate::store::{read_json, write_safely};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::PWSTR;

const MAX: usize = 100;

#[derive(Clone, Serialize, Deserialize)]
pub struct Got {
    pub path: String,
    done: bool,
    #[serde(skip)]
    pub secret: bool,
    #[serde(skip)]
    running: bool,
    #[serde(skip)]
    op: Option<ICoreWebView2DownloadOperation>,
}

pub struct Downloads {
    file: PathBuf,
    pub list: Vec<Got>,
}

pub fn path_of(op: &ICoreWebView2DownloadOperation) -> Option<String> {
    let mut s = PWSTR::null();
    unsafe { op.ResultFilePath(&mut s) }.ok()?;
    Some(webview2_com::take_pwstr(s)).filter(|s| !s.is_empty())
}

impl Got {
    pub fn name(&self) -> &str {
        self.path.rsplit(['\\', '/']).next().unwrap_or(&self.path)
    }

    pub fn done(&self) -> bool {
        self.done
    }

    pub fn state(&self) -> String {
        if let Some(op) = self.op.as_ref().filter(|_| self.running) {
            let (mut now, mut all) = (0i64, 0i64);
            unsafe {
                let _ = op.BytesReceived(&mut now);
                let _ = op.TotalBytesToReceive(&mut all);
            }
            return if all > 0 { format!("{}% / {}", now * 100 / all, size(all as u64)) } else { trf!("Downloading {}", "受信中 {}", "正在下载 {}", size(now.max(0) as u64)) };
        }
        if !self.done {
            return tr!("Interrupted", "中断", "已中断").into();
        }
        std::fs::metadata(&self.path).map_or(tr!("File missing", "ファイルなし", "文件不存在").into(), |m| size(m.len()))
    }
}

fn size(n: u64) -> String {
    match n {
        0..1_000 => format!("{n} B"),
        1_000..1_000_000 => format!("{} KB", n / 1_000),
        1_000_000..1_000_000_000 => format!("{:.1} MB", n as f64 / 1e6),
        _ => format!("{:.2} GB", n as f64 / 1e9),
    }
}

impl Downloads {
    pub fn blank() -> Self {
        Downloads { file: PathBuf::new(), list: vec![] }
    }

    pub fn load(dir: &Path) -> Self {
        let file = dir.join("downloads.json");
        Downloads { list: read_json(&file), file }
    }

    pub fn busy(&self) -> bool {
        self.list.iter().any(|g| g.running)
    }

    pub fn running(&mut self, secret: bool) -> Vec<String> {
        self.update();
        self.list.iter().filter(|g| g.running && g.secret == secret).map(|g| g.name().to_string()).collect()
    }

    pub fn stop(&mut self, open: bool, secret: bool) {
        for g in self.list.iter_mut().filter(|g| g.running && if g.secret { secret } else { open }) {
            if let Some(op) = g.op.take() {
                let _ = unsafe { op.Cancel() };
            }
            g.running = false;
        }
        self.save();
    }

    pub fn hand_off(&mut self, op: &ICoreWebView2DownloadOperation) -> Option<String> {
        let i = self.list.iter().position(|g| g.op.as_ref() == Some(op))?;
        let g = self.list.remove(i);
        self.save();
        Some(g.name().to_string())
    }

    pub fn start(&mut self, op: ICoreWebView2DownloadOperation, old: Option<ICoreWebView2DownloadOperation>, secret: bool) {
        if let Some(g) = self.list.iter_mut().find(|g| old.is_some() && g.op == old) {
            g.op = Some(op);
            return self.update();
        }
        self.list.insert(0, Got { path: path_of(&op).unwrap_or_default(), done: false, secret, running: true, op: Some(op) });
        self.list.truncate(MAX);
        self.update();
        self.save();
    }

    pub fn update(&mut self) {
        let mut changed = false;
        for g in &mut self.list {
            let Some(op) = &g.op else { continue };
            let was = (g.running, g.done);
            if let Some(p) = path_of(op).filter(|p| *p != g.path) {
                changed = true;
                g.path = p;
            }
            let mut s = COREWEBVIEW2_DOWNLOAD_STATE::default();
            let ok = unsafe { op.State(&mut s) }.is_ok();
            g.running = ok && s == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
            g.done = ok && s == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED;
            changed |= was != (g.running, g.done);
            if g.done || !ok {
                g.op = None;
            }
        }
        if changed {
            self.save();
        }
    }

    pub fn forget(&mut self, path: &str) {
        self.list.retain(|g| g.path != path || g.running);
        self.save();
    }

    pub fn end_secret(&mut self) {
        self.list.retain(|g| !g.secret);
    }

    fn save(&self) {
        let list: Vec<&Got> = self.list.iter().filter(|g| !g.secret).collect();
        if let Ok(v) = serde_json::to_vec_pretty(&list) {
            let _ = write_safely(&self.file, &v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_after_restart() {
        let d = std::env::temp_dir().join(format!("kanso-test-dl-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let mut a = Downloads::load(&d);
        let f = d.join("a.bin");
        std::fs::write(&f, vec![0; 2500]).unwrap();
        for (p, done) in [(f.to_string_lossy().to_string(), true), ("C:\\x\\b.zip".into(), false), ("C:\\x\\c.zip".into(), true)] {
            a.list.push(Got { path: p, done, secret: false, running: false, op: None });
        }
        a.list.push(Got { path: "C:\\x\\secret.zip".into(), done: true, secret: true, running: false, op: None });
        a.save();
        a.end_secret();
        assert_eq!(a.list.len(), 3);
        let mut b = Downloads::load(&d);
        let v: Vec<_> = b.list.iter().map(|g| (g.name().to_string(), g.state())).collect();
        assert_eq!(v, [("a.bin", "2 KB"), ("b.zip", "Interrupted"), ("c.zip", "File missing")].map(|x| (x.0.to_string(), x.1.to_string())));
        b.forget("C:\\x\\b.zip");
        assert!(Downloads::load(&d).list.len() == 2 && !b.busy() && f.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
