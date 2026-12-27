pub fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn as_url(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() || s.chars().any(char::is_whitespace) {
        return file_path(s);
    }
    let low = s.to_ascii_lowercase();
    for p in ["http://", "https://", "file://", "view-source:", "edge://", "about:"] {
        if low.starts_with(p) && s.len() > p.len() {
            return Some(s.to_string());
        }
    }
    if let Some(f) = file_path(s) {
        return Some(f);
    }
    let host_port = s.split(['/', '?', '#']).next().unwrap_or("");
    if host_port.contains('@') {
        return None;
    }
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (host_port, None),
    };
    if let Some(p) = port
        && p.parse::<u16>().is_err()
    {
        return None;
    }
    let is_ip = host.split('.').count() == 4 && host.split('.').all(|x| x.parse::<u8>().is_ok());
    if host.eq_ignore_ascii_case("localhost") || is_ip {
        return Some(format!("http://{s}"));
    }
    let labels: Vec<&str> = host.split('.').collect();
    let tld = labels.last()?;
    let ok = labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        })
        && tld.chars().count() >= 2
        && tld.chars().all(char::is_alphabetic);
    ok.then(|| format!("https://{s}"))
}

fn file_path(s: &str) -> Option<String> {
    let b = s.as_bytes();
    if b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
        let p: String = s
            .replace('\\', "/")
            .split('/')
            .map(|x| if x.ends_with(':') { x.to_string() } else { percent_encode(x) })
            .collect::<Vec<_>>()
            .join("/");
        return Some(format!("file:///{p}"));
    }
    None
}

pub const ENGINES: [(&str, &str); 6] = [
    ("Google", "https://www.google.com/search?q=%s"),
    ("Yahoo! JAPAN", "https://search.yahoo.co.jp/search?p=%s"),
    ("Bing", "https://www.bing.com/search?q=%s"),
    ("DuckDuckGo", "https://duckduckgo.com/?q=%s"),
    ("Brave Search", "https://search.brave.com/search?q=%s"),
    ("Startpage", "https://www.startpage.com/sp/search?query=%s"),
];

pub fn engines(own: &str) -> Vec<(&str, &str)> {
    let mut v = ENGINES.to_vec();
    if own.contains("%s") && !v.iter().any(|e| e.1 == own) {
        v.push((tr!("From the settings file", "設定ファイルに書いたもの", "设置文件中的搜索引擎"), own));
    }
    v
}

pub fn search_url(template: &str, q: &str) -> String {
    template.replace("%s", &percent_encode(q.trim()))
}

pub fn selected(s: &str) -> String {
    let s: Vec<&str> = s.split_whitespace().collect();
    s.join(" ").chars().take(300).collect()
}

pub fn shorten(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.into();
    }
    let s: String = s.chars().take(n - 1).collect();
    format!("{}…", s.trim_end())
}

pub fn pretty(url: &str) -> &str {
    let u = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url);
    let u = u.strip_prefix("www.").unwrap_or(u);
    u.strip_suffix('/').unwrap_or(u)
}

pub fn host(url: &str) -> &str {
    let Some((_, rest)) = url.split_once("://") else { return "" };
    let h = rest.split(['/', '?', '#']).next().unwrap_or("");
    h.rsplit('@').next().unwrap_or(h)
}

pub fn is_local(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    if let Some(v6) = h.strip_prefix('[') {
        return v6.starts_with("::1]") || ["fe80", "fc", "fd"].iter().any(|p| v6.starts_with(p));
    }
    let h = h.split(':').next().unwrap_or("").trim_end_matches('.');
    if let Ok(a) = h.parse::<std::net::Ipv4Addr>() {
        return a.is_loopback() || a.is_private() || a.is_link_local();
    }
    !h.contains('.') || [".localhost", ".local", ".test", ".internal", ".home.arpa"].iter().any(|s| h.ends_with(s))
}

pub fn score(query: &str, title: &str, url: &str, fuzzy: bool) -> Option<i32> {
    let title = title.to_lowercase();
    let url = pretty(url).to_lowercase();
    let mut total = 0;
    for w in query.to_lowercase().split_whitespace() {
        let a = word(w, &title, fuzzy);
        let b = word(w, &url, false).map(|x| x + if url.starts_with(w) { 40 } else { 0 });
        total += a.max(b)?;
    }
    Some(total)
}

fn word(w: &str, text: &str, fuzzy: bool) -> Option<i32> {
    if let Some(i) = text.find(w) {
        let boundary = i == 0 || text[..i].chars().next_back().is_some_and(|c| !c.is_alphanumeric());
        return Some(100 + if i == 0 { 30 } else { 0 } + if boundary { 20 } else { 0 });
    }
    if !fuzzy {
        return None;
    }
    let mut gaps = 0;
    let mut it = text.chars();
    for (n, c) in w.chars().enumerate() {
        let skipped = it.position(|x| x == c)? as i32;
        if n > 0 {
            gaps += skipped;
        }
    }
    Some((60 - gaps * 3).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_text_becomes_one_line() {
        assert_eq!(selected("  a\r\n\tb　c "), "a b c");
        assert_eq!(selected(&"あ".repeat(999)).chars().count(), 300);
        assert_eq!((shorten("abc", 3), shorten("ab cd", 4)), ("abc".to_string(), "ab…".to_string()));
    }

    #[test]
    fn url_or_search() {
        let u = |s: &str| as_url(s);
        assert_eq!(u("github.com").as_deref(), Some("https://github.com"));
        assert_eq!(u("github.com/a?b=c d"), None);
        assert_eq!(u("localhost:3000/x").as_deref(), Some("http://localhost:3000/x"));
        assert_eq!(u("192.168.0.1").as_deref(), Some("http://192.168.0.1"));
        assert_eq!(u("https://a.b/日本").as_deref(), Some("https://a.b/日本"));
        assert_eq!(u("日本語.jp").as_deref(), Some("https://日本語.jp"));
        assert_eq!(u(r"C:\My Docs\a.html").as_deref(), Some("file:///C:/My%20Docs/a.html"));
        for s in ["rust", "rust egui", "1.5", "a..b", "foo:bar", "me@example.com", "javascript:alert(1)", "", "3.14"] {
            assert_eq!(u(s), None, "{s}");
        }
    }

    #[test]
    fn engines_are_usable() {
        assert!(ENGINES.iter().all(|e| e.1.starts_with("https://") && e.1.contains("%s")));
        assert_eq!(ENGINES[0].1, crate::store::General::default().search);
        assert_eq!(engines(ENGINES[1].1).len(), ENGINES.len());
        assert_eq!(engines("https://a.test/?q=%s").last().unwrap().1, "https://a.test/?q=%s");
    }

    #[test]
    fn search_is_encoded() {
        assert_eq!(search_url("https://g/?q=%s", " 原神 a&b "), "https://g/?q=%E5%8E%9F%E7%A5%9E%20a%26b");
    }

    #[test]
    fn hosts() {
        assert_eq!(host("https://user@music.youtube.com/x?y"), "music.youtube.com");
        assert_eq!(host("about:blank"), "");
        assert_eq!(pretty("https://www.a.com/"), "a.com");
    }

    #[test]
    fn ranking() {
        let s = |q, t, u| score(q, t, u, true);
        assert!(s("git", "GitHub", "https://github.com") > s("git", "legit site", "https://x.com"));
        assert!(s("タブ 閉", "タブを閉じる", "").is_some());
        assert!(s("タブ 分割", "タブを閉じる", "").is_none());
        assert!(s("tcl", "tab_close", "").is_some());
        assert!(s("tcl", "tab_close", "") > s("tcl", "text xx colors of all", ""));
        assert!(score("tcl", "tab_close", "", false).is_none());
    }
}
